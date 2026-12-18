#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{
    host::{ExecutionMode, Instance, ParameterEvent, ProcessError},
    module::BlockV1,
    plan::Plan,
    table_audit,
};
use musicalqlang::table_resource::sha256;
use std::{
    env,
    ffi::c_void,
    fs,
    io::{BufWriter, Read, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Path, PathBuf},
    ptr,
};

const SOURCE: &str = include_str!("../docs/development/C204/wrap.aud");
const IMAGE: &str = "882443c901da360f86c659f38a01e318e6145713951b3b707326982f87c6a726";
const AUDIT: &str = "6a7bb2b1603412e9729b4fa3e209a00e045326e030691164260a5ec6d3b47667";
const SENTINEL: u32 = 0x7fc0_2050;
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];
const SCALES: [(u32, f32); 6] = [
    (0, 2.0),
    (63, -1.0),
    (63, 0.5),
    (64, -2.0),
    (128, 0.25),
    (4095, 1.0),
];
const TABLE: [f32; 3] = [-0.0, 0.5, -2.0];

fn compiled_plan() -> Plan {
    musicalqcompiler::compile(SOURCE, Some("NativeWrappedTable")).unwrap()
}

fn samples(seed: i32, index: u32, scale: f32) -> u32 {
    (TABLE[seed.wrapping_add(index as i32).rem_euclid(3) as usize] * scale).to_bits()
}

fn current_scale(position: u32) -> f32 {
    SCALES
        .iter()
        .rfind(|&&event| event.0 <= position)
        .unwrap()
        .1
}

fn record(out: &mut impl Write, words: impl IntoIterator<Item = u32>) {
    for word in words {
        out.write_all(&word.to_le_bytes()).unwrap();
    }
}

fn mxcsr() -> u32 {
    let mut value = 0;
    unsafe {
        std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags));
    }
    value
}

fn install(value: u32) {
    unsafe {
        std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, readonly, preserves_flags));
    }
}

fn observed<T>(mode: u32, process: impl FnOnce() -> T) -> (T, u32) {
    let previous = mxcsr();
    install(mode);
    let result = process();
    let measured = mxcsr();
    install(previous);
    (result, measured)
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const i8) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}

type Tick = unsafe extern "C" fn(*mut u32, *const f32, f32, f32) -> f32;
type Block = unsafe extern "C" fn(*mut u32, *const f32, *const BlockV1);

struct Raw(*mut c_void);

impl Raw {
    unsafe fn open(path: &Path) -> Self {
        let wide: Vec<_> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let handle = LoadLibraryW(wide.as_ptr());
        assert!(!handle.is_null());
        Self(handle)
    }

    unsafe fn symbol(&self, name: &[u8]) -> *mut c_void {
        let address = GetProcAddress(self.0, name.as_ptr().cast());
        assert!(!address.is_null());
        address
    }
}

impl Drop for Raw {
    fn drop(&mut self) {
        assert_ne!(unsafe { FreeLibrary(self.0) }, 0);
    }
}

#[test]
fn fixture_has_distinguishable_wrap_scale_and_event_tie() {
    let plan = compiled_plan();
    assert_eq!(plan.state_initial, [u32::MAX]);
    assert_eq!(plan.parameter_initial, [1.0_f32.to_bits()]);
    assert_eq!(samples(-1, 1, -2.0), 0);
    assert_eq!(samples(-1, 1, 2.0), 0x8000_0000);
    assert_eq!(current_scale(63), 0.5);
    assert_eq!(current_scale(64), -2.0);
}

#[test]
#[ignore = "Requires exact C204 image and reviewed bounded execution"]
fn replay_exact_native_wrapped_table() {
    let image = PathBuf::from(env::var_os("C205_IMAGE").expect("admitted image"));
    let capture = PathBuf::from(env::var_os("C205_CAPTURE").expect("exclusive capture"));
    let expected = env::var("C205_IMAGE_SHA256").expect("reviewed image digest");
    assert!(image.is_absolute() && capture.is_absolute());
    assert_eq!(expected, IMAGE, "wrong reviewed image digest before load");
    let image = fs::canonicalize(image).unwrap();
    let mut held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&image)
        .unwrap();
    let mut bytes = Vec::new();
    held.read_to_end(&mut bytes).unwrap();
    assert_eq!(sha256(&bytes), IMAGE);
    assert_eq!(
        sha256(&fs::read(image.with_extension("table-audit.json")).unwrap()),
        AUDIT
    );
    let object = fs::read(image.with_extension("obj")).unwrap();
    let map = fs::read_to_string(image.with_extension("map")).unwrap();
    let plan = compiled_plan();
    let facts = table_audit::audit_linked(&plan, &object, &bytes, &map).unwrap();
    assert_eq!(facts.sites.len(), 2);

    let target = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(capture)
        .unwrap();
    let mut out = BufWriter::new(target);
    out.write_all(b"MQC205\0\x01").unwrap();
    record(&mut out, [std::process::id()]);
    out.write_all(IMAGE.as_bytes()).unwrap();

    for mode in MODES {
        for (route, execution) in [ExecutionMode::Tick, ExecutionMode::Block]
            .into_iter()
            .enumerate()
        {
            for (variant, parts) in [&[4096][..], &[0, 1, 63, 64, 3968][..]]
                .into_iter()
                .enumerate()
            {
                let mut instance =
                    unsafe { Instance::load_prepared(&image, &plan, 48000.0, 4096) }.unwrap();
                instance.set_execution_mode(execution);
                let mut start = 0;
                for &count in parts {
                    let end = start + count;
                    let events: Vec<_> = SCALES
                        .iter()
                        .filter(|&&(offset, _)| (start..end).contains(&offset))
                        .map(|&(offset, value)| ParameterEvent {
                            offset: offset - start,
                            parameter: 0,
                            value,
                        })
                        .collect();
                    let mut output = vec![f32::from_bits(SENTINEL); count as usize + 2];
                    let (result, restored) = observed(mode, || {
                        instance.process_events(&[], &mut output[1..1 + count as usize], &events)
                    });
                    assert_eq!((result, restored), (Ok(()), mode));
                    let sample_words = output.into_iter().map(f32::to_bits).collect::<Vec<_>>();
                    assert_eq!(
                        (sample_words[0], *sample_words.last().unwrap()),
                        (SENTINEL, SENTINEL)
                    );
                    assert!(sample_words[1..1 + count as usize]
                        .iter()
                        .copied()
                        .eq((start..end).map(|i| samples(-1, i, current_scale(i)))));
                    assert_eq!(instance.state(), &[end.wrapping_sub(1)]);
                    assert_eq!(
                        instance.parameters()[0],
                        if end == 0 {
                            1.0
                        } else {
                            current_scale(end - 1)
                        }
                    );
                    record(
                        &mut out,
                        [
                            1,
                            mode,
                            route as u32,
                            variant as u32,
                            start,
                            count,
                            restored,
                            instance.state()[0],
                            instance.parameters()[0].to_bits(),
                        ],
                    );
                    record(&mut out, sample_words);
                    start = end;
                }
                assert_eq!(start, 4096);
                let mut refusal = [f32::from_bits(SENTINEL); 4];
                let bad = ParameterEvent {
                    offset: 4,
                    parameter: 0,
                    value: 2.0,
                };
                let (result, restored) =
                    observed(mode, || instance.process_events(&[], &mut refusal, &[bad]));
                assert_eq!(
                    (result, restored, instance.state(), instance.parameters()),
                    (
                        Err(ProcessError::InvalidEvents),
                        mode,
                        &[4095][..],
                        &[1.0][..]
                    )
                );
                assert_eq!(refusal.map(f32::to_bits), [SENTINEL; 4]);
                record(
                    &mut out,
                    [
                        2,
                        mode,
                        route as u32,
                        variant as u32,
                        restored,
                        instance.state()[0],
                        instance.parameters()[0].to_bits(),
                    ],
                );
                record(&mut out, refusal.map(f32::to_bits));
            }
        }
    }

    let raw = unsafe { Raw::open(&image) };
    let tick = unsafe { std::mem::transmute::<*mut c_void, Tick>(raw.symbol(b"mq_tick_v1\0")) };
    let block =
        unsafe { std::mem::transmute::<*mut c_void, Block>(raw.symbol(b"mq_process_v1\0")) };
    let context_words = plan.context_words();
    for mode in MODES {
        for seed in [i32::MIN, i32::MAX, -1] {
            for (route, count) in [(0, 7), (1, 7), (1, 0)] {
                let mut context = vec![0; context_words + 2];
                context[0] = SENTINEL;
                context[context_words + 1] = SENTINEL;
                context[1] = seed as u32;
                let state = context.as_mut_ptr().wrapping_add(1);
                let mut output = vec![f32::from_bits(SENTINEL); count as usize + 2];
                let parameter = [-2.0_f32];
                let desc = BlockV1 {
                    input: ptr::null(),
                    output: if count == 0 {
                        ptr::null_mut()
                    } else {
                        output.as_mut_ptr().wrapping_add(1)
                    },
                    frames: count,
                    sample_rate: 48000.0,
                };
                let (_, restored) = observed(mode, || unsafe {
                    if route == 0 {
                        for value in &mut output[1..1 + count as usize] {
                            *value = tick(state, parameter.as_ptr(), 0.0, 48000.0);
                        }
                    } else {
                        block(state, parameter.as_ptr(), &desc);
                    }
                });
                assert_eq!(
                    (restored, context[1], context[0], context[context_words + 1]),
                    (
                        mode,
                        seed.wrapping_add(count as i32) as u32,
                        SENTINEL,
                        SENTINEL
                    )
                );
                let sample_words = output.into_iter().map(f32::to_bits).collect::<Vec<_>>();
                assert_eq!(
                    (sample_words[0], *sample_words.last().unwrap()),
                    (SENTINEL, SENTINEL)
                );
                assert!(sample_words[1..1 + count as usize]
                    .iter()
                    .copied()
                    .eq((0..count).map(|i| samples(seed, i, -2.0))));
                record(
                    &mut out,
                    [
                        3,
                        mode,
                        route,
                        seed as u32,
                        count,
                        restored,
                        context[1],
                        context[0],
                        context[context_words + 1],
                        parameter[0].to_bits(),
                    ],
                );
                record(&mut out, sample_words);
            }
        }
    }
    drop(raw);
    drop(held);
    record(&mut out, [0]);
    out.flush().unwrap();
    out.get_ref().sync_all().unwrap();
}
