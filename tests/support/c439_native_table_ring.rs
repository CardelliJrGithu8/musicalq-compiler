use super::{counted, mxcsr, set_mxcsr, ExecutionMode, Instance, Loaded, ParameterEvent, Plan, ProcessError, Restore, CANARY};
use musicalqcompiler::{plan::DelayPolicy, reference::Evaluator, table_audit};
use musicalqlang::table_resource::sha256;
use std::{fs::{self, File}, io::{BufWriter, Write}, path::{Path, PathBuf}};

const FRAMES: usize = 4108;
const INPUTS: [u32; 25] = [
    0, 0x80000000, 1, 0x80000001, 0x00800000, 0x80800000,
    0x3f800000, 0xbf800000, 0x3fc00000, 0xbfc00000, 0x401fffff, 0x40200000, 0x40200001,
    0x40600000, 0x41000000, 0x4187ffff, 0x41880000, 0x41880001,
    0x4effffff, 0x4f000000, 0xcf000000, 0xcf000001, 0x7f800000, 0xff800000, 0x7fc00021,
];
const EVENTS: [(usize, f32); 5] = [(0, 0.25), (63, 0.75), (63, -0.5), (4096, 0.75), (FRAMES - 1, 0.375)];

fn write_words(path: &Path, words: impl IntoIterator<Item = u32>) {
    let mut file = BufWriter::new(File::create_new(path).unwrap());
    for word in words {
        file.write_all(&word.to_le_bytes()).unwrap();
    }
    file.flush().unwrap();
}

#[test]
#[ignore = "requires exact admitted C438 image and a bounded native launch"]
fn c439_table_and_ring_histories_survive_events_and_partition() {
    let program = musicalqlang::compile(include_str!("../../docs/development/C438/table-ring.aud"), None).unwrap();
    let plan = Plan::lower_with_delays(&program, DelayPolicy::Ring).unwrap();
    let manifest = PathBuf::from(std::env::var_os("MUSICALQ_C439_MANIFEST").unwrap());
    let output = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let manifest = fs::read_to_string(manifest).unwrap();
    let (name, digest) = manifest.trim_end().split_once('\t').unwrap();
    let image = PathBuf::from(name);
    let bytes = fs::read(&image).unwrap();
    assert_eq!(sha256(&bytes), digest);
    assert_eq!(fs::read(image.with_extension("plan")).unwrap(), plan.dump().as_bytes());
    let linked = table_audit::audit_linked(&plan, &fs::read(image.with_extension("obj")).unwrap(),
        &bytes, &fs::read_to_string(image.with_extension("map")).unwrap()).unwrap();
    assert_eq!(linked.sites.len(), 4);
    let resources: Vec<_> = linked.resources.iter().map(|region| region.rva).collect();
    capture(&plan, &image, &resources, &output);
}

#[test]
#[ignore = "requires exact admitted C505 allocated image and a bounded native launch"]
fn c505_allocated_table_and_ring_history_under_pressure() {
    let source = PathBuf::from(std::env::var_os("C505_SOURCE").unwrap());
    let output = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let original = fs::read_to_string(&source).unwrap();
    assert_eq!(original, include_str!("../../docs/development/C505/pressure.aud"));
    let program = musicalqlang::compile(&original, None).unwrap();
    let plan = Plan::lower_with_delays(&program, DelayPolicy::Ring).unwrap();
    let manifest = fs::read_to_string(std::env::var_os("MUSICALQ_C505_MANIFEST").unwrap()).unwrap();
    let [name, digest, first, second]: [&str; 4] = manifest.trim_end().split('\t').collect::<Vec<_>>().try_into().unwrap();
    let image = PathBuf::from(name);
    assert_eq!(sha256(&fs::read(&image).unwrap()), digest);
    assert_eq!(fs::read(image.with_extension("plan")).unwrap(), plan.dump().as_bytes());
    capture(&plan, &image, &[first.parse().unwrap(), second.parse().unwrap()], &output);

    let cli = std::env::var_os("C505_AUDIOC").unwrap();
    let render = PathBuf::from(std::env::var_os("C505_RENDER_OUT").unwrap());
    fs::create_dir(&render).unwrap();
    let run = std::process::Command::new(cli).arg("render").arg(source)
        .args(["--backend", "native-allocated", "--seconds", "0.001", "--expect-native-allocated-image"]).arg(&image)
        .arg("--cache").arg(render.join("cache")).arg("--out").arg(&render).output().unwrap();
    fs::write(render.join("stdout"), &run.stdout).unwrap();
    fs::write(render.join("stderr"), &run.stderr).unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let mut oracle = Evaluator::new(&plan);
    let expected: Vec<_> = (0..48).flat_map(|_| oracle.tick(&plan, 0.0, 48000.0).to_le_bytes()).collect();
    let wav = fs::read(render.join("native-allocated-tables.wav")).unwrap();
    assert!(wav.starts_with(b"RIFF") && wav.ends_with(&expected));
    println!("C505 matched 48 exact-image cached CLI WAV sample words");
}

fn capture(plan: &Plan, image: &Path, resources: &[u32], output: &Path) {
    assert_eq!(resources.len(), plan.tables.len());
    let module = unsafe { Loaded::open(image) };
    let read_tables = || {
        resources.iter().zip(&plan.tables).flat_map(|(&address, expected)| {
            let words = unsafe { module.words(address, expected.len()) };
            assert_eq!(words, *expected);
            words
        }).collect::<Vec<_>>()
    };
    let before_tables = read_tables();
    assert_eq!(before_tables.len(), 8);

    let input: Vec<_> = (0..FRAMES).map(|frame| f32::from_bits(INPUTS[frame % INPUTS.len()])).collect();
    let mut oracle = Evaluator::new(plan);
    let expected: Vec<_> = input.iter().enumerate().map(|(frame, sample)| {
        for &(_, value) in EVENTS.iter().filter(|(offset, _)| *offset == frame) {
            oracle.parameters_mut()[0] = value;
        }
        oracle.tick(plan, *sample, 48000.0).to_bits()
    }).collect();
    let terminal_rings = oracle.rings();
    let terminal_step = (FRAMES as i32 - 7) as u32;
    let terminal_parameter = 0.375f32.to_bits();
    assert_eq!(oracle.state()[0].to_bits(), terminal_step);
    assert_eq!(terminal_rings.len(), 22);
    assert_eq!(terminal_rings[0], (FRAMES % 17) as u32);
    assert_eq!(terminal_rings[18], (FRAMES % 3) as u32);
    let mut report = BufWriter::new(File::create_new(output.join("observations.csv")).unwrap());
    writeln!(report, "mode,partition,alias,frames,calls,step,drive,head17,head3,caller_mxcsr").unwrap();
    let sentinel = f32::from_bits(CANARY);
    for (mode_name, mode) in [("tick", ExecutionMode::Tick), ("block", ExecutionMode::Block)] {
        for (partition, sizes, caller) in [("wide", &[4096usize][..], 0x1f80), ("split", &[1, 63, 257, 17][..], 0x7fe5)] {
            for alias in [false, true] {
                let mut instance = unsafe { Instance::load(image, plan, 48000.0) }.unwrap();
                instance.set_execution_mode(mode);
                assert_eq!(instance.state(), &[(-7i32) as u32]);
                assert_eq!(instance.rings(), &[0; 22]);
                let _restore = Restore(mxcsr());
                unsafe { set_mxcsr(caller) };
                let mut pcm = vec![sentinel; FRAMES + 2];
                if alias {
                    pcm[1..=FRAMES].copy_from_slice(&input);
                }
                let mut frame = 0;
                let mut calls = 0;
                while frame < FRAMES {
                    let end = (frame + sizes[calls % sizes.len()]).min(FRAMES);
                    let events: Vec<_> = EVENTS.iter().filter(|(at, _)| (frame..end).contains(at))
                        .map(|&(at, value)| ParameterEvent { offset: (at - frame) as u32, parameter: 0, value }).collect();
                    let samples = &mut pcm[frame + 1..=end];
                    let (result, activity) = counted(|| {
                        if alias { instance.process_in_place(samples, &events) }
                        else { instance.process_events(&input[frame..end], samples, &events) }
                    });
                    assert_eq!(result, Ok(()));
                    assert_eq!(activity, [0; 3]);
                    assert_eq!(mxcsr(), caller);
                    frame = end;
                    calls += 1;
                }
                assert_eq!([pcm[0].to_bits(), pcm[FRAMES + 1].to_bits()], [CANARY; 2]);
                for (index, (sample, expected)) in pcm[1..=FRAMES].iter().zip(&expected).enumerate() {
                    assert_eq!(sample.to_bits(), *expected, "frame {index} {mode_name} {partition} {alias}");
                }
                let mut refused = input[..4096].to_vec();
                let invalid = [ParameterEvent { offset: 0, parameter: 0, value: 1.25 },
                    ParameterEvent { offset: 4095, parameter: u32::MAX, value: 0.125 }];
                assert_eq!(counted(|| instance.process_in_place(&mut refused, &invalid)),
                    (Err(ProcessError::InvalidEvents), [0; 3]));
                assert!(refused.iter().zip(&input).all(|(after, before)| after.to_bits() == before.to_bits()));
                assert_eq!(counted(|| instance.process(&[], &mut [])), (Ok(()), [0; 3]));
                assert_eq!(instance.state(), &[terminal_step]);
                assert_eq!(instance.parameters()[0].to_bits(), terminal_parameter);
                assert_eq!(instance.rings(), terminal_rings);
                assert_eq!(mxcsr(), caller);
                let capture = format!("{mode_name}-{partition}-{alias}");
                write_words(&output.join(format!("{capture}.pcm")), pcm[1..=FRAMES].iter().map(|word| word.to_bits()));
                write_words(&output.join(format!("{capture}.rings")), instance.rings().iter().copied());
                writeln!(report, "{mode_name},{partition},{alias},{FRAMES},{calls},{terminal_step},{terminal_parameter},{},{},{caller}",
                    instance.rings()[0], instance.rings()[18]).unwrap();
            }
        }
    }
    assert_eq!(read_tables(), before_tables);
    write_words(&output.join("resources.bin"), before_tables);
    report.flush().unwrap();
    println!("Eight exact mixed table and ring captures");
}
