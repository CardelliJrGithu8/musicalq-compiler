#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{plan::Plan, public, reference::Evaluator};
use musicalqlang::{host::{Event, Module}, table_resource::sha256};
use std::{env, fs, io::{BufWriter, Read, Write}, os::windows::fs::OpenOptionsExt, path::PathBuf};

const SOURCE: &str = include_str!("../docs/development/C465/stereo-numeric-tables.aud");
const FRAMES: usize = 4096;
const RATE: f32 = 48_000.0;
const GUARD: u32 = 0x7fc0_4660;
const EVENTS: [(usize, u32, f32); 8] = [
    (0, 0, -0.5), (0, 0, 0.25), (1, 1, -1.0), (63, 1, 32.0),
    (2047, 0, -0.0), (2047, 1, 31.0), (2048, 1, -32.0), (4095, 0, 0.5),
];

fn audio(frame: usize) -> [f32; 2] {
    const EDGES: [u32; 14] = [
        0, 0x8000_0000, 1, 0x807f_ffff, 0x0080_0000, 0x8080_0000,
        0x4eff_ffff, 0x4f00_0000, 0xcf00_0000, 0x7f7f_ffff,
        0x7f80_0000, 0xff80_0000, 0x7fc1_2345, 0xff81_3579,
    ];
    if frame % 31 < EDGES.len() {
        return [f32::from_bits(EDGES[frame % 31]), f32::from_bits(EDGES[(frame + 4) % EDGES.len()])];
    }
    [((frame * 11 % 499) as i32 - 249) as f32 / 8.0, ((frame * 17 % 773) as i32 - 386) as f32 / 16.0]
}

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

fn set_mxcsr(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, preserves_flags, readonly)); }
}

fn observe(caller: u32, run: impl FnOnce() -> i32) -> i32 {
    let previous = mxcsr();
    set_mxcsr(caller);
    let status = run();
    let observed = mxcsr();
    set_mxcsr(previous);
    assert_eq!(observed, caller);
    status
}

fn expected(plan: &Plan, model: &mut Evaluator, frame: usize) -> [u32; 2] {
    for &(_, id, value) in EVENTS.iter().filter(|&&(offset, _, _)| offset == frame) {
        model.parameters_mut()[id as usize] = value;
    }
    let mut output = [0.0; 2];
    model.tick_channels(plan, &audio(frame), RATE, &mut output);
    output.map(f32::to_bits)
}

fn record(trace: &mut impl Write, words: impl IntoIterator<Item = u32>) {
    for word in words { trace.write_all(&word.to_le_bytes()).unwrap(); }
}

#[test]
#[ignore = "Requires the exact C465 images and a reviewed bounded C466 launch"]
fn stereo_numeric_table_images_match_the_reference() {
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let plan = public::lower(&program).unwrap();
    let output = PathBuf::from(env::var_os("C466_CAPTURE").unwrap());
    let mut trace = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(output).unwrap());
    for (route, prefix) in ["C466_ORDINARY", "C466_EVENTS"].into_iter().enumerate() {
        let path = PathBuf::from(env::var_os(prefix).unwrap());
        let digest = env::var(format!("{prefix}_SHA")).unwrap();
        let mut held = fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
        let mut image = Vec::new();
        held.read_to_end(&mut image).unwrap();
        assert_eq!(sha256(&image), digest);
        let module = unsafe { Module::load(&path) }.unwrap();
        let requirements = module.requirements();
        assert_eq!((requirements.input_count, requirements.output_count, requirements.state_bytes, requirements.parameter_count), (2, 2, 32, 2));
        assert_eq!(module.event_requirements().is_some(), route == 1);
        for mode in [0x1f80, 0x7fe5] {
            for partition in [&[FRAMES][..], &[0, 1, 63, 1984, 2047, 1][..]] {
                let mut native = module.instance(RATE, FRAMES as u32).unwrap();
                native.check_identity(&program, &path).unwrap();
                let header = native.state_bits()[..4].to_vec();
                let mut model = Evaluator::new(&plan);
                let mut begin = 0;
                for &count in partition {
                    let end = begin + count;
                    let (left_in, right_in): (Vec<_>, Vec<_>) = (begin..end).map(|i| {
                        let [left, right] = audio(i);
                        (left, right)
                    }).unzip();
                    let events: Vec<_> = EVENTS.iter().filter(|&&(offset, _, _)| (begin..end).contains(&offset))
                        .map(|&(offset, index, value)| Event { offset: (offset - begin) as u32, index, value }).collect();
                    let mut left = vec![f32::from_bits(GUARD); count + 2];
                    let mut right = left.clone();
                    let status = observe(mode, || {
                        let inputs = [&left_in[..], &right_in[..]];
                        let outputs = &mut [&mut left[1..count + 1], &mut right[1..count + 1]];
                        if route == 0 { native.process_channels_events_by_splitting(&inputs, outputs, &events) }
                        else { native.process_channels_events(&inputs, outputs, &events) }
                    });
                    assert_eq!(status, 0);
                    record(&mut trace, [route as u32, mode, begin as u32, count as u32]);
                    for frame in begin..end {
                        let i = frame - begin + 1;
                        let actual = [left[i].to_bits(), right[i].to_bits()];
                        assert_eq!(actual, expected(&plan, &mut model, frame), "route {route}, frame {frame}");
                        record(&mut trace, actual);
                    }
                    for plane in [&left, &right] { assert_eq!([plane[0].to_bits(), plane[count+1].to_bits()], [GUARD; 2]); }
                    let mut state = header.clone();
                    state.extend(model.state().iter().map(|word| word.to_bits()));
                    state.extend(model.parameters_mut().iter().map(|word| word.to_bits()));
                    assert_eq!(native.state_bits(), state);
                    record(&mut trace, state);
                    begin = end;
                }
                assert_eq!(begin, FRAMES);
            }
            if route == 1 {
                let mut native = module.instance(RATE, FRAMES as u32).unwrap();
                let raw = unsafe { module.exports() }.process_channels_events.unwrap();
                let before = native.state_bits().to_vec();
                let signal = vec![0.25; FRAMES];
                let mut left = vec![f32::from_bits(GUARD); FRAMES];
                let mut right = left.clone();
                let inputs = [signal.as_ptr(), signal.as_ptr()];
                let outputs = [left.as_mut_ptr(), right.as_mut_ptr()];
                let events = [Event { offset: 0, index: 0, value: 0.5 }, Event { offset: FRAMES as u32 - 1, index: 2, value: 1.0 }];
                let status = observe(mode, || unsafe { raw(native.raw_state(), inputs.as_ptr(), outputs.as_ptr(), FRAMES as u32, events.as_ptr(), 2) });
                assert_eq!(status, 4);
                assert_eq!(native.state_bits(), before);
                assert!(left.iter().chain(&right).all(|sample| sample.to_bits() == GUARD));
                record(&mut trace, [4, mode]);
                record(&mut trace, before);
            }
        }
    }
    trace.flush().unwrap();
    println!("65536 exact PCM words, 224 state words and two late-event refusals");
}
