//! Size-bounded correctness fixture for the exact admitted C229 image.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqlang::{host::{Exports, Module}, table_resource::sha256};
use std::{env, fs, io::{BufWriter, Read, Write}, os::windows::fs::OpenOptionsExt, path::PathBuf, ptr, slice};

const SOURCE: &str = include_str!("../docs/development/C227/stereo_frame.aud");
const IMAGE: &str = "4e19ff12f8c0c35f49a4456173ba844c5cb4e52e5052948fe72756706271bbcc";
const ADMISSION: &str = "9bb636d382695883ff56624c211e94581bc85cb0aeadac0e0f1fd0924935c85e";
const QUERY: [u32; 12] = [1, 48, 24, 4, 0, 2, 2, 4096, 0, 0, 8000, 192000];
const STATE: [u32; 6] = [0x4155_4401, 4096, 48000f32.to_bits(), 6862752, u32::MAX, 0.25f32.to_bits()];
const GUARD: u32 = 0x7fc0_2300;
const MODES: [u32; 3] = [0x1f80, 0x9fc0, 0x7fe5];
const SEEDS: [i32; 3] = [-1, i32::MAX - 1, i32::MIN + 1];

fn current_mode() -> u32 {
    let mut value = 0u32;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

fn set_mode(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, readonly, preserves_flags)); }
}

fn observe(mode: u32, call: impl FnOnce() -> i32) -> (i32, u32) {
    let original = current_mode();
    set_mode(mode);
    let status = call();
    let after = current_mode();
    set_mode(original);
    (status, after)
}

fn inputs(start: usize, n: usize) -> [Vec<f32>; 2] {
    [(start..start + n).map(|i| (((3 * i + 2) % 17) as i32 - 8) as f32 * 0.125).collect(),
     (start..start + n).map(|i| (((5 * i + 4) % 19) as i32 - 9) as f32 * 0.0625).collect()]
}

fn words(trace: &mut impl Write, values: impl IntoIterator<Item = u32>) {
    for value in values { trace.write_all(&value.to_le_bytes()).unwrap(); }
}

struct Case {
    kind: u32,
    variant: u32,
    mode: u32,
    start: u32,
    requested: u32,
}

impl Case {
    fn record(&self, trace: &mut impl Write, result: (i32, u32), before: &[u32], after: &[u32], left: &[u32], right: &[u32]) {
        assert_eq!((before.len(), after.len(), right.len()), (6, 6, left.len()));
        assert_eq!(result.1, self.mode);
        words(trace, [self.kind, self.variant, self.mode, self.start, self.requested, left.len() as u32, result.0 as u32, result.1]);
        words(trace, before.iter().copied().chain(after.iter().copied()).chain(left.iter().copied()).chain(right.iter().copied()));
    }
}

struct AlignedPlane {
    // Both guard words and the logical plane have eight-byte alignment.
    storage: Vec<u64>,
    len: usize,
}

impl AlignedPlane {
    fn new(len: usize) -> Self {
        Self { storage: vec![(u64::from(GUARD) << 32) | u64::from(GUARD); len.div_ceil(2) + 2], len }
    }

    fn pointer(&mut self) -> *mut f32 { self.storage.as_mut_ptr().wrapping_add(1).cast() }

    fn word_slice(&self) -> &[u32] {
        // The u64 backing store is initialized and live throughout the call.
        unsafe { slice::from_raw_parts(self.storage.as_ptr().cast(), self.storage.len() * 2) }
    }

    fn check_guards(&self) {
        let words = self.word_slice();
        assert!(words[..2].iter().chain(&words[2 + self.len..]).all(|&word| word == GUARD));
    }
}

fn ready(exports: &Exports, bank: &mut [u32; 8]) {
    let state = bank.as_mut_ptr().wrapping_add(1);
    assert_eq!(unsafe { (exports.prepare)(state, 24, 48000.0, 4096) }, 0);
    assert_eq!(&bank[1..7], &STATE);
}

fn raw_success(exports: &Exports, trace: &mut impl Write, mode: u32, variant: u32, seed: i32, n: usize) {
    let mut bank = [GUARD; 8];
    ready(exports, &mut bank);
    bank[5] = seed as u32;
    let before = bank[1..7].to_vec();
    let state = bank.as_mut_ptr().wrapping_add(1);
    let samples = inputs(0, n);
    let mut source: [AlignedPlane; 2] = std::array::from_fn(|_| AlignedPlane::new(n));
    let mut dest: [AlignedPlane; 2] = std::array::from_fn(|_| AlignedPlane::new(n));
    let [in_l, in_r] = source.each_mut().map(AlignedPlane::pointer);
    let [out_l, out_r] = dest.each_mut().map(AlignedPlane::pointer);
    unsafe {
        ptr::copy_nonoverlapping(samples[0].as_ptr(), in_l, n);
        ptr::copy_nonoverlapping(samples[1].as_ptr(), in_r, n);
    }
    let input_ptrs = [in_l.cast_const(), if variant == 1 { in_l } else { in_r }.cast_const()];
    let output_ptrs = if variant == 2 { [in_r, in_l] } else { [out_l, out_r] };
    let (mut input_table, mut output_table) = (input_ptrs.as_ptr(), output_ptrs.as_ptr());
    if variant == 3 {
        assert!(n >= 4);
        let table = out_l.cast::<*mut f32>();
        unsafe { ptr::copy_nonoverlapping(output_ptrs.as_ptr(), table, 2); }
        output_table = table.cast_const();
    }
    if variant == 4 {
        assert!(n >= 4);
        let table = out_r.cast::<*const f32>();
        unsafe { ptr::copy_nonoverlapping(input_ptrs.as_ptr(), table, 2); }
        input_table = table.cast_const();
    }
    if n == 0 { input_table = ptr::null(); output_table = ptr::null(); }
    let process = exports.process_channels.unwrap();
    let result = observe(mode, || unsafe { process(state, input_table, output_table, n as u32) });
    assert_eq!(result, (0, mode));
    assert_eq!((bank[0], bank[7]), (GUARD, GUARD));
    for plane in source.iter().chain(&dest) { plane.check_guards(); }
    if variant != 2 {
        for (plane, expected) in source.iter().zip(&samples) {
            assert!(plane.word_slice()[2..2 + n].iter().copied().eq(expected.iter().map(|sample| sample.to_bits())));
        }
    }
    // The successful alias policy made these two ranges disjoint.
    let [left, right] = output_ptrs.map(|output| unsafe { slice::from_raw_parts(output.cast::<u32>(), n) });
    Case { kind: 2, variant, mode, start: 0, requested: n as u32 }
        .record(trace, result, &before, &bank[1..7], left, right);
}

fn raw_refusals(exports: &Exports, trace: &mut impl Write, mode: u32) {
    for variant in 0..8 {
        let mut bank = [GUARD; 8];
        ready(exports, &mut bank);
        let mut source = [0.25f32; 10];
        let source_ptr = source.as_mut_ptr();
        let mut dest = [AlignedPlane::new(8), AlignedPlane::new(8)];
        let [left, right] = dest.each_mut().map(AlignedPlane::pointer);
        let input = [source_ptr.cast_const(); 2];
        let mut output = [left, right];
        let mut input_table = input.as_ptr();
        let (mut requested, mut expected) = (8, 3);
        match variant {
            0 => input_table = ptr::null(),
            1 => output[1] = ptr::null_mut(),
            2 => output[1] = left,
            3 => output[0] = source_ptr.wrapping_add(1),
            4 => (),
            5 => { requested = 4097; expected = 2; }
            6 => { bank[1] ^= 1; expected = 1; }
            7 => output[1] = left.wrapping_add(1),
            _ => unreachable!(),
        }
        let before = bank;
        let state = bank.as_mut_ptr().wrapping_add(1);
        if variant == 4 { output[0] = state.cast(); }
        let result = observe(mode, || unsafe {
            (exports.process_channels.unwrap())(state, input_table, output.as_ptr(), requested)
        });
        assert_eq!(result, (expected, mode));
        assert_eq!(bank, before);
        assert_eq!(source, [0.25; 10]);
        for plane in &dest { assert!(plane.word_slice().iter().all(|&word| word == GUARD)); }
        Case { kind: 3, variant, mode, start: 0, requested }
            .record(trace, result, &before[1..7], &bank[1..7], &dest[0].word_slice()[2..10], &dest[1].word_slice()[2..10]);
    }
}

fn host_calls(module: &Module, image_path: &std::path::Path, trace: &mut impl Write, mode: u32) {
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    for (variant, partition) in [&[4096][..], &[0, 1, 63, 64, 3968][..]].into_iter().enumerate() {
        let mut instance = module.instance(48000.0, 4096).unwrap();
        instance.check_identity(&program, image_path).unwrap();
        assert_eq!(instance.state_bits(), &STATE);
        let mut start = 0;
        for &n in partition {
            let before = instance.state_bits().to_vec();
            let input = inputs(start, n);
            let mut left = vec![f32::from_bits(GUARD); n + 2];
            let mut right = left.clone();
            let result = observe(mode, || instance.process_channels(&[&input[0], &input[1]], &mut [&mut left[1..1 + n], &mut right[1..1 + n]]));
            assert_eq!(result, (0, mode));
            for buf in [&left, &right] { assert_eq!((buf[0].to_bits(), buf[n + 1].to_bits()), (GUARD, GUARD)); }
            let [left, right] = [left, right].map(|buf| buf[1..1 + n].iter().map(|sample| sample.to_bits()).collect::<Vec<_>>());
            Case { kind: 1, variant: variant as u32, mode, start: start as u32, requested: n as u32 }
                .record(trace, result, &before, instance.state_bits(), &left, &right);
            start += n;
        }
        assert_eq!(start, 4096);
    }
}

#[test]
fn fixture_matches_the_pinned_planar_layout() {
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    assert_eq!(musicalqlang::backend::module_identity(&program).unwrap(), STATE[3]);
    assert_eq!(program.state_bytes(), QUERY[2] as usize);
    assert_eq!(program.inputs.len(), 2);
    assert_eq!(program.outputs.len(), 2);
    assert_eq!(program.tables[0].elements, [0x8000_0000, 0x3f00_0000, 0xc000_0000]);
    assert_eq!(program.tables[1].elements, [0x3e80_0000, 0x3f80_0000]);
}

#[test]
#[ignore = "Requires the exact C229 image and fresh bounded native admission"]
fn replay_exact_native_stereo_table_image() {
    let image_path = PathBuf::from(env::var_os("C230_IMAGE").expect("admitted image"));
    let admission = PathBuf::from(env::var_os("C230_ADMISSION").expect("retained admission"));
    let output = PathBuf::from(env::var_os("C230_CAPTURE").expect("exclusive capture"));
    let expected = env::var("C230_IMAGE_SHA256").expect("reviewed image digest");
    assert!(image_path.is_absolute() && admission.is_absolute() && output.is_absolute());
    assert_eq!(sha256(&fs::read(&admission).unwrap()), ADMISSION, "wrong C229 admission before module load");
    let mut held = fs::OpenOptions::new().read(true).share_mode(1).open(&image_path).unwrap();
    let mut image = Vec::new();
    held.read_to_end(&mut image).unwrap();
    assert_eq!((expected.as_str(), sha256(&image).as_str()), (IMAGE, IMAGE), "image digest mismatch before module load");
    let module = unsafe { Module::load(&image_path) }.unwrap();
    let q = module.requirements();
    let query = [q.abi_version, q.struct_size, q.state_bytes, q.state_align, q.parameter_count, q.input_count,
        q.output_count, q.max_frames, q.latency_frames, q.scratch_bytes, q.minimum_sample_rate, q.maximum_sample_rate];
    assert_eq!(query, QUERY);
    assert!(module.event_requirements().is_none());
    let exports = unsafe { module.exports() };
    let mut trace = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(output).unwrap());
    trace.write_all(b"MQC230\0\x01").unwrap();
    words(&mut trace, [std::process::id()]);
    trace.write_all(IMAGE.as_bytes()).unwrap();
    words(&mut trace, query);
    for mode in MODES {
        host_calls(&module, &image_path, &mut trace, mode);
        for seed in SEEDS {
            for n in [0, 1, 7, 4096] { raw_success(&exports, &mut trace, mode, 0, seed, n); }
        }
        for variant in 1..=4 { raw_success(&exports, &mut trace, mode, variant, SEEDS[(variant as usize - 1) % 3], 17); }
        raw_refusals(&exports, &mut trace, mode);
    }
    trace.flush().unwrap();
}
