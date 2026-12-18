//! Bounded native host for the exact eight-entry C214 DLL.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqlang::{host::{Event, Module}, table_resource::sha256};
use std::{env, fs, io::{BufWriter, Read, Write}, os::windows::fs::OpenOptionsExt, path::PathBuf, ptr};

const SOURCE: &str = include_str!("../docs/development/C209/public_tables.aud");
const IMAGE: &str = "6c593ccddddba628587685192d9f66c6bd5272a2eeb91b7432503f9104d9ce25";
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];
const SEEDS: [i32; 3] = [-1, i32::MAX, i32::MIN];
const GUARD: u32 = 0x7fc0_0215;
const PHASES: [u32; 16] = [
    0, 0x8000_0000, 1, 0x0080_0000, 0x7f80_0000, 0x7f80_0001, 0x3f7f_ffff, 0xbf7f_ffff,
    0x3f80_0000, 0x3f00_0000, 0xbf00_0000, 0x3eaa_aaab, 0xbeaa_aaab, 0x4aff_ffff, 0x4b00_0000, 0xcb00_0000,
];
const PARTS: [&[usize]; 2] = [&[4096, 4096], &[0, 7, 4089, 1, 4088, 7, 0]];
const TIMELINE: [(u32, u32); 11] = [
    (0, 0x4000_0000), (0, 0xbf00_0000), (6, 0x3e80_0000), (7, 0x3f80_0000),
    (4095, 0x0000_0000), (4095, 0x8000_0000), (4096, 0x3f80_0000), (4096, 0xc000_0000),
    (4097, 0x3f40_0000), (8185, 0xbf00_0000), (8191, 0x4000_0000),
];

fn mode() -> u32 {
    let mut word = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p=in(reg) &mut word, options(nostack, preserves_flags)); }
    word
}

fn set_mode(word: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p=in(reg) &word, options(nostack, readonly, preserves_flags)); }
}

fn observe(caller: u32, call: impl FnOnce() -> i32) -> [u32; 2] {
    let previous = mode();
    set_mode(caller);
    let status = call();
    let restored = mode();
    set_mode(previous);
    [status as u32, restored]
}

fn words(trace: &mut impl Write, data: impl IntoIterator<Item = u32>) {
    for word in data { trace.write_all(&word.to_le_bytes()).unwrap(); }
}

fn event(offset: u32, index: u32, word: u32) -> Event {
    Event { offset, index, value: f32::from_bits(word) }
}

fn local_events(start: usize, end: usize) -> Vec<Event> {
    TIMELINE.iter().filter_map(|&(offset, word)| {
        let position = offset as usize;
        (start..end).contains(&position).then(|| event(offset - start as u32, 0, word))
    }).collect()
}

#[test]
fn event_table_host_contract_is_bounded() {
    assert!(PARTS.iter().all(|p| p.iter().sum::<usize>() == 8192 && p.iter().all(|&n| n <= 4096)));
    assert!(TIMELINE.windows(2).all(|rows| rows[0].0 <= rows[1].0));
    assert_eq!(local_events(4096, 4097).len(), 2);
    assert_eq!(local_events(4096, 4096).len(), 0);
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let plan = musicalqcompiler::public::lower(&program).unwrap();
    let layout = musicalqcompiler::public::Layout::new(&program, &plan).unwrap();
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.fingerprint), (24, 20, 0x006c_946d));
}

#[test]
#[ignore = "Requires the exact C214 image and fresh bounded usage and resource checks"]
fn bounded_public_table_event_replay() {
    let image = PathBuf::from(env::var_os("C215_IMAGE").expect("admitted image"));
    let seal = PathBuf::from(env::var_os("C215_ADMISSION").expect("C214 checkpoint"));
    let capture = PathBuf::from(env::var_os("C215_CAPTURE").expect("exclusive capture"));
    assert!(image.is_absolute() && seal.is_absolute() && capture.is_absolute());
    assert_eq!(sha256(&fs::read(seal).unwrap()), env::var("C215_ADMISSION_SHA").unwrap());
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&image).unwrap();
    let mut raw = Vec::new();
    (&held).take(64 * 1024).read_to_end(&mut raw).unwrap();
    assert_eq!(sha256(&raw), IMAGE);
    let module = unsafe { Module::load(&image).unwrap() };
    let exports = unsafe { module.exports() };
    let query_events = exports.query_events.unwrap();
    let process_events = exports.process_events.unwrap();
    let requirements = module.event_requirements().unwrap();
    assert_eq!([requirements.version, requirements.struct_size, requirements.event_size, requirements.event_align, requirements.capacity],
        [1, 20, 12, 4, 4096]);
    let mut output = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(capture).unwrap());
    let mut query = [GUARD; 7];
    let status = unsafe { query_events(query.as_mut_ptr().add(1).cast(), 20) };
    words(&mut output, [0x4332_3135, 1, status as u32]);
    words(&mut output, query);

    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let samples: Vec<_> = (0..8192).map(|i| f32::from_bits(PHASES[i % PHASES.len()])).collect();
    for (m, caller) in MODES.into_iter().enumerate() {
        for (s, seed) in SEEDS.into_iter().enumerate() {
            for (schedule, parts) in PARTS.into_iter().enumerate() {
                for route in 0..3 {
                    let mut instance = module.instance(48_000.0, 4096).unwrap();
                    instance.check_identity(&program, &image).unwrap();
                    unsafe { *instance.raw_state().add(4) = seed as u32; }
                    let mut start = 0;
                    for &count in parts {
                        let end = start + count;
                        let events = local_events(start, end);
                        let mut audio = vec![f32::from_bits(GUARD); count + 2];
                        let active = &mut audio[1..count + 1];
                        let input = &samples[start..end];
                        let observed = observe(caller, || match route {
                            0 => instance.process_events(Some(input), active, &events),
                            1 => {
                                active.copy_from_slice(input);
                                let ptr = active.as_mut_ptr();
                                unsafe { process_events(instance.raw_state(), ptr.cast_const(), ptr, count as u32, events.as_ptr(), events.len() as u32) }
                            }
                            _ => instance.process_events_by_splitting(Some(input), active, &events),
                        });
                        words(&mut output, [1, m as u32, s as u32, schedule as u32, route, start as u32, count as u32, events.len() as u32]);
                        for event in &events { words(&mut output, [event.offset, event.index, event.value.to_bits()]); }
                        words(&mut output, observed);
                        words(&mut output, instance.state_bits().iter().copied());
                        words(&mut output, audio.iter().map(|value| value.to_bits()));
                        start = end;
                    }
                }
            }
        }

        // Exercise all 4,096 admitted records in one same-frame tie group.
        let mut maximum = vec![event(0, 0, 0x3f80_0000); 4096];
        maximum[4095] = event(0, 0, 0xc000_0000);
        let mut instance = module.instance(48_000.0, 4096).unwrap();
        let mut audio = [f32::from_bits(GUARD); 3];
        let observed = observe(caller, || instance.process_events(Some(&samples[..1]), &mut audio[1..2], &maximum));
        words(&mut output, [2, m as u32]);
        words(&mut output, observed);
        words(&mut output, instance.state_bits().iter().copied());
        words(&mut output, audio.map(f32::to_bits));

        let oversize = vec![event(0, 0, 0x3f80_0000); 4097];
        for fault in 0..13u32 {
            let mut state = [GUARD; 8];
            let state_ptr = unsafe { state.as_mut_ptr().add(1) };
            assert_eq!(unsafe { (exports.prepare)(state_ptr, 24, 48_000.0, 4096) }, 0);
            let mut data = [GUARD; 10];
            let audio = unsafe { data.as_mut_ptr().add(1).cast::<f32>() };
            let valid = [event(0, 0, 0xc000_0000), event(1, 0, 0x3f00_0000)];
            let invalid_offset = [valid[0], event(7, 0, 0x3f00_0000)];
            let invalid_index = [valid[0], event(1, 1, 0x3f00_0000)];
            let unsorted = [valid[1], valid[0]];
            let observed = observe(caller, || unsafe {
                let input = samples.as_ptr();
                match fault {
                    0 => process_events(state_ptr, input, audio, 7, invalid_offset.as_ptr(), 2),
                    1 => process_events(state_ptr, input, audio, 7, invalid_index.as_ptr(), 2),
                    2 => process_events(state_ptr, input, audio, 7, unsorted.as_ptr(), 2),
                    3 => process_events(state_ptr, input, audio, 7, ptr::null(), 1),
                    4 => process_events(state_ptr, input, audio, 7, oversize.as_ptr(), oversize.len() as u32),
                    5 => process_events(state_ptr, input, audio, 7, state_ptr.cast(), 1),
                    6 => process_events(state_ptr, input, audio, 7, audio.cast(), 1),
                    7 => process_events(state_ptr, input, audio, 0, valid.as_ptr(), 1),
                    8 => process_events(state_ptr, audio.cast_const(), audio.add(1), 7, valid.as_ptr(), 2),
                    9 => process_events(state_ptr, input, ptr::null_mut(), 7, valid.as_ptr(), 2),
                    10 => process_events(state_ptr, ptr::null(), ptr::null_mut(), 4097, ptr::null(), 0),
                    11 => process_events(ptr::null_mut(), input, audio, 7, valid.as_ptr(), 2),
                    _ => process_events(state_ptr, ptr::null(), ptr::null_mut(), 0, ptr::null(), 0),
                }
            });
            words(&mut output, [3, m as u32, fault]);
            words(&mut output, observed);
            words(&mut output, state);
            words(&mut output, data);
        }
    }
    words(&mut output, [0]);
    output.flush().unwrap();
    drop(module);
    drop(held);
}
