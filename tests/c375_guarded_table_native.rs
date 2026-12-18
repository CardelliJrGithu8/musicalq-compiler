#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{host::Instance, module::BlockV1, plan::{DelayPolicy, Plan}};
use musicalqlang::table_resource::sha256;
use std::{ffi::c_void, fs, io::Write, os::windows::ffi::OsStrExt, path::{Path, PathBuf}};

const SOURCE: &str = include_str!("../docs/development/C373/table_wrap.aud");
const SEEDS: &[[i32; 8]] = &[
    [-1; 8],
    [0, 1, 2, -1, -2, -3, i32::MIN, i32::MAX],
    [i32::MAX, i32::MIN, i32::MAX - 1, i32::MIN + 1, 7, -8, 9, -10],
    [i32::MIN + 1, i32::MAX - 1, -65_537, 65_538, 345, -765, i32::MAX, i32::MIN],
    [121, -212, 345, -456, 567, -678, 789, -890],
];
const STEPS: [i32; 8] = [1, 2, 3, 4, -1, -2, i32::MAX, -i32::MAX];
const PARTITIONS: &[(&str, &[usize])] = &[
    ("wide", &[0, 1, 4096]),
    ("split", &[0, 1, 7, 63, 1000, 3026]),
];
const SENTINEL: u32 = 0x7fc0_3751;
type Process = unsafe extern "C" fn(*mut u32, *const f32, *const BlockV1);

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const i8) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}

struct Image(*mut c_void);
impl Image {
    fn load(path: &Path, plan: &Plan, digest: &str) -> Self {
        assert_eq!(sha256(&fs::read(path).unwrap()), digest);
        // The reviewed launcher holds this exact image read-only through every call.
        drop(unsafe { Instance::load(path, plan, 48000.0) }.unwrap());
        let wide: Vec<_> = fs::canonicalize(path).unwrap().as_os_str().encode_wide().chain([0]).collect();
        let image = unsafe { LoadLibraryW(wide.as_ptr()) };
        assert!(!image.is_null());
        Self(image)
    }

    fn process(&self) -> Process {
        let export = unsafe { GetProcAddress(self.0, c"mq_process_v1".as_ptr()) };
        assert!(!export.is_null());
        unsafe { std::mem::transmute::<*mut c_void, Process>(export) }
    }
}
impl Drop for Image {
    fn drop(&mut self) {
        unsafe { FreeLibrary(self.0); }
    }
}

fn csr() -> u32 {
    let mut word = 0;
    unsafe {
        std::arch::asm!("stmxcsr [{ptr}]", ptr = in(reg) &mut word, options(nostack, preserves_flags));
    }
    word
}

struct FpRestore(u32);
impl FpRestore {
    fn set(mode: u32) -> Self {
        let old = csr();
        unsafe { std::arch::asm!("ldmxcsr [{ptr}]", ptr = in(reg) &mode, options(nostack, preserves_flags)); }
        Self(old)
    }
}
impl Drop for FpRestore {
    fn drop(&mut self) {
        unsafe { std::arch::asm!("ldmxcsr [{ptr}]", ptr = in(reg) &self.0, options(nostack, preserves_flags)); }
    }
}

fn expected(state: &mut [i32; 8]) -> u32 {
    let mut half_units = 0;
    for (lane, (index, step)) in state.iter_mut().zip(STEPS).enumerate() {
        half_units += [0, 1, -4][index.rem_euclid(3) as usize] * (1 << (3 * lane));
        *index = index.wrapping_add(step);
    }
    (half_units as f32 * 0.5).to_bits()
}

fn capture(process: Process, plan: &Plan, seed: [i32; 8], sizes: &[usize], mode: u32, file: &Path) {
    let mut context = vec![0u32; plan.context_words()];
    context[..8].copy_from_slice(&seed.map(|x| x as u32));
    let mut state = seed;
    let mut file = std::io::BufWriter::new(fs::File::create_new(file).unwrap());
    let mut frame = 0;
    for &size in sizes {
        let mut samples = vec![f32::from_bits(SENTINEL); size + 2];
        let before_zero = context.clone();
        let block = BlockV1 {
            input: std::ptr::null(), output: if size == 0 { std::ptr::null_mut() } else { samples[1..].as_mut_ptr() },
            frames: size as u32, sample_rate: 48000.0,
        };
        {
            let _restore = FpRestore::set(mode);
            // The reviewed launch binds the selected block export, zero-frame guard and supported layout.
            unsafe { process(context.as_mut_ptr(), std::ptr::null(), &block) };
            assert_eq!(csr(), mode);
        }
        if size == 0 {
            assert_eq!(context, before_zero);
        }
        assert_eq!(samples[0].to_bits(), SENTINEL);
        assert_eq!(samples[size + 1].to_bits(), SENTINEL);
        for sample in &samples[1..1 + size] {
            let want = expected(&mut state);
            assert_eq!(sample.to_bits(), want, "frame {frame} seed {seed:?} mode {mode:x}");
            file.write_all(&sample.to_bits().to_le_bytes()).unwrap();
            frame += 1;
        }
        assert_eq!(context[..8], state.map(|index| index as u32));
        for word in &context[..8] {
            file.write_all(&word.to_le_bytes()).unwrap();
        }
    }
    assert_eq!(frame, 4097);
    file.flush().unwrap();
}

#[test]
#[ignore = "requires exact admitted C375 artifacts and a bounded native launch"]
fn c375_guarded_wavetable_uses_exact_wrapped_words() {
    let root = PathBuf::from(std::env::var_os("MUSICALQ_C375_IMAGES").unwrap());
    let out = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let plan = Plan::lower_with_delays(&musicalqlang::compile(SOURCE, None).unwrap(), DelayPolicy::Ring).unwrap();
    assert_eq!(plan.state_initial, vec![u32::MAX; 8]);
    assert!(!plan.has_input && plan.channels.is_none() && plan.delays.is_empty() && plan.parameter_initial.is_empty());
    let opt = std::env::var("MUSICALQ_TABLE_OPT").unwrap_or_else(|_| String::from("3"));
    let images = match opt.as_str() {
        "0" => [
            ("baseline-0", "fd7ad1aa42c8c978e446e0ff293ddcd6afeed6438397a2b004b8a78153e36eb8"),
            ("guarded-0", "3a87b9a2e4a1e37e605bc5ba513e950cf13fd637769b55e0fde2b24f1075e6b0"),
        ],
        "3" => [
            ("baseline-3", "d47db654f63e70a2091e7c26830033d9b6f35cad39336bf0619493809a17cb21"),
            ("guarded-3", "60d6436d0514ca3afa86b6473e92701835f254dcd1efe86e8100d0725b63de4f"),
        ],
        _ => panic!("unexpected admitted profile {opt}"),
    };
    for (label, digest) in images {
        let directory = root.join(label);
        assert_eq!(fs::read(directory.join("llvm-lanes.plan")).unwrap(), plan.dump().as_bytes());
        let image = Image::load(&directory.join("llvm-lanes.dll"), &plan, digest);
        let process = image.process();
        for (id, &seed) in SEEDS.iter().enumerate() {
            for &(partition, sizes) in PARTITIONS {
                for mode in [0x1f80, 0x7fa5, 0x9fc0] {
                    capture(process, &plan, seed, sizes, mode, &out.join(format!("{label}-{id}-{partition}-{mode:x}.bin")));
                }
            }
        }
    }
    println!("opt={opt}\nhost_avx2={}\ntraces=60\nframes_per_trace=4097", std::is_x86_feature_detected!("avx2"));
}
