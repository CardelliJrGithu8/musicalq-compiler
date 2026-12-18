#![cfg(all(windows, target_arch = "x86_64"))]

#[path = "c316_static_choices.rs"]
mod c316;

use musicalqcompiler::{
    host::{ExecutionMode, Instance, ParameterEvent},
    module,
    plan::Plan,
    specialize::fold_static_choices,
};
use std::{arch::asm, fs, path::Path};

const IMAGES: [(&str, &str, bool, bool); 8] = [
    ("native/baseline", "native", false, false),
    ("native/specialized", "native", false, true),
    ("llvm-o0/baseline", "llvm", false, false),
    ("llvm-o0/specialized", "llvm", false, true),
    ("llvm-o3/baseline", "llvm", false, false),
    ("llvm-o3/specialized", "llvm", false, true),
    ("newer-llvm-baseline", "llvm", true, false),
    ("newer-native-specialized", "native", true, true),
];
const INPUT: [f32; 4] = [3.0, 3.0, -1.0, 1.0];
const PCM: [u32; 4] = [0x8000_0000, 0x7fc1_2345, 0x7fc1_2345, 0x8000_0000];
const STATE: [[u32; 4]; 4] = [
    [0x8000_0000, 1, 0xcf00_0000, 0x4040_0000],
    [0x8000_0001, 0, 0xcf00_0000, 0x4040_0000],
    [0x8000_0000, 1, 0xcf00_0000, 0xbf80_0000],
    [0x8000_0001, 0, 0xcf00_0000, 0x3f80_0000],
];
const EVENTS: [(usize, f32); 5] = [(0, 2.0), (1, 1.0), (1, 4.0), (2, 2.0), (3, 0.0)];

fn mxcsr() -> u32 {
    let mut value = 0u32;
    unsafe {
        asm!("stmxcsr [{word}]", word = in(reg) &mut value, options(nostack, preserves_flags))
    };
    value
}

fn set_mxcsr(value: u32) {
    unsafe {
        asm!("ldmxcsr [{word}]", word = in(reg) &value, options(nostack, readonly, preserves_flags))
    };
}

struct RestoreMxcsr(u32);

impl Drop for RestoreMxcsr {
    fn drop(&mut self) {
        set_mxcsr(self.0);
    }
}

fn plans(newer: bool) -> (Plan, Plan) {
    let original = c316::fixture(newer);
    let specialized = fold_static_choices(&original).unwrap().plan;
    (original, specialized)
}

#[test]
fn image_fixture_descriptors_and_rebased_events() {
    for newer in [false, true] {
        let (baseline, candidate) = plans(newer);
        let original = module::descriptor(&baseline).unwrap();
        let transformed = module::descriptor(&candidate).unwrap();
        let header = |bytes: &[u8]| {
            bytes[..module::HEADER_BYTES]
                .chunks_exact(4)
                .enumerate()
                .filter(|(i, _)| !matches!(i, 1 | 13))
                .map(|(_, field)| u32::from_le_bytes(field.try_into().unwrap()))
                .collect::<Vec<_>>()
        };
        assert_eq!(header(&original), header(&transformed));
        assert_eq!(
            original.len() - transformed.len(),
            if newer { 12 } else { 0 }
        );
        assert_ne!(original, transformed);
    }
    let tied = events(1, 3);
    assert_eq!(
        tied.iter()
            .map(|event| (event.offset, event.value))
            .collect::<Vec<_>>(),
        [(0, 1.0), (0, 4.0), (1, 2.0)]
    );
}

fn events(first: usize, end: usize) -> Vec<ParameterEvent> {
    EVENTS
        .iter()
        .filter(|&&(frame, _)| first <= frame && frame < end)
        .map(|&(frame, value)| ParameterEvent {
            offset: (frame - first) as u32,
            parameter: 0,
            value,
        })
        .collect()
}

#[test]
#[ignore = "requires the exact eight admitted C316 images and a bounded launch"]
fn admitted_images_preserve_native_choices() {
    let directory = std::env::var_os("MUSICALQ_C317_IMAGES").expect("admitted image root");
    let directory = Path::new(&directory);
    assert!(directory.is_absolute());
    let common = plans(false);
    let extended = plans(true);
    let _restore = RestoreMxcsr(mxcsr());
    for (path, name, newer, specialized) in IMAGES {
        let (baseline, candidate) = if newer { &extended } else { &common };
        let (expected, crossed) = if specialized {
            (candidate, baseline)
        } else {
            (baseline, candidate)
        };
        let image = directory.join(path).join(format!("{name}.dll"));
        let descriptor = module::descriptor(expected).unwrap();
        assert_eq!(
            fs::read(image.with_extension("descriptor.bin")).unwrap(),
            descriptor,
            "{path}"
        );
        let error = unsafe { Instance::load_prepared(&image, crossed, 48000.0, 4) }
            .err()
            .unwrap();
        let (refusal, message) = if newer {
            (
                "descriptor-header",
                "incompatible module ABI, layout, policy or capacity",
            )
        } else {
            (
                "semantic-plan-identity",
                "module semantic Plan identity mismatch",
            )
        };
        assert_eq!(error, message, "{path}");
        println!("C317 refusal {path} {refusal}");
        let mut instance =
            unsafe { Instance::load_prepared(&image, expected, 48000.0, 4) }.unwrap();
        for caller in [0x1f80, 0x3f80, 0x5fa0, 0xffc0] {
            for (label, mode, stops) in [
                ("tick", ExecutionMode::Tick, &[1, 2, 3, 4][..]),
                ("whole", ExecutionMode::Block, &[4][..]),
                ("split", ExecutionMode::Block, &[1, 3, 4][..]),
            ] {
                instance.reset();
                instance.set_execution_mode(mode);
                let mut output = [f32::from_bits(0xdead_beef); 4];
                let mut first = 0;
                for &end in stops {
                    let events = events(first, end);
                    set_mxcsr(caller);
                    let result = instance.process_events(
                        &INPUT[first..end],
                        &mut output[first..end],
                        &events,
                    );
                    let restored = mxcsr();
                    assert_eq!(restored, caller, "{path} {label} {end}");
                    result.unwrap();
                    let pcm = output[first..end]
                        .iter()
                        .map(|word| word.to_bits())
                        .collect::<Vec<_>>();
                    assert_eq!(pcm, PCM[first..end], "{path} {label} {end}");
                    assert_eq!(instance.state(), STATE[end - 1], "{path} {label} {end}");
                    println!("C317 run {path} {label} {caller:04x} {first} {end} {pcm:08x?} {:08x?} {restored:04x}",
                             instance.state());
                    first = end;
                }
                assert_eq!(first, 4);
            }
        }
    }
}
