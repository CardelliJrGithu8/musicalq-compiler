//! Replay of C490's admitted internal Native planar images.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{compile, host::{Instance, ParameterEvent, ProcessError}, module::BlockV1};
use std::{env, ffi::c_void, fs, os::windows::ffi::OsStrExt, path::Path, process::Command};

const SENTINEL: u32 = 0x7fc0_0490;

fn mxcsr() -> u32 {
    let mut value = 0u32;
    unsafe { std::arch::asm!("stmxcsr [{p}]", p = in(reg) &mut value, options(nostack, preserves_flags)); }
    value
}

fn set_mxcsr(value: u32) {
    unsafe { std::arch::asm!("ldmxcsr [{p}]", p = in(reg) &value, options(nostack, preserves_flags)); }
}

struct RestoreFp(u32);
impl Drop for RestoreFp { fn drop(&mut self) { set_mxcsr(self.0); } }

fn input_samples(inputs: usize, frames: usize) -> Vec<Vec<f32>> {
    (0..inputs).map(|plane| (0..frames).map(|frame| ((frame + plane * 3) % 31) as f32 - 15.0).collect()).collect()
}

fn sample(input: &[Vec<f32>], output: usize, frame: usize, gain: f32) -> u32 {
    let phase = ((frame & 7) * 2) as f32;
    let input = if input.is_empty() { 0.0 }
        else if output == 0 { input.iter().skip(1).fold(input[0][frame], |sum, plane| sum + plane[frame]) }
        else { input[output % input.len()][frame] };
    let base = input * gain + phase;
    (if output == 0 { base } else { base + output as f32 }).to_bits()
}

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const std::ffi::c_char) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> i32;
}

struct Library(*mut c_void);
impl Drop for Library { fn drop(&mut self) { unsafe { FreeLibrary(self.0); } } }

type ProcessChannels = unsafe extern "C" fn(*mut u32, *const f32, *const BlockV1);

fn raw_entry(path: &Path) -> (Library, ProcessChannels) {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let dll = Library(unsafe { LoadLibraryW(wide.as_ptr()) });
    assert!(!dll.0.is_null());
    let entry = unsafe { GetProcAddress(dll.0, c"mq_process_channels_v1".as_ptr()) };
    assert!(!entry.is_null());
    (dll, unsafe { std::mem::transmute::<*mut c_void, ProcessChannels>(entry) })
}

fn embedded_pointer_arrays(root: &Path, backend: &str) {
    let source = fs::read_to_string(root.join("2-2/planar.aud")).unwrap();
    let plan = compile(&source, None).unwrap();
    let (_dll, entry) = raw_entry(&root.join("2-2").join(format!("{backend}.dll")));
    let mut context = vec![0u32; plan.context_words()];
    let zero = BlockV1 { input: std::ptr::null(), output: std::ptr::null_mut(), frames: 0, sample_rate: 48000.0 };
    let parameters = [1.0];
    set_mxcsr(0x9fe5);
    unsafe { entry(context.as_mut_ptr(), parameters.as_ptr(), &zero); }
    assert!(context.iter().all(|&word| word == 0));
    assert_eq!(mxcsr(), 0x9fe5);

    // Eight samples per output. Each 8-byte aligned output contains one
    // pointer array before the call. The first stores destroy those arrays.
    let input = input_samples(2, 8);
    let mut left = [0u64; 4];
    let mut right = [0u64; 4];
    left[..2].copy_from_slice(&[input[0].as_ptr() as u64, input[1].as_ptr() as u64]);
    let outputs = [left.as_mut_ptr() as u64, right.as_mut_ptr() as u64];
    right[..2].copy_from_slice(&outputs);
    let block = BlockV1 { input: left.as_ptr().cast(), output: right.as_mut_ptr().cast(), frames: 8, sample_rate: 48000.0 };
    unsafe { entry(context.as_mut_ptr(), parameters.as_ptr(), &block); }
    assert_eq!(mxcsr(), 0x9fe5);
    for (channel, values) in [left, right].iter().enumerate() {
        let samples = unsafe { std::slice::from_raw_parts(values.as_ptr().cast::<u32>(), 8) };
        for (frame, &word) in samples.iter().enumerate() { assert_eq!(word, sample(&input, channel, frame, 1.0)); }
    }
    assert_eq!(context[0], 8);
}

fn verify_render(root: &Path, outputs_root: &Path, backend: &str, cli: &Path) -> usize {
    let mut words = 0;
    for (shape, channels) in [("0-2", 2), ("8-8", 8)] {
        let out = outputs_root.join(shape);
        fs::create_dir(&out).unwrap();
        let result = Command::new(cli).arg("render").arg(root.join(shape).join("planar.aud"))
            .args(["--backend", backend, "--seconds", "0.001", &format!("--expect-{backend}-image")])
            .arg(root.join(shape).join(format!("{backend}.dll"))).arg("--out").arg(&out).output().unwrap();
        fs::write(out.join("stdout"), &result.stdout).unwrap();
        fs::write(out.join("stderr"), &result.stderr).unwrap();
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        let wav = fs::read(out.join(format!("{backend}.wav"))).unwrap();
        assert_eq!((&wav[..4], &wav[8..12]), (&b"RIFF"[..], &b"WAVE"[..]));
        let mut at = 12;
        let data = loop {
            let len = u32::from_le_bytes(wav[at + 4..at + 8].try_into().unwrap()) as usize;
            let end = at + 8 + len;
            if &wav[at..at + 4] == b"data" { break &wav[at + 8..end]; }
            at = end + (len & 1);
        };
        assert_eq!(data.len(), 48 * channels * 4);
        for (index, bytes) in data.chunks_exact(4).enumerate() {
            let expected = sample(&[], index % channels, index / channels, 0.5);
            assert_eq!(u32::from_le_bytes(bytes.try_into().unwrap()), expected);
            words += 1;
        }
    }
    words
}

#[test]
#[ignore = "Requires the admitted C490 images and bounded Native DSP launch"]
fn c490_internal_planar_native_replay() {
    let root = env::var_os("C490_ADMITTED_ROOT").expect("C490 images");
    let outputs_root = env::var_os("C490_RENDER_OUT").expect("C490 render output");
    let cli = env::var_os("C490_AUDIOC").expect("C490 admitted compiler");
    planar_replay(Path::new(&root), Path::new(&outputs_root), "native", Path::new(&cli));
}

#[test]
#[ignore = "Requires admitted C510 images and bounded Native DSP launch"]
fn c510_internal_allocated_planar_replay() {
    let root = env::var_os("C510_ADMITTED_ROOT").unwrap();
    let outputs_root = env::var_os("C510_RENDER_OUT").unwrap();
    let cli = env::var_os("C510_AUDIOC").unwrap();
    let root = Path::new(&root);
    planar_replay(root, Path::new(&outputs_root), "native-allocated", Path::new(&cli));
    crossed_pointer_aliases(root);
}

fn planar_replay(root: &Path, outputs_root: &Path, backend: &str, cli: &Path) {
    let _restore = RestoreFp(mxcsr());
    let mut images = 0;
    let mut words = 0;
    let mut refusals = 0;
    for inputs in 0..=8 {
        for outputs in 1..=8 {
            if inputs <= 1 && outputs == 1 { continue; }
            let case = root.join(format!("{inputs}-{outputs}"));
            let source = fs::read_to_string(case.join("planar.aud")).unwrap();
            let plan = compile(&source, None).unwrap();
            let frames = if inputs == 8 && outputs == 8 { 4096 } else { 33 };
            let input = input_samples(inputs, frames);
            let events = [ParameterEvent { offset: 0, parameter: 0, value: 1.0 }, ParameterEvent { offset: 7, parameter: 0, value: -0.5 },
                          ParameterEvent { offset: 7, parameter: 0, value: 0.25 }, ParameterEvent { offset: frames as u32 - 1, parameter: 0, value: 1.5 }];
            for (caller, in_place, lengths) in [(0x1f80, false, [frames, 0, 0]), (0x9fe5, true, [7, frames - 8, 1])] {
                let mut instance = unsafe { Instance::load(&case.join(format!("{backend}.dll")), &plan, 48000.0).unwrap() };
                assert_eq!(instance.channels(), Some((inputs, outputs)));
                let mut buffers = vec![vec![f32::from_bits(SENTINEL); frames]; inputs.max(outputs)];
                if in_place {
                    for (destination, source) in buffers.iter_mut().zip(&input) { destination.copy_from_slice(source); }
                }
                let mut start = 0;
                set_mxcsr(caller);
                for length in lengths.into_iter().filter(|&length| length != 0) {
                    let stop = start + length;
                    let active: Vec<_> = events.iter().filter(|event| (start..stop).contains(&(event.offset as usize)))
                        .map(|event| ParameterEvent { offset: event.offset - start as u32, parameter: event.parameter, value: event.value }).collect();
                    if in_place {
                        let mut lanes: Vec<_> = buffers.iter_mut().map(|lane| &mut lane[start..stop]).collect();
                        instance.process_channels_in_place(&mut lanes, &active).unwrap();
                    } else {
                        let input_lanes: Vec<_> = input.iter().map(|lane| &lane[start..stop]).collect();
                        let mut output_lanes: Vec<_> = buffers[..outputs].iter_mut().map(|lane| &mut lane[start..stop]).collect();
                        instance.process_channels_events(&input_lanes, &mut output_lanes, &active).unwrap();
                    }
                    assert_eq!(mxcsr(), caller);
                    start = stop;
                }
                assert_eq!(start, frames);
                for (channel, lane) in buffers[..outputs].iter().enumerate() {
                    for (frame, value) in lane.iter().enumerate() {
                        let gain = if frame == frames - 1 { 1.5 } else if frame >= 7 { 0.25 } else { 1.0 };
                        assert_eq!(value.to_bits(), sample(&input, channel, frame, gain), "{case:?} ch{channel} f{frame}");
                        words += 1;
                    }
                }
                assert_eq!(instance.state(), &[frames as u32]);
                assert_eq!(instance.parameters()[0].to_bits(), 1.5f32.to_bits());
                if in_place { continue; }
                let mut refused = events;
                refused[3].parameter = 1;
                let input_lanes: Vec<_> = input.iter().map(Vec::as_slice).collect();
                let mut output = vec![vec![f32::from_bits(SENTINEL); frames]; outputs];
                let mut destination: Vec<_> = output.iter_mut().map(Vec::as_mut_slice).collect();
                assert_eq!(instance.process_channels_events(&input_lanes, &mut destination, &refused), Err(ProcessError::InvalidEvents));
                assert_eq!(instance.state(), &[frames as u32]);
                assert_eq!(instance.parameters()[0].to_bits(), 1.5f32.to_bits());
                assert!(output.iter().flatten().all(|value| value.to_bits() == SENTINEL));
                assert_eq!(mxcsr(), caller);
                refusals += 1;
            }
            images += 1;
        }
    }
    embedded_pointer_arrays(root, backend);
    let wav = verify_render(root, outputs_root, backend, cli);
    assert_eq!((images, refusals, wav), (70, 70, 480));
    println!("{backend} verified {images} images, {words} PCM words, {wav} WAV words, {refusals} no-effect refusals, and embedded pointer arrays");
}

fn crossed_pointer_aliases(root: &Path) {
    let _restore = RestoreFp(mxcsr());
    let case = root.join("crossed");
    let source = fs::read_to_string(case.join("planar.aud")).unwrap();
    let plan = compile(&source, None).unwrap();
    let channels = plan.channels.as_ref().unwrap();
    assert_eq!((channels.inputs, channels.outputs.len()), (2, 3));
    assert_eq!(channels.outputs[0], channels.outputs[2]);
    let (_dll, entry) = raw_entry(&case.join("native-allocated.dll"));
    let mut context = vec![0u32; plan.context_words()];
    context[..plan.state_initial.len()].copy_from_slice(&plan.state_initial);
    let left = [1.0f32, 3.0, -4.0, 7.0, 9.0];
    let right = [-5.0f32, 6.0, -1.0, 2.0, 0.5];
    let (mut a, mut b, mut shared) = (left, right, [f32::from_bits(SENTINEL); 5]);
    let (a_ptr, b_ptr) = (a.as_mut_ptr(), b.as_mut_ptr());
    let input = [a_ptr.cast_const(), b_ptr.cast_const()];
    let mut output = [b_ptr, a_ptr, shared.as_mut_ptr()];
    let block = BlockV1 { input: input.as_ptr().cast(), output: output.as_mut_ptr().cast(), frames: 5, sample_rate: 65_536.0 };
    set_mxcsr(0x3fe5);
    unsafe { entry(context.as_mut_ptr(), std::ptr::null(), &block); }
    for frame in 0..5 {
        let step = frame as i32 - 4;
        assert_eq!(a[frame].to_bits(), (right[frame] + ((step >> 1) ^ 3) as f32).to_bits());
        assert_eq!(b[frame].to_bits(), (left[frame] + 1.0).to_bits());
        assert_eq!(b[frame].to_bits(), shared[frame].to_bits());
    }
    assert_eq!(context[0], 1);
    assert_eq!(mxcsr(), 0x3fe5);
    println!("C510 matched 15 words with crossed input/output pointers, repeated terminal output, and exact sample rate");
}
