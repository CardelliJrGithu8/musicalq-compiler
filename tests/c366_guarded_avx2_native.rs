#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{
    host::{Instance, ParameterEvent},
    plan::{DelayPolicy, Plan},
    reference::Evaluator,
};
use musicalqlang::table_resource::sha256;
use std::{fs, path::{Path, PathBuf}};

const POLY: &str = include_str!("fixtures/lanes/poly.aud");
const FRAMES: usize = 4482;
const PARTITIONS: &[(&str, &[usize])] = &[
    ("wide", &[0, 1, 64, 4096, 257, 64]),
    ("split", &[0, 1, 31, 33, 1024, 1024, 1024, 1024, 128, 129, 1, 63]),
];
const IMAGES: &[(&str, &str)] = &[
    ("baseline-0", "7f895172abbe79c18e163e877da7b54d1dea4ed2fbe508e401e65ce015907aae"),
    ("baseline-3", "b346d8827017e2fa6eae8d18dbb494686f38bf27729afad8256d5f0d38eae9de"),
    ("guarded-0", "b7ce4cea977c7318aea7fd3e6f7512a302a3a3b588800c781b2c49b3fdfb06b7"),
    ("guarded-3", "38e7f0fdc2e49a9488ac3accb75eca47a45a37c1b49134c16d783f6a984c2305"),
];

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe {
        std::arch::asm!("stmxcsr [{ptr}]", ptr = in(reg) &mut value, options(nostack, preserves_flags));
    }
    value
}

struct CallerMode(u32);
impl CallerMode {
    fn enter(mode: u32) -> Self {
        let previous = mxcsr();
        unsafe {
            std::arch::asm!("ldmxcsr [{ptr}]", ptr = in(reg) &mode, options(nostack, preserves_flags));
        }
        Self(previous)
    }
}
impl Drop for CallerMode {
    fn drop(&mut self) {
        unsafe {
            std::arch::asm!("ldmxcsr [{ptr}]", ptr = in(reg) &self.0, options(nostack, preserves_flags));
        }
    }
}

fn schedule(plan: &Plan) -> Vec<ParameterEvent> {
    assert_eq!(plan.parameter_initial.len(), 37);
    assert!(plan.delays.is_empty());
    let mut events = Vec::new();
    let mut event = |offset, parameter, value| events.push(ParameterEvent { offset, parameter, value });
    for voice in 0..8u32 {
        let first = 4 * voice;
        assert_eq!(
            plan.parameter_initial[first as usize..first as usize + 4],
            [0, 0, 220.0f32.to_bits(), 0],
        );
        event(0, first + 2, 220.0 + 13.0 * voice as f32);
        event(0, first + 3, 0.625);
        event(0, first, 1.0);
        event(1023, first + 1, 1.0);
        event(2048, first + 2, 440.0 - 13.0 * voice as f32);
        event(2048, first, 2.0);
    }
    event(31, 36, 0.375);
    event(32, 36, 0.25);
    event(64, 36, 0.5);
    event(4096, 36, 0.125);
    event(4481, 36, 0.0625);
    event(4481, 36, 0.25);
    events.sort_by_key(|event| event.offset);
    events
}

fn local_events(events: &[ParameterEvent], start: usize, frames: usize) -> Vec<ParameterEvent> {
    events.iter()
        .filter(|event| (start..start + frames).contains(&(event.offset as usize)))
        .map(|event| ParameterEvent { offset: event.offset - start as u32, ..*event })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
struct Capture {
    pcm: Vec<u32>,
    snapshots: Vec<Vec<u32>>,
}

impl Capture {
    fn new() -> Self {
        Self { pcm: Vec::with_capacity(FRAMES), snapshots: Vec::new() }
    }

    fn write(&self, path: &Path) {
        use std::io::Write;
        let mut out = std::io::BufWriter::new(fs::File::create_new(path).unwrap());
        for word in self.pcm.iter().chain(self.snapshots.iter().flatten()) {
            out.write_all(&word.to_le_bytes()).unwrap();
        }
        out.flush().unwrap();
    }
}

fn reference(plan: &Plan, rate: f32, events: &[ParameterEvent], partition: &[usize]) -> Capture {
    let mut evaluator = Evaluator::new(plan);
    let mut result = Capture::new();
    for &frames in partition {
        let local = local_events(events, result.pcm.len(), frames);
        let mut next = local.iter().peekable();
        for frame in 0..frames {
            while next.peek().is_some_and(|event| event.offset == frame as u32) {
                let event = next.next().unwrap();
                evaluator.parameters_mut()[event.parameter as usize] = event.value;
            }
            result.pcm.push(evaluator.tick(plan, 0.0, rate).to_bits());
        }
        assert!(next.next().is_none());
        let mut snapshot: Vec<_> = evaluator.state().iter().map(|v| v.to_bits()).collect();
        snapshot.extend(evaluator.parameters_mut().iter().map(|v| v.to_bits()));
        result.snapshots.push(snapshot);
    }
    result
}

fn native(path: &Path, plan: &Plan, rate: f32, events: &[ParameterEvent], partition: &[usize], mode: u32) -> Capture {
    // SAFETY: The bounded launcher holds this exact admitted image against replacement.
    let mut instance = unsafe { Instance::load(path, plan, rate) }.unwrap();
    let mut result = Capture::new();
    for &frames in partition {
        let local = local_events(events, result.pcm.len(), frames);
        let mut samples = vec![f32::from_bits(0x7fc0_dead); frames];
        {
            let _caller = CallerMode::enter(mode);
            instance.process_events(&[], &mut samples, &local).unwrap();
            assert_eq!(mxcsr(), mode, "{} at frame {}", path.display(), result.pcm.len());
        }
        result.pcm.extend(samples.iter().map(|v| v.to_bits()));
        let mut snapshot = instance.state().to_vec();
        snapshot.extend(instance.parameters().iter().map(|v| v.to_bits()));
        assert!(instance.rings().is_empty());
        result.snapshots.push(snapshot);
    }
    result
}

#[test]
#[ignore = "requires exact admitted C366 artifacts and a bounded native launch"]
fn c366_guarded_avx2_pcm_matches_sse2_and_reference() {
    let images = PathBuf::from(std::env::var_os("MUSICALQ_C366_IMAGES").unwrap());
    let captures = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let avx2 = std::is_x86_feature_detected!("avx2");
    let program = musicalqlang::compile(POLY, None).unwrap();
    let plan = Plan::lower_with_delays(&program, DelayPolicy::Ring).unwrap();
    let events = schedule(&plan);
    let mut modules = Vec::new();
    for &(name, digest) in IMAGES {
        let directory = images.join(name);
        let path = directory.join("llvm-lanes.dll");
        assert_eq!(sha256(&fs::read(&path).unwrap()), digest, "{name}");
        assert_eq!(fs::read(directory.join("llvm-lanes.plan")).unwrap(), plan.dump().as_bytes(), "{name}");
        modules.push((name, path));
    }
    for (rate, mode) in [(48000, 0x1fa5), (44100, 0x7f80), (96000, 0x9fc0)] {
        let mut whole: Option<Capture> = None;
        for &(name, partition) in PARTITIONS {
            let expected = reference(&plan, rate as f32, &events, partition);
            assert_eq!(expected.pcm.len(), FRAMES);
            assert!(expected.pcm.iter().all(|&word| f32::from_bits(word).is_finite()));
            assert!(expected.pcm.iter().any(|&word| word & 0x7fff_ffff != 0));
            assert_eq!(expected.snapshots[0][..plan.state_initial.len()], plan.state_initial);
            assert_eq!(expected.snapshots[0][plan.state_initial.len()..], plan.parameter_initial);
            expected.write(&captures.join(format!("{rate}-{name}-reference.bin")));
            for (module, path) in &modules {
                let actual = native(path, &plan, rate as f32, &events, partition, mode);
                actual.write(&captures.join(format!("{rate}-{name}-{module}.bin")));
                if let Some(frame) = actual.pcm.iter().zip(&expected.pcm).position(|(a, b)| a != b) {
                    panic!("{rate} {name} {module} frame {frame}: {:08x} != {:08x}", actual.pcm[frame], expected.pcm[frame]);
                }
                assert_eq!(actual.pcm.len(), expected.pcm.len());
                assert_eq!(actual.snapshots, expected.snapshots, "{rate} {name} {module}");
            }
            if let Some(wide) = &whole {
                assert_eq!(wide.pcm, expected.pcm);
                assert_eq!(wide.snapshots.last(), expected.snapshots.last());
            } else {
                whole = Some(expected);
            }
        }
    }
    let report = format!("host_avx2={avx2}\nframes={FRAMES}\nevents={}\nstate_words={}\nparameter_words={}\n",
        events.len(), plan.state_initial.len(), plan.parameter_initial.len());
    fs::write(captures.join("FEATURES.txt"), &report).unwrap();
    print!("{report}");
}
