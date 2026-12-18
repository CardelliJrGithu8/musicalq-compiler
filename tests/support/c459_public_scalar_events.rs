use super::{local_events, mxcsr, CallerMode, Event, Module, SENTINEL};
use musicalqlang::table_resource::sha256;
use std::{fs::{self, File}, io::{BufWriter, Write}, path::Path};

const FRAMES: usize = 4108;
const LIMIT: usize = 4096;
const MODES: [u32; 2] = [0x1f80, 0x7fe5];
const FLOAT_INPUT: [u32; 16] = [
    0x00000000, 0x80000000, 0x00000001, 0x80000001, 0x00800000, 0x3f000001,
    0x40800001, 0xbf800001, 0x4effffff, 0x4f000000, 0xcf000001, 0x7f800000,
    0xff800000, 0x7fc00021, 0xffc00045, 0x7f800001,
];
const INTEGER_INPUT: [i32; 16] = [
    i32::MIN, -2147483520, -16777216, -65536, -255, -33, -3, -1,
    0, 1, 3, 127, 255, 65535, 16777216, 2147483520,
];
const FLOAT_UPDATES: [(u32, u32, u32); 8] = [
    (0, 0, 0x3f000000), (0, 0, 0x80000000), (63, 0, 0x3f400000), (63, 0, 0xbf000000),
    (4095, 0, 0x00000001), (4096, 0, 0x7f800401), (4107, 0, 0x3ec00000), (4107, 0, 0),
];
const INTEGER_UPDATES: [(u32, u32, i32); 8] = [
    (0, 0, 31), (0, 0, -33), (63, 0, 31), (63, 0, 32), (4095, 0, -65),
    (4096, 0, 33), (4107, 0, -1), (4107, 0, 65),
];
const SEAL: &str = "f487d6dea27c3530c3d2bce0ec771189c94502f5898f1292a2fb786ab2cdaae6";

struct Fixture {
    source: &'static str,
    image: &'static str,
    state_words: usize,
    input: [u32; 16],
    updates: [(u32, u32, u32); 8],
}

fn record(trace: &mut impl Write, words: impl IntoIterator<Item = u32>) {
    for word in words { trace.write_all(&word.to_le_bytes()).unwrap(); }
}

fn capture_call(trace: &mut impl Write, header: [u32; 5], status: i32, state: &[u32], samples: &[f32]) {
    record(trace, header);
    record(trace, [status as u32, mxcsr(), state.len() as u32, samples.len() as u32]);
    record(trace, state.iter().copied());
    record(trace, samples.iter().map(|sample| sample.to_bits()));
}

fn exercise(kind: u32, fixture: &Fixture, file: &Path, trace: &mut impl Write) {
    assert_eq!(sha256(&fs::read(file).unwrap()), fixture.image);
    let module = unsafe { Module::load(file) }.unwrap();
    let r = module.requirements();
    let e = module.event_requirements().unwrap();
    assert_eq!((r.input_count, r.output_count, r.parameter_count, r.state_bytes, r.max_frames),
        (1, 1, 1, fixture.state_words as u32 * 4, LIMIT as u32));
    assert_eq!((e.version, e.struct_size, e.event_size, e.event_align, e.capacity), (1, 20, 12, 4, LIMIT as u32));
    let program = musicalqlang::compile(fixture.source, None).unwrap();
    let input: Vec<_> = (0..FRAMES).map(|i| f32::from_bits(fixture.input[i % fixture.input.len()])).collect();
    let canary = f32::from_bits(SENTINEL);
    for caller in MODES {
        let mut direct = module.instance(48_000.0, LIMIT as u32).unwrap();
        let mut inplace = module.instance(48_000.0, LIMIT as u32).unwrap();
        let mut split = module.instance(48_000.0, LIMIT as u32).unwrap();
        for instance in [&direct, &inplace, &split] { instance.check_identity(&program, file).unwrap(); }
        let _mode = CallerMode::install(caller);
        for (partition, sizes) in [&[LIMIT][..], &[1, 63, 17, 257][..]].into_iter().enumerate() {
            for instance in [&mut direct, &mut inplace, &mut split] {
                assert_eq!(instance.prepare(48_000.0, LIMIT as u32), 0);
                assert_eq!(mxcsr(), caller);
            }
            let mut start = 0;
            let mut block = 0;
            while start < FRAMES {
                let end = (start + sizes[block % sizes.len()]).min(FRAMES);
                let samples = &input[start..end];
                let events = local_events(&fixture.updates, start, end);
                let mut separate = vec![canary; samples.len() + 2];
                let mut alias = separate.clone();
                let mut baseline = separate.clone();
                alias[1..=samples.len()].copy_from_slice(samples);
                let status = direct.process_events(Some(samples), &mut separate[1..=samples.len()], &events);
                capture_call(trace, [kind, caller, partition as u32, 0, start as u32], status, direct.state_bits(), &separate);
                assert_eq!((status, mxcsr()), (0, caller));
                let status = inplace.process_events_in_place(&mut alias[1..=samples.len()], &events);
                capture_call(trace, [kind, caller, partition as u32, 1, start as u32], status, inplace.state_bits(), &alias);
                assert_eq!((status, mxcsr()), (0, caller));
                let status = split.process_events_by_splitting(Some(samples), &mut baseline[1..=samples.len()], &events);
                capture_call(trace, [kind, caller, partition as u32, 2, start as u32], status, split.state_bits(), &baseline);
                assert_eq!((status, mxcsr()), (0, caller));
                assert_eq!(direct.state_bits(), split.state_bits());
                assert_eq!(inplace.state_bits(), split.state_bits());
                assert_eq!([separate[0].to_bits(), separate[samples.len() + 1].to_bits()], [SENTINEL; 2]);
                for ((got, in_place), expected) in separate.iter().zip(&alias).zip(&baseline) {
                    assert_eq!(got.to_bits(), expected.to_bits());
                    assert_eq!(in_place.to_bits(), expected.to_bits());
                }
                start = end;
                block += 1;
            }
        }

        let first = Event { offset: 0, index: 0, value: 7.0 };
        for (control, tail) in [
            [Event { offset: 4095, index: 1, value: 0.25 }, first],
            [Event { offset: 4096, index: 0, value: 0.25 }, first],
            [Event { offset: 4095, index: 0, value: 0.25 }, Event { offset: 4094, index: 0, value: 1.0 }],
        ].into_iter().enumerate() {
            let events = [first, tail[0], tail[1]];
            let events = if control == 2 { &events[..] } else { &events[..2] };
            let mut separate = vec![canary; LIMIT + 2];
            let mut alias = separate.clone();
            alias[1..=LIMIT].copy_from_slice(&input[..LIMIT]);
            let before = direct.state_bits().to_vec();
            let status = direct.process_events(Some(&input[..LIMIT]), &mut separate[1..=LIMIT], events);
            capture_call(trace, [kind, caller, 2, 0, control as u32], status, direct.state_bits(), &separate);
            assert_eq!((status, mxcsr()), (4, caller));
            let status = inplace.process_events_in_place(&mut alias[1..=LIMIT], events);
            capture_call(trace, [kind, caller, 2, 1, control as u32], status, inplace.state_bits(), &alias);
            assert_eq!((status, mxcsr()), (4, caller));
            assert_eq!(direct.state_bits(), before);
            assert_eq!(inplace.state_bits(), before);
            assert!(separate.iter().all(|sample| sample.to_bits() == SENTINEL));
            assert_eq!([alias[0].to_bits(), alias[LIMIT+1].to_bits()], [SENTINEL; 2]);
            assert!(alias[1..=LIMIT].iter().zip(&input).all(|(out, value)| out.to_bits() == value.to_bits()));
        }

        let before = direct.state_bits().to_vec();
        for (control, events, expected) in [(0, &[][..], 0), (1, &[first][..], 4)] {
            let status = direct.process_events(None, &mut [], events);
            capture_call(trace, [kind, caller, 3, 0, control], status, direct.state_bits(), &[]);
            assert_eq!((status, mxcsr()), (expected, caller));
            assert_eq!(direct.state_bits(), before);
        }

        // Use all 4,096 entries on one frame. Only the final write may be observed.
        let mut dense = vec![first; LIMIT + 1];
        dense[LIMIT-1].value = -0.0;
        let mut output = [canary; 3];
        let status = direct.process_events(Some(&input[..1]), &mut output[1..2], &dense);
        capture_call(trace, [kind, caller, 4, 0, 0], status, direct.state_bits(), &output);
        assert_eq!((status, mxcsr()), (4, caller));
        assert_eq!(direct.state_bits(), before);
        assert!(output.iter().all(|sample| sample.to_bits() == SENTINEL));
        let status = direct.process_events(Some(&input[..1]), &mut output[1..2], &dense[..LIMIT]);
        capture_call(trace, [kind, caller, 4, 0, 1], status, direct.state_bits(), &output);
        assert_eq!((status, mxcsr()), (0, caller));
        assert_eq!(*direct.state_bits().last().unwrap(), 0x80000000);
    }
}

#[test]
#[ignore = "requires the exact C458 admission and the reviewed bounded C459 launch"]
fn c459_public_scalar_event_images_match_split_and_raw_state() {
    let env_path = |name| std::path::PathBuf::from(std::env::var_os(name).unwrap());
    assert_eq!(sha256(&fs::read(env_path("C459_ADMISSION")).unwrap()), SEAL);
    let mut trace = BufWriter::new(File::create_new(env_path("C459_CAPTURE")).unwrap());
    record(&mut trace, [0x43343539, 1]);
    let float = Fixture {
        source: include_str!("../../docs/development/C418/scalar-numeric.aud"),
        image: "26f13ba05322d46a9fe19a06aaeba74a983f07a164255c802e09d1377a2d6c85",
        state_words: 9, input: FLOAT_INPUT, updates: FLOAT_UPDATES,
    };
    let integer = Fixture {
        source: include_str!("../../docs/development/C422/scalar-integer.aud"),
        image: "a318c46cad567a7c66b4478ed0ae5874828dee622a4710ade1ef9faed3d67cd7",
        state_words: 15, input: INTEGER_INPUT.map(|value| (value as f32).to_bits()),
        updates: INTEGER_UPDATES.map(|(offset, index, value)| (offset, index, (value as f32).to_bits())),
    };
    exercise(0, &float, &env_path("C459_FLOAT"), &mut trace);
    exercise(1, &integer, &env_path("C459_INTEGER"), &mut trace);
    trace.flush().unwrap();
}
