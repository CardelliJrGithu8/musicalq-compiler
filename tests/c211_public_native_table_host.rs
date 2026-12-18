//! Public mono ABI fixture for the exact C210 admitted DLL.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqlang::{host::Module, table_resource::sha256};
use std::{env, fs, io::{BufWriter, Read, Write}, os::windows::fs::OpenOptionsExt, path::PathBuf, ptr};

const SOURCE: &str = include_str!("../docs/development/C209/public_tables.aud");
const ADMISSION: &str = "d60ef8bd19e76c7b12f384f88562105aaecc4b1accb2987cd98fd457e09e93ea";
const IMAGE: &str = "b4d15cab30e07e92eb49271f6665279fddcb70af93f1cc5a2f06add89d980afe";
const QUERY: [u32; 12] = [1, 48, 24, 4, 1, 1, 1, 4096, 0, 0, 8000, 192000];
const GUARD: u32 = 0x7fc0_0211;
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];
const SEEDS: [i32; 5] = [-1, 0, 1, i32::MIN, i32::MAX];
const COUNTS: [usize; 5] = [0, 1, 7, 4095, 4096];
const GAINS: [u32; 3] = [0xc000_0000, 0x3f00_0000, 0x3f80_0000];
const PHASES: [u32; 26] = [
    0, 0x8000_0000, 1, 0x8000_0001, 0x0080_0000, 0x8080_0000,
    0x7f80_0000, 0xff80_0000, 0x7fc0_1234, 0x7f80_0001, 0x3f7f_ffff, 0xbf7f_ffff,
    0x3f80_0000, 0xbf80_0000, 0x3f00_0000, 0xbf00_0000, 0x3eaa_aaab, 0xbeaa_aaab,
    0x3e80_0000, 0xbe80_0000, 0x3f80_0001, 0xbf80_0001, 0x4aff_ffff, 0xcaff_ffff,
    0x4b00_0000, 0xcb00_0000,
];
const PARTITIONS: [&[usize]; 2] = [&[4096, 24], &[0, 7, 4032, 81, 0]];

fn phase(frame: usize) -> f32 { f32::from_bits(PHASES[frame % PHASES.len()]) }

fn mode() -> u32 {
    let mut value = 0;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

fn set_mode(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, readonly, preserves_flags)); }
}

fn observe(caller: u32, call: impl FnOnce() -> i32) -> [u32; 2] {
    let old = mode();
    set_mode(caller);
    let status = call();
    let restored = mode();
    set_mode(old);
    [status as u32, restored]
}

fn record(trace: &mut impl Write, values: impl IntoIterator<Item = u32>) {
    for word in values { trace.write_all(&word.to_le_bytes()).unwrap(); }
}

#[test]
fn public_table_host_fixture_binds_the_pinned_identity() {
    let program = musicalqlang::compile(SOURCE, Some("PublicTableObject")).unwrap();
    let plan = musicalqcompiler::public::lower(&program).unwrap();
    let layout = musicalqcompiler::public::Layout::new(&program, &plan).unwrap();
    assert_eq!(layout.state_bytes, QUERY[2]);
    assert_eq!(layout.fingerprint, musicalqlang::backend::module_identity(&program).unwrap());
    assert_eq!(plan.state_initial, [u32::MAX]);
    assert_eq!(plan.parameter_initial, [1.0f32.to_bits()]);
    assert_eq!(plan.tables, [vec![0x8000_0000, 0x3f00_0000, 0xc000_0000], vec![0x3e80_0000, 0x3f80_0000]]);
    assert!(PARTITIONS.iter().all(|p| p.iter().sum::<usize>() == 4120));
}

#[test]
#[ignore = "Requires the exact C210 checkpoint and a reviewed bounded run"]
fn public_table_host_replays_admitted_image() {
    let image = PathBuf::from(env::var_os("C211_IMAGE").expect("exact admitted image"));
    let admission = PathBuf::from(env::var_os("C211_ADMISSION").expect("exact C210 checkpoint"));
    let capture = PathBuf::from(env::var_os("C211_CAPTURE").expect("exclusive capture file"));
    assert!(image.is_absolute() && admission.is_absolute() && capture.is_absolute());
    assert_eq!(sha256(&fs::read(admission).unwrap()), ADMISSION);
    let held = fs::OpenOptions::new().read(true).share_mode(1).open(&image).unwrap();
    let mut bytes = Vec::new();
    (&held).take(4609).read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes.len(), 4608);
    assert_eq!(sha256(&bytes), IMAGE);
    let module = unsafe { Module::load(&image).unwrap() };
    let exports = unsafe { module.exports() };
    assert!(module.event_requirements().is_none() && exports.completion_info.is_none()
        && exports.completion_read.is_none() && exports.process_channels.is_none()
        && exports.process_channels_events.is_none());
    let mut trace = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(capture).unwrap());
    record(&mut trace, [0x4332_3131, 1]);
    let mut query = [GUARD; 14];
    assert_eq!(unsafe { (exports.query)(query.as_mut_ptr().add(1).cast(), 48) }, 0);
    assert_eq!(query[1..13], QUERY);
    record(&mut trace, query);

    let program = musicalqlang::compile(SOURCE, Some("PublicTableObject")).unwrap();
    let safe_input: Vec<f32> = (0..4120).map(phase).collect();
    for (schedule, partitions) in PARTITIONS.iter().enumerate() {
        let mut instance = module.instance(48_000.0, 4096).unwrap();
        instance.check_identity(&program, &image).unwrap();
        assert_eq!(instance.set_param(0, 0.5), 0);
        let mut start = 0;
        for &count in *partitions {
            let end = start + count;
            let mut output = vec![f32::from_bits(GUARD); count + 2];
            let observed = observe(MODES[schedule], || instance.process(Some(&safe_input[start..end]), &mut output[1..count + 1]));
            record(&mut trace, [1, schedule as u32, start as u32, count as u32]);
            record(&mut trace, observed);
            record(&mut trace, instance.state_bits().iter().copied());
            record(&mut trace, output.iter().map(|value| value.to_bits()));
            start = end;
        }
        assert_eq!(instance.reset(), 0);
        record(&mut trace, [2, schedule as u32]);
        record(&mut trace, instance.state_bits().iter().copied());
    }

    for (m, &caller) in MODES.iter().enumerate() {
        for (s, seed) in SEEDS.iter().copied().enumerate() {
            for count in COUNTS {
                for alias in [false, true] {
                    let mut state = [GUARD; 8];
                    let state_ptr = unsafe { state.as_mut_ptr().add(1) };
                    assert_eq!(unsafe { (exports.prepare)(state_ptr, 24, 48_000.0, 4096) }, 0);
                    unsafe { *state_ptr.add(4) = seed as u32; }
                    let gain = GAINS[(m + s) % GAINS.len()];
                    assert_eq!(unsafe { (exports.set_param)(state_ptr, 0, f32::from_bits(gain)) }, 0);
                    let mut output = vec![f32::from_bits(GUARD); count + 2];
                    let mut input = output.clone();
                    for (frame, sample) in input[1..count + 1].iter_mut().enumerate() { *sample = phase(frame); }
                    if alias { output.copy_from_slice(&input); }
                    let output_ptr = unsafe { output.as_mut_ptr().add(1) };
                    let input_ptr = if alias { output_ptr.cast_const() } else { unsafe { input.as_ptr().add(1) } };
                    let observed = observe(caller, || unsafe { (exports.process)(state_ptr, input_ptr, output_ptr, count as u32) });
                    assert!(input[1..count + 1].iter().enumerate().all(|(i, value)| value.to_bits() == phase(i).to_bits())
                        && input[0].to_bits() == GUARD && input[count + 1].to_bits() == GUARD);
                    record(&mut trace, [3, m as u32, s as u32, count as u32, u32::from(alias)]);
                    record(&mut trace, observed);
                    record(&mut trace, state);
                    record(&mut trace, output.iter().map(|value| value.to_bits()));
                }
            }
        }
    }

    for (m, &caller) in MODES.iter().enumerate() {
        for fault in 0..9u32 {
            let mut state = [GUARD; 8];
            let state_ptr = unsafe { state.as_mut_ptr().add(1) };
            assert_eq!(unsafe { (exports.prepare)(state_ptr, 24, 48_000.0, 4096) }, 0);
            let mut audio = [f32::from_bits(GUARD); 10];
            let input = [0.5; 7];
            let output = unsafe { audio.as_mut_ptr().add(1) };
            let observed = observe(caller, || unsafe {
                match fault {
                    0 => (exports.process)(state_ptr, ptr::null(), output, 1),
                    1 => (exports.process)(state_ptr, input.as_ptr(), ptr::null_mut(), 1),
                    2 => (exports.process)(state_ptr, output.cast_const(), output.add(1), 7),
                    3 => (exports.process)(state_ptr, output.add(1).cast_const(), output, 7),
                    4 => (exports.process)(state_ptr, state_ptr.cast(), output, 1),
                    5 => (exports.process)(state_ptr, input.as_ptr(), state_ptr.cast(), 1),
                    6 => (exports.process)(state_ptr, ptr::null(), ptr::null_mut(), 4097),
                    7 => (exports.process)(ptr::null_mut(), input.as_ptr(), output, 1),
                    _ => (exports.process)(state_ptr, ptr::null(), ptr::null_mut(), 0),
                }
            });
            record(&mut trace, [4, m as u32, fault]);
            record(&mut trace, observed);
            record(&mut trace, state);
            record(&mut trace, audio.iter().map(|value| value.to_bits()));
        }
    }
    record(&mut trace, [0]);
    trace.flush().unwrap();
    drop(module);
    drop(held);
}
