#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqlang::{host::{Event, Exports, Module}, table_resource::sha256};
use std::{env, ffi::c_void, fs, io::{BufWriter, Read, Write}, mem::MaybeUninit,
    os::windows::fs::OpenOptionsExt, path::PathBuf, ptr};

const SYNTH: &str = include_str!("../docs/development/C470/stereo-synth.aud");
const EFFECT: &str = include_str!("../docs/development/C470/mono-to-stereo.aud");
const FRAMES: usize = 4096;
const GUARD: u32 = 0x7fc0_4710;
const EVENTS: [(usize, f32); 7] = [
    (0, 1.0), (0, -0.25), (1, -0.0), (17, 0.25), (2064, 0.75), (2065, -0.5), (4095, 1.0),
];

#[repr(C)]
struct SystemInfo {
    processor_architecture_and_reserved: u32,
    page_size: u32,
    minimum_address: *mut c_void,
    maximum_address: *mut c_void,
    active_processor_mask: usize,
    number_of_processors: u32,
    processor_type: u32,
    allocation_granularity: u32,
    processor_level: u16,
    processor_revision: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetSystemInfo(info: *mut SystemInfo);
    fn VirtualAlloc(address: *mut c_void, size: usize, allocation: u32, protection: u32) -> *mut c_void;
    fn VirtualProtect(address: *mut c_void, size: usize, protection: u32, previous: *mut u32) -> i32;
    fn VirtualFree(address: *mut c_void, size: usize, free_type: u32) -> i32;
}

struct GuardedInput<const N: usize> {
    allocation: *mut c_void,
    entry: *mut *const f32,
}

impl<const N: usize> GuardedInput<N> {
    fn new() -> Self {
        const RESERVE_COMMIT: u32 = 0x3000;
        const READ_WRITE: u32 = 4;
        const NO_ACCESS: u32 = 1;
        unsafe {
            let mut info = MaybeUninit::<SystemInfo>::uninit();
            GetSystemInfo(info.as_mut_ptr());
            let page_bytes = info.assume_init().page_size as usize;
            let pointer_bytes = std::mem::size_of::<[*const f32; N]>();
            assert!(page_bytes.is_power_of_two() && page_bytes >= pointer_bytes);
            let allocation = VirtualAlloc(ptr::null_mut(), page_bytes * 2, RESERVE_COMMIT, READ_WRITE);
            assert!(!allocation.is_null());
            let next_page = allocation.cast::<u8>().add(page_bytes);
            let entry = next_page.sub(pointer_bytes).cast();
            let input = Self { allocation, entry };
            let mut previous = 0;
            assert_ne!(VirtualProtect(next_page.cast(), page_bytes, NO_ACCESS, &mut previous), 0);
            assert_eq!(previous, READ_WRITE);
            input
        }
    }

    fn store(&mut self, signals: [*const f32; N]) -> *const *const f32 {
        unsafe { self.entry.copy_from_nonoverlapping(signals.as_ptr(), N); }
        self.entry
    }
}

impl<const N: usize> Drop for GuardedInput<N> {
    fn drop(&mut self) {
        const RELEASE: u32 = 0x8000;
        unsafe { VirtualFree(self.allocation, 0, RELEASE); }
    }
}

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

fn set_mxcsr(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, preserves_flags, readonly)); }
}

fn process(exports: Exports, with_events: bool, mode: u32, state: *mut u32, inputs: *const *const f32,
    outputs: *const *mut f32, frames: usize, events: &[Event]) -> i32 {
    let previous = mxcsr();
    set_mxcsr(mode);
    let status = unsafe {
        if with_events {
            let list = if events.is_empty() { ptr::null() } else { events.as_ptr() };
            exports.process_channels_events.unwrap()(state, inputs, outputs, frames as u32, list, events.len() as u32)
        } else {
            exports.process_channels.unwrap()(state, inputs, outputs, frames as u32)
        }
    };
    let observed = mxcsr();
    set_mxcsr(previous);
    assert_eq!(observed, mode);
    status
}

fn signal(frame: usize) -> f32 {
    ((frame * 13 % 37) as i32 - 18) as f32 / 8.0
}

fn expected(frame: usize, gain: f32, effect: bool) -> [u32; 2] {
    let table = [-0.0, 0.625, -0.25];
    let previous = table[(frame + 2) % 3];
    let next = table[frame % 3];
    let outputs = if effect { [signal(frame) * gain + previous, next - signal(frame) * 0.5] }
        else { [previous * gain, next * gain] };
    outputs.map(f32::to_bits)
}

fn record(trace: &mut impl Write, words: impl IntoIterator<Item = u32>) {
    for word in words { trace.write_all(&word.to_le_bytes()).unwrap(); }
}

#[test]
#[ignore = "Requires the exact C470 images and a reviewed bounded C471 launch"]
fn stereo_table_images_respect_declared_input_extents() {
    let capture = PathBuf::from(env::var_os("C471_CAPTURE").unwrap());
    let mut trace = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(capture).unwrap());
    let mut guarded_input = GuardedInput::new();
    for (shape, (label, source)) in [("SYNTH", SYNTH), ("EFFECT", EFFECT)].into_iter().enumerate() {
        let program = musicalqlang::compile(source, None).unwrap();
        let effect = shape == 1;
        for (route, name) in ["ORDINARY", "EVENTS"].into_iter().enumerate() {
            let key = format!("C471_{label}_{name}");
            let path = PathBuf::from(env::var_os(&key).unwrap());
            let mut held = fs::OpenOptions::new().read(true).share_mode(1).open(&path).unwrap();
            let mut bytes = Vec::new();
            held.read_to_end(&mut bytes).unwrap();
            assert_eq!(sha256(&bytes), env::var(format!("{key}_SHA")).unwrap());
            let module = unsafe { Module::load(&path) }.unwrap();
            let req = module.requirements();
            assert_eq!((req.input_count, req.output_count, req.state_bytes, req.parameter_count), (shape as u32, 2, 24, 1));
            let with_events = route == 1;
            assert_eq!(module.event_requirements().is_some(), with_events);
            let exports = unsafe { module.exports() };
            let schedule: &[(usize, f32)] = if with_events { &EVENTS } else { &[] };
            for mode in [0x1f80, 0x7fe5] {
                for (partition, blocks) in [&[FRAMES][..], &[0, 1, 17, 2047, 2031][..]].into_iter().enumerate() {
                    let mut native = module.instance(48000.0, FRAMES as u32).unwrap();
                    native.check_identity(&program, &path).unwrap();
                    let header: [u32; 4] = native.state_bits()[..4].try_into().unwrap();
                    let mut begin = 0;
                    let mut gain = 0.5;
                    for &frames in blocks {
                        let end = begin + frames;
                        let mut left = vec![f32::from_bits(GUARD); frames + 2];
                        let mut right = left.clone();
                        let separate: Vec<_> = (begin..end).map(signal).collect();
                        let inputs = if !effect || frames == 0 { ptr::null() } else if partition == 0 {
                            guarded_input.store([separate.as_ptr()])
                        } else {
                            left[1..=frames].copy_from_slice(&separate);
                            guarded_input.store([left.as_ptr().wrapping_add(1)])
                        };
                        let outputs = [left.as_mut_ptr().wrapping_add(1), right.as_mut_ptr().wrapping_add(1)];
                        let out_list = if frames == 0 { ptr::null() } else { outputs.as_ptr() };
                        let events: Vec<_> = schedule.iter().filter(|(frame, _)| (begin..end).contains(frame))
                            .map(|&(frame, value)| Event { offset: (frame - begin) as u32, index: 0, value }).collect();
                        assert_eq!(process(exports, with_events, mode, native.raw_state(), inputs, out_list, frames, &events), 0);
                        record(&mut trace, [shape as u32, route as u32, mode, partition as u32, begin as u32, frames as u32]);
                        for frame in begin..end {
                            for &(_, value) in schedule.iter().filter(|&&(offset, _)| offset == frame) { gain = value; }
                            let index = frame - begin + 1;
                            let actual = [left[index].to_bits(), right[index].to_bits()];
                            assert_eq!(actual, expected(frame, gain, effect), "{label}/{name}, block {begin}, frame {frame}");
                            record(&mut trace, actual);
                        }
                        for plane in [&left, &right] { assert_eq!([plane[0].to_bits(), plane[frames + 1].to_bits()], [GUARD; 2]); }
                        let state = [header[0], header[1], header[2], header[3], (end as u32).wrapping_sub(1), gain.to_bits()];
                        assert_eq!(native.state_bits(), state);
                        record(&mut trace, state);
                        begin = end;
                    }
                    assert_eq!(begin, FRAMES);
                }
                let mut native = module.instance(48000.0, FRAMES as u32).unwrap();
                let before = native.state_bits().to_vec();
                let mut left = [f32::from_bits(GUARD); 9];
                let mut right = left;
                let outputs = [left.as_mut_ptr().wrapping_add(1), right.as_mut_ptr()];
                let good_event = Event { offset: 0, index: 0, value: 0.75 };
                if effect {
                    let inputs = guarded_input.store([left.as_ptr()]);
                    let status = process(exports, with_events, mode, native.raw_state(), inputs, outputs.as_ptr(), 8, &[good_event]);
                    assert_eq!(status, 3);
                    assert_eq!(native.state_bits(), before);
                    assert!(left.iter().chain(&right).all(|word| word.to_bits() == GUARD));
                    record(&mut trace, [shape as u32, route as u32, mode, status as u32]);
                    record(&mut trace, before.iter().copied());
                }
                if with_events {
                    let signal = [0.25; 8];
                    let inputs = if effect { guarded_input.store([signal.as_ptr()]) } else { ptr::null() };
                    let events = [good_event, Event { offset: 7, index: 1, value: 1.0 }];
                    let status = process(exports, true, mode, native.raw_state(), inputs, outputs.as_ptr(), 8, &events);
                    assert_eq!(status, 4);
                    assert_eq!(native.state_bits(), before);
                    assert!(left.iter().chain(&right).all(|word| word.to_bits() == GUARD));
                    record(&mut trace, [shape as u32, route as u32, mode, status as u32]);
                    record(&mut trace, before);
                }
            }
        }
    }
    trace.flush().unwrap();
    println!("131072 exact PCM words, 288 checkpoint words and eight no-effect refusals");
}

#[path = "support/c475_native_sidechain_tables.rs"]
mod sidechain;

#[path = "support/c478_native_planar_tables.rs"]
mod planar;
