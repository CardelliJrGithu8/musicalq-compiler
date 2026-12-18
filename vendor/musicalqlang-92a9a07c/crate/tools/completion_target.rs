pub mod completion_lease;

use completion_lease::{
    Action, Adapter, Admission, Controller, Dispatch, Fault, Limits, Target, Transition,
};
use musicalqlang::{
    backend::{CompletionAdmission, CompletionBackend},
    compile,
    host::{CompletionRecord, Event, Exports, Module},
    ir::Program,
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug)]
pub enum Controls {
    Indices(u32, u32),
    StableIds(u32, u32),
}
fn resolve(program: &Program, controls: Controls) -> Result<[u32; 2], String> {
    program.verify().map_err(|error| error.to_string())?;
    let completion = program
        .completion
        .as_ref()
        .ok_or("source has no completion observation")?;
    let indices = match controls {
        Controls::Indices(on, off) => [on, off],
        Controls::StableIds(on, off) => {
            let index = |id| {
                let matches: Vec<_> = program
                    .param_info
                    .iter()
                    .filter(|(_, info)| info.id == Some(id))
                    .map(|(index, _)| *index as u32)
                    .collect();
                if matches.len() == 1 {
                    Ok(matches[0])
                } else {
                    Err(format!("stable ID {id} does not resolve uniquely"))
                }
            };
            [index(on)?, index(off)?]
        }
    };
    if indices
        != [
            completion.on_parameter as u32,
            completion.off_parameter as u32,
        ]
    {
        return Err("configured controls differ from ordered completion binding".into());
    }
    Ok(indices)
}

pub struct AdmittedModule {
    module: Module,
    admission: Admission,
}
impl AdmittedModule {
    pub fn load(
        path: &Path,
        program: &Program,
        proof: &CompletionAdmission,
        controls: Controls,
    ) -> Result<Self, String> {
        let indices = resolve(program, controls)?;
        let module = unsafe { Module::load_completion(path, program, proof)? };
        let canonical = fs::canonicalize(path).map_err(|error| error.to_string())?;
        let info = module.completion_info().ok_or("completion Info absent")?;
        if [info.on_parameter, info.off_parameter] != indices {
            return Err("Info differs from configured control order".into());
        }
        let events = module.event_requirements().is_some();
        let mut identity = fs::read(&canonical).map_err(|error| error.to_string())?;
        for hoisted in [true, false] {
            identity.extend_from_slice(
                CompletionBackend { hoisted, events }
                    .lower(program)?
                    .as_bytes(),
            );
        }
        identity.extend_from_slice(format!("{:?}:{:?}", program.param_info, indices).as_bytes());
        let hash = musicalqlang::table_resource::sha256(&identity);
        let mut key = [0u8; 32];
        for (index, byte) in key.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&hash[2 * index..2 * index + 2], 16)
                .map_err(|error| error.to_string())?;
        }
        let admission = Admission {
            module: key,
            controls: indices,
            parameters: module.requirements().parameter_count,
            events,
        };
        Ok(Self { module, admission })
    }
    pub fn target(&self) -> NativeTarget<'_> {
        NativeTarget {
            owner: self,
            exports: unsafe { self.module.exports() },
            memory: vec![0; self.module.requirements().state_bytes as usize / 4],
        }
    }
    pub fn admission(&self) -> Admission {
        self.admission
    }
}

pub struct NativeTarget<'a> {
    owner: &'a AdmittedModule,
    exports: Exports,
    memory: Vec<u32>,
}
impl NativeTarget<'_> {
    pub fn state_bits(&self) -> &[u32] {
        &self.memory
    }
}
unsafe impl Target for NativeTarget<'_> {
    fn admission(&self) -> Admission {
        self.owner.admission
    }
    fn prepare(&mut self, sample_rate: f32, max_frames: u32) -> Result<i32, ()> {
        Ok(unsafe {
            (self.exports.prepare)(
                self.memory.as_mut_ptr(),
                self.memory.len() as u32 * 4,
                sample_rate,
                max_frames,
            )
        })
    }
    fn reset(&mut self) -> Result<i32, ()> {
        Ok(unsafe { (self.exports.reset)(self.memory.as_mut_ptr()) })
    }
    fn release(&mut self) -> Result<i32, ()> {
        Ok(unsafe { (self.exports.release)(self.memory.as_mut_ptr()) })
    }
    fn set(&mut self, index: u32, word: u32) -> Result<i32, ()> {
        Ok(unsafe {
            (self.exports.set_param)(self.memory.as_mut_ptr(), index, f32::from_bits(word))
        })
    }
    fn process(&mut self, output: &mut f32) -> Result<i32, ()> {
        Ok(
            unsafe {
                (self.exports.process)(self.memory.as_mut_ptr(), std::ptr::null(), output, 1)
            },
        )
    }
    fn process_events(&mut self, output: &mut f32, events: &[Event]) -> Result<i32, ()> {
        let Some(process) = self.exports.process_events else {
            return Ok(1);
        };
        Ok(unsafe {
            process(
                self.memory.as_mut_ptr(),
                std::ptr::null(),
                output,
                1,
                events.as_ptr(),
                events.len() as u32,
            )
        })
    }
    fn read(&mut self) -> Result<CompletionRecord, Fault> {
        let mut record = CompletionRecord::default();
        let read = self.exports.completion_read.ok_or(Fault::Binding)?;
        let status = unsafe { read(self.memory.as_ptr(), &mut record, 16) };
        if status == 0 {
            Ok(record)
        } else {
            Err(Fault::Native(status))
        }
    }
}

fn run(arguments: &[String]) -> Result<(), String> {
    if arguments.len() != 2 {
        return Err("usage: completion-target SOURCE.aud FRESH_OUTPUT_DIRECTORY".into());
    }
    let source = fs::read_to_string(&arguments[0]).map_err(|error| error.to_string())?;
    let program = compile(&source, None).map_err(|error| error.to_string())?;
    let completion = program
        .completion
        .as_ref()
        .ok_or("source has no completion declaration")?;
    let controls = Controls::Indices(
        completion.on_parameter as u32,
        completion.off_parameter as u32,
    );
    resolve(&program, controls)?;
    let output = PathBuf::from(&arguments[1]);
    if output.exists() {
        return Err("output namespace already exists".into());
    }
    let build = CompletionBackend {
        hoisted: true,
        events: true,
    }
    .build(&program, &output, "module", 3)?;
    let admitted = AdmittedModule::load(
        build.artifacts.library.as_ref().unwrap(),
        &program,
        &build.admission,
        controls,
    )?;
    let mut controller =
        Controller::new(Limits::default()).map_err(|fault| format!("{fault:?}"))?;
    let mut adapter = Adapter::new(
        &mut controller,
        admitted.target(),
        Dispatch::NativeEvents,
        Limits::default(),
    )
    .map_err(|fault| format!("{fault:?}"))?;
    adapter
        .recover(Transition::Prepare {
            sample_rate: 48000.0,
            max_frames: 1,
        })
        .map_err(|failure| format!("{failure:?}"))?;
    let handle = adapter
        .begin_lease()
        .map_err(|fault| format!("{fault:?}"))?;
    let mut audio = [0.0f32; 64];
    let mut receipts = Vec::new();
    for (index, sample) in audio.iter_mut().enumerate() {
        let actions = match index {
            0 => vec![Action::on(handle)],
            8 => vec![Action::off(handle)],
            _ => Vec::new(),
        };
        let receipt = adapter
            .step(sample, &actions)
            .map_err(|failure| format!("{failure:?}"))?;
        receipts.push(format!("{receipt:?}"));
    }
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + 4 * audio.len() as u32).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&3u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&48000u32.to_le_bytes());
    bytes.extend_from_slice(&192000u32.to_le_bytes());
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&32u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(4 * audio.len() as u32).to_le_bytes());
    for sample in audio {
        bytes.extend_from_slice(&sample.to_bits().to_le_bytes());
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output.join("lease.wav"))
        .and_then(|mut file| file.write_all(&bytes))
        .map_err(|error| error.to_string())?;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output.join("lease-receipts.txt"))
        .and_then(|mut file| file.write_all(receipts.join("\n").as_bytes()))
        .map_err(|error| error.to_string())?;
    println!(
        "64 offline samples; completion observation source controls retirement; {:?}",
        adapter.snapshot()
    );
    Ok(())
}
fn main() {
    if let Err(error) = run(&std::env::args().skip(1).collect::<Vec<_>>()) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
