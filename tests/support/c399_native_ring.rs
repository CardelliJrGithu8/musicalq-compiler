use super::{counted, mxcsr, set_mxcsr, ExecutionMode, Instance, ParameterEvent, Plan, ProcessError, Restore, CANARY};
use musicalqcompiler::plan::DelayPolicy;
use musicalqlang::table_resource::sha256;
use std::{fs::{self, File}, io::{BufWriter, Write}, path::{Path, PathBuf}};

#[test]
#[ignore = "requires exact C398 ring images and a bounded native launch"]
fn c399_native_literal_rings_match_wrap_and_reset() {
    verify_ring_captures(include_str!("../../docs/development/C397/literal-ring.aud"), "MUSICALQ_C399_MANIFEST", feedback_input, 3);
}

#[test]
#[ignore = "requires exact C402 ring images and a bounded native launch"]
fn c403_native_computed_rings_match_wrap_and_reset() {
    verify_ring_captures(include_str!("../../docs/development/C401/computed-ring.aud"), "MUSICALQ_C403_MANIFEST", feedback_input, 3);
}

#[test]
#[ignore = "requires exact C408 ring images and a bounded native launch"]
fn c409_native_float_rings_match_wrap_and_reset() {
    verify_ring_captures(include_str!("../../docs/development/C407/float-ring.aud"), "MUSICALQ_C409_MANIFEST", float_input, 3);
}

#[test]
#[ignore = "requires exact C412 ring images and a bounded native launch"]
fn c413_native_cross_fed_rings_match_both_histories() {
    verify_ring_captures(include_str!("../../docs/development/C411/cross-fed-rings.aud"), "MUSICALQ_C413_MANIFEST", float_input, 3);
}

#[test]
#[ignore = "requires exact C504 allocated ring images and a bounded native launch"]
fn c504_allocated_cross_fed_rings_match_both_histories() {
    verify_ring_cases(|image| {
        let source = fs::read_to_string(image.with_file_name("rings.aud")).unwrap();
        let program = musicalqlang::compile(&source, None).unwrap();
        Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap()
    }, true, "MUSICALQ_C504_MANIFEST", float_input, 3);

    let case = PathBuf::from(std::env::var_os("C504_ADMITTED_ROOT").unwrap()).join("ring-3");
    let output = PathBuf::from(std::env::var_os("C504_RENDER_OUT").unwrap());
    let cli = std::env::var_os("C504_AUDIOC").unwrap();
    let source = case.join("rings.aud");
    let render = std::process::Command::new(cli).arg("render").arg(&source)
        .args(["--backend", "native-allocated", "--seconds", "0.001", "--expect-native-allocated-image"])
        .arg(case.join("native-allocated.dll")).arg("--out").arg(&output).output().unwrap();
    fs::write(output.join("stdout"), &render.stdout).unwrap();
    fs::write(output.join("stderr"), &render.stderr).unwrap();
    assert!(render.status.success(), "{}", String::from_utf8_lossy(&render.stderr));
    let program = musicalqlang::compile(&fs::read_to_string(source).unwrap(), None).unwrap();
    let plan = Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap();
    let mut evaluator = musicalqcompiler::reference::Evaluator::new(&plan);
    let expected: Vec<_> = (0..48).flat_map(|_| evaluator.tick(&plan, 0.0, 48000.0).to_le_bytes()).collect();
    let wav = fs::read(output.join("native-allocated.wav")).unwrap();
    assert_eq!(&wav[..4], b"RIFF");
    assert!(wav.ends_with(&expected));
    println!("C504 matched 48 exact-image CLI WAV sample words");
}

#[test]
#[ignore = "requires exact C427 composed ring images and a bounded native launch"]
fn c428_native_numeric_rings_match_composed_distances() {
    verify_ring_captures(include_str!("../../docs/development/C427/numeric-rings.aud"), "MUSICALQ_C428_MANIFEST", composed_input, 2);
}

fn feedback_input(_capacity: usize, frames: usize) -> Vec<f32> {
    let pattern = [0.125f32, -0.25, 0.5, 0.0, -0.0, 0.0625, -0.125];
    (0..frames).map(|frame| pattern[frame % pattern.len()]).collect()
}

fn float_input(capacity: usize, frames: usize) -> Vec<f32> {
    let bound = capacity as f32;
    let word = bound.to_bits();
    let distances = [
        0, 0x80000000, 1, 0x80000001, 0x007fffff, 0x807fffff, 0x00800000, 0x80800000,
        0x7f800000, 0xff800000, 0x7fc00021, 0xffc00021, 0x7f800001, 0xff800001,
        0x3f7fffff, 0x3f800000, 0x3f800001, 0x3fbfffff, 0x3fc00000, 0x3fc00001,
        0x401fffff, 0x40200000, 0x40200001, 0x40600000, 0xbf800000, 0x4b000000, 0x7f7fffff,
        word - 1, word, word + 1, (bound - 0.5).to_bits(), (bound + 0.5).to_bits(),
    ];
    (0..frames).map(|frame| f32::from_bits(distances[frame % distances.len()])).collect()
}

fn composed_input(capacity: usize, frames: usize) -> Vec<f32> {
    let squared = (capacity as f32 * capacity as f32).to_bits();
    let distances = [
        0, 0x80000000, 1, 0x80000001, 0x00800000, 0x80800000,
        0x7f800000, 0xff800000, 0x7fc00021, 0xff800001,
        0x400fffff, 0x40100000, 0x40100001, 0x40c7ffff, 0x40c80000, 0x40c80001,
        0x4143ffff, 0x41440000, 0x41440001, 0xc0c80000,
        squared - 1, squared, squared + 1, 0x7f7fffff,
    ];
    (0..frames).map(|frame| f32::from_bits(distances[frame % distances.len()])).collect()
}

fn first_parameter(instance: &Instance) -> Option<u32> {
    instance.parameters().first().map(|value| value.to_bits())
}

fn verify_ring_captures(source: &str, manifest_env: &str, input: fn(usize, usize) -> Vec<f32>, layouts: usize) {
    let normal = musicalqlang::compile(source, None).unwrap();
    let model = Plan::lower_with_delays(&normal, DelayPolicy::RingAlways).unwrap();
    verify_ring_cases(|_| model.clone(), model.delays.len() == 2, manifest_env, input, layouts);
}

fn verify_ring_cases(model_for: impl Fn(&Path) -> Plan, multiple: bool, manifest_env: &str,
    input: fn(usize, usize) -> Vec<f32>, layouts: usize) {
    let manifest = fs::read_to_string(PathBuf::from(std::env::var_os(manifest_env).unwrap())).unwrap();
    assert_eq!(manifest.lines().count(), layouts);
    let out = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let mut reports = BufWriter::new(File::create_new(out.join("observations.csv")).unwrap());
    let extra_columns = if multiple { ",other_capacity,other_head" } else { "" };
    writeln!(reports, "capacity,frames,mode,partition,callbacks,head,state,parameter,ring_sha256{extra_columns}").unwrap();
    let mut captures = 0;
    for entry in manifest.lines() {
        let [capacities, image, digest]: [&str; 3] = entry.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let capacities: Vec<usize> = capacities.split('-').map(|value| value.parse().unwrap()).collect();
        let capacity = capacities[0];
        let image = PathBuf::from(image);
        assert_eq!(sha256(&fs::read(&image).unwrap()), digest);
        let mut plan = model_for(&image);
        assert_eq!(plan.delays.len(), capacities.len());
        assert_eq!(multiple, plan.delays.len() == 2);
        for (delay, capacity) in plan.delays.iter_mut().zip(&capacities) {
            delay.capacity = *capacity as u32;
        }
        assert_eq!(fs::read(image.with_extension("plan")).unwrap(), plan.dump().as_bytes());
        let frames = capacities.iter().max().unwrap() + 4103;
        let heads: Vec<_> = capacities.iter().scan(0, |offset, capacity| {
            let head = *offset;
            *offset += capacity + 1;
            Some(head)
        }).collect();
        let input = input(capacity, frames);
        let initial_parameter = plan.parameter_initial.first().copied();
        let final_parameter = initial_parameter.map(|_| 0.375f32.to_bits());
        let updates = [(0, 0.25), (63, 0.75), (63, 0.5), (4096, -0.25), (frames - 1, 0.375)];
        let global_events = if initial_parameter.is_some() { updates.as_slice() } else { &[] };
        for (mode_name, mode) in [("tick", ExecutionMode::Tick), ("block", ExecutionMode::Block)] {
            for (partition, schedule) in [("wide", &[4096usize][..]), ("split", &[1, 63, 257, 4096, 17][..])] {
                let mut instance = unsafe { Instance::load(&image, &plan, 48000.0) }.unwrap();
                instance.set_execution_mode(mode);
                assert_eq!(instance.rings().len(), capacities.iter().sum::<usize>() + capacities.len());
                assert!(instance.rings().iter().all(|word| *word == 0));
                let sentinel = f32::from_bits(CANARY);
                let mut invalid_output = [sentinel; 2];
                let late_invalid = ParameterEvent { offset: 1, parameter: u32::MAX, value: 0.75 };
                let refused_prefix = [
                    ParameterEvent { offset: 0, parameter: 0, value: 1.25 },
                    late_invalid,
                ];
                let invalid = if initial_parameter.is_some() { refused_prefix.as_slice() }
                    else { std::slice::from_ref(&late_invalid) };
                let control_fp = if partition == "wide" { 0x1f80 } else { 0x7fe5 };
                let _restore = Restore(mxcsr());
                unsafe { set_mxcsr(control_fp) };
                let (refused, ops) = counted(|| instance.process_events(&input[..2], &mut invalid_output, invalid));
                assert_eq!(refused, Err(ProcessError::InvalidEvents));
                assert_eq!(ops, [0; 3]);
                assert_eq!(invalid_output.map(f32::to_bits), [CANARY; 2]);
                assert_eq!(instance.state(), &[0]);
                assert_eq!(first_parameter(&instance), initial_parameter);
                assert!(instance.rings().iter().all(|word| *word == 0));
                let (empty, ops) = counted(|| instance.process(&[], &mut []));
                assert_eq!(empty, Ok(()));
                assert_eq!(ops, [0; 3]);
                assert_eq!(mxcsr(), control_fp);

                let mut output = vec![sentinel; frames + 2];
                let mut at = 0;
                let mut callbacks = 0;
                while at < frames {
                    let len = schedule[callbacks % schedule.len()].min(frames - at);
                    let end = at + len;
                    let events: Vec<_> = global_events.iter().filter(|(frame, _)| (at..end).contains(frame))
                        .map(|(frame, value)| ParameterEvent { offset: (frame - at) as u32, parameter: 0, value: *value })
                        .collect();
                    let (result, ops) = counted(|| instance.process_events(&input[at..end], &mut output[at + 1..end + 1], &events));
                    assert_eq!(result, Ok(()));
                    assert_eq!(ops, [0; 3]);
                    assert_eq!(mxcsr(), control_fp);
                    at = end;
                    callbacks += 1;
                }
                assert_eq!(output[0].to_bits(), CANARY);
                assert_eq!(output[frames + 1].to_bits(), CANARY);
                assert_eq!(instance.state(), &[frames as u32]);
                for (&head, &capacity) in heads.iter().zip(&capacities) {
                    assert_eq!(instance.rings()[head] as usize, frames % capacity);
                }
                assert_eq!(first_parameter(&instance), final_parameter);
                let extra_fields = if multiple {
                    // A late event must leave a populated two-ring state
                    // and the aliased input/output words intact.
                    let before = instance.rings().to_vec();
                    let mut io = input[..4096].to_vec();
                    let events = [ParameterEvent { offset: 0, parameter: 0, value: 1.25 },
                        ParameterEvent { offset: 4095, parameter: u32::MAX, value: 0.75 }];
                    let (result, ops) = counted(|| instance.process_in_place(&mut io, &events));
                    assert_eq!(result, Err(ProcessError::InvalidEvents));
                    assert_eq!(ops, [0; 3]);
                    assert!(io.iter().zip(&input).all(|(after, before)| after.to_bits() == before.to_bits()));
                    assert_eq!(instance.rings(), before);
                    assert_eq!(instance.state(), &[frames as u32]);
                    assert_eq!(first_parameter(&instance), final_parameter);
                    assert_eq!(mxcsr(), control_fp);
                    format!(",{},{}", capacities[1], instance.rings()[heads[1]])
                } else { String::new() };
                let history: Vec<_> = instance.rings().iter().flat_map(|word| word.to_le_bytes()).collect();
                writeln!(reports, "{capacity},{frames},{mode_name},{partition},{callbacks},{},{},{},{}{extra_fields}",
                    instance.rings()[0], instance.state()[0], final_parameter.unwrap_or(0), sha256(&history)).unwrap();
                let label = if multiple { format!("{capacity}-{}", capacities[1]) } else { capacity.to_string() };
                let mut audio = BufWriter::new(File::create_new(out.join(format!("{label}-{mode_name}-{partition}.pcm"))).unwrap());
                for sample in &output[1..frames + 1] {
                    audio.write_all(&sample.to_bits().to_le_bytes()).unwrap();
                }
                audio.flush().unwrap();
                instance.reset();
                assert_eq!(instance.state(), &[0]);
                assert!(instance.rings().iter().all(|word| *word == 0));
                assert_eq!(first_parameter(&instance), final_parameter);
                let mut zero = [sentinel];
                assert_eq!(instance.process(&[0.0], &mut zero), Ok(()));
                assert_eq!(zero[0].to_bits(), 0);
                for (&head, &capacity) in heads.iter().zip(&capacities) {
                    assert_eq!(instance.rings()[head] as usize, 1 % capacity);
                }
                assert_eq!(mxcsr(), control_fp);
                captures += 1;
            }
        }
    }
    assert_eq!(captures, 4 * layouts);
    reports.flush().unwrap();
    println!("{captures} ring captures with exact state and bounded callback checks");
}
