use super::{build_f32_ring_native, build_i32_ring_native, build_literal_ring_native, build_native_ring, ordinary_native_object, verify_native_object, Backend};
use crate::{module, native, plan::{DelayPolicy, Plan, MAX_RING_CAPACITY}, table_audit::verify_internal_native_text};
use std::{fs, path::{Path, PathBuf}};

fn u16le(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(data[offset..offset + 2].try_into().unwrap())
}

fn u32le(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
}

fn section_file_offset(image: &[u8], pe: usize, rva: u32) -> usize {
    let sections = pe + 24 + u16le(image, pe + 20) as usize;
    for index in 0..u16le(image, pe + 6) as usize {
        let header = sections + 40 * index;
        let start = u32le(image, header + 12);
        let length = u32le(image, header + 8);
        if (start..start + length).contains(&rva) {
            return (u32le(image, header + 20) + rva - start) as usize;
        }
    }
    panic!("reference RVA outside linked sections");
}

#[test]
fn c398_literal_ring_images_bind_exact_coff_and_exports() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = include_str!("../../docs/development/C397/literal-ring.aud");
    let program = musicalqlang::compile(source, None).unwrap();
    let ring = Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap();
    let output = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let mut invalid = ring.clone();
    invalid.delays[0].write = Some(invalid.values.len());
    assert!(build_literal_ring_native(&invalid, &output.join("invalid-write")).is_err());
    assert!(!output.join("invalid-write").exists());
    let reference = root.join("artifacts/development-C397/review-01/build-02-data");
    for capacity in [1, 1025, MAX_RING_CAPACITY] {
        let mut plan = ring.clone();
        plan.delays[0].capacity = capacity;
        let dir = output.join(capacity.to_string());
        let artifact = build_literal_ring_native(&plan, &dir).unwrap();
        assert_eq!(artifact.backend, Backend::Native);
        let descriptor = module::descriptor(&plan).unwrap();
        assert_eq!(descriptor, fs::read(artifact.dll.with_extension("descriptor.bin")).unwrap());
        let (tick, block) = native::encode_literal_ring(&plan).unwrap();
        for (mode, entry) in [("tick", &tick), ("block", &block)] {
            let expected = reference.join(format!("c397-literal-ring-{capacity}-{mode}/native.bin"));
            assert_eq!(entry.bytes, fs::read(expected).unwrap());
        }
        let compiled = ordinary_native_object(tick.bytes, &block.bytes, &descriptor).unwrap();
        let object = fs::read(&artifact.object).unwrap();
        let image = fs::read(&artifact.dll).unwrap();
        verify_native_object(&compiled, &object).unwrap();
        verify_internal_native_text(&image, &compiled.text, compiled.block_offset, compiled.query_offset).unwrap();

        if capacity != 1025 { continue; }
        let site = compiled.text.windows(5).position(|bytes| bytes == [0xf3, 0x0f, 0x10, 0x84, 0x81]).unwrap();
        let object_text = u32le(&object, 40) as usize;
        let mut bad_object = object.clone();
        bad_object[object_text + site + 4] = 0x41;
        let error = verify_native_object(&compiled, &bad_object).unwrap_err();
        assert!(error.contains("differs from the requested Plan encoding"));
        fs::write(dir.join("refused-scale.obj"), bad_object).unwrap();
        fs::write(dir.join("refused-scale.txt"), error).unwrap();

        let pe = u32le(&image, 0x3c) as usize;
        let text_rva = u32le(&image, pe + 24 + 20);
        let mut bad_offset = image.clone();
        bad_offset[section_file_offset(&image, pe, text_rva) + site + 5] ^= 4;
        let error = verify_internal_native_text(&bad_offset, &compiled.text, compiled.block_offset, compiled.query_offset).unwrap_err();
        assert!(error.contains("text differs from the object"));
        fs::write(dir.join("refused-history.dll"), bad_offset).unwrap();
        fs::write(dir.join("refused-history.txt"), error).unwrap();

        let export_directory = section_file_offset(&image, pe, u32le(&image, pe + 24 + 112));
        let addresses = section_file_offset(&image, pe, u32le(&image, export_directory + 28));
        let block_rva = text_rva + compiled.block_offset;
        let slot = (0..3).map(|i| addresses + i * 4).find(|at| u32le(&image, *at) == block_rva).unwrap();
        let mut bad_entry = image;
        bad_entry[slot..slot + 4].copy_from_slice(&(block_rva + 1).to_le_bytes());
        let error = verify_internal_native_text(&bad_entry, &compiled.text, compiled.block_offset, compiled.query_offset).unwrap_err();
        assert!(error.contains("export differs from the object entry"));
        fs::write(dir.join("refused-block-entry.dll"), bad_entry).unwrap();
        fs::write(dir.join("refused-block-entry.txt"), error).unwrap();
    }
}

#[test]
fn c402_computed_ring_images_bind_exact_signed_clamp_and_exports() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = include_str!("../../docs/development/C401/computed-ring.aud");
    let program = musicalqlang::compile(source, None).unwrap();
    let ring = Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap();
    let output = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap()).join("computed");
    let reference = workspace.join("artifacts/development-C401/review-01/build-03-data");
    for capacity in [1, 1025, MAX_RING_CAPACITY] {
        let mut plan = ring.clone();
        plan.delays[0].capacity = capacity;
        let dir = output.join(capacity.to_string());
        let artifact = build_i32_ring_native(&plan, &dir).unwrap();
        assert_eq!(artifact.backend, Backend::Native);
        let descriptor = module::descriptor(&plan).unwrap();
        assert_eq!(descriptor, fs::read(artifact.dll.with_extension("descriptor.bin")).unwrap());
        let (tick, block) = native::encode_i32_ring(&plan).unwrap();
        for (mode, entry) in [("tick", &tick), ("block", &block)] {
            let expected = reference.join(format!("c401-computed-ring-{capacity}-{mode}/native.bin"));
            assert_eq!(entry.bytes, fs::read(expected).unwrap());
        }
        let compiled = ordinary_native_object(tick.bytes, &block.bytes, &descriptor).unwrap();
        let object = fs::read(&artifact.object).unwrap();
        let image = fs::read(&artifact.dll).unwrap();
        verify_native_object(&compiled, &object).unwrap();
        verify_internal_native_text(&image, &compiled.text, compiled.block_offset, compiled.query_offset).unwrap();

        if capacity != 1025 { continue; }
        let lower = compiled.text.windows(4).position(|bytes| bytes == [0x41, 0x0f, 0x4c, 0xc0]).unwrap();
        let object_text = u32le(&object, 40) as usize;
        let mut bad_clamp = object;
        bad_clamp[object_text + lower + 2] = 0x42;
        let error = verify_native_object(&compiled, &bad_clamp).unwrap_err();
        assert!(error.contains("differs from the requested Plan encoding"));
        fs::write(dir.join("refused-unsigned-clamp.obj"), bad_clamp).unwrap();
        fs::write(dir.join("refused-unsigned-clamp.txt"), error).unwrap();

        let load = compiled.text.windows(5).position(|bytes| bytes == [0xf3, 0x0f, 0x10, 0x84, 0x81]).unwrap();
        let pe = u32le(&image, 0x3c) as usize;
        let text_rva = u32le(&image, pe + 24 + 20);
        let text_offset = section_file_offset(&image, pe, text_rva);
        let mut bad_offset = image;
        bad_offset[text_offset + load + 5] ^= 4;
        let error = verify_internal_native_text(&bad_offset, &compiled.text, compiled.block_offset, compiled.query_offset).unwrap_err();
        assert!(error.contains("text differs from the object"));
        fs::write(dir.join("refused-computed-history.dll"), bad_offset).unwrap();
        fs::write(dir.join("refused-computed-history.txt"), error).unwrap();
    }
}

#[test]
fn c408_float_ring_images_bind_exact_clamp_and_rounding() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = include_str!("../../docs/development/C407/float-ring.aud");
    let program = musicalqlang::compile(source, None).unwrap();
    let ring = Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap();
    let output = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap()).join("float");
    let reference = workspace.join("artifacts/development-C407/review-01/build-01-data");
    for capacity in [1, 1025, MAX_RING_CAPACITY] {
        let mut plan = ring.clone();
        plan.delays[0].capacity = capacity;
        let dir = output.join(capacity.to_string());
        let artifact = build_f32_ring_native(&plan, &dir).unwrap();
        assert_eq!(artifact.backend, Backend::Native);
        let descriptor = module::descriptor(&plan).unwrap();
        assert_eq!(descriptor, fs::read(artifact.dll.with_extension("descriptor.bin")).unwrap());
        let (tick, block) = native::encode_f32_ring(&plan).unwrap();
        for (mode, entry) in [("tick", &tick), ("block", &block)] {
            let expected = reference.join(format!("c407-float-ring-{capacity}-{mode}/native.bin"));
            assert_eq!(entry.bytes, fs::read(expected).unwrap());
        }
        let compiled = ordinary_native_object(tick.bytes, &block.bytes, &descriptor).unwrap();
        let object = fs::read(&artifact.object).unwrap();
        let image = fs::read(&artifact.dll).unwrap();
        verify_native_object(&compiled, &object).unwrap();
        verify_internal_native_text(&image, &compiled.text, compiled.block_offset, compiled.query_offset).unwrap();

        if capacity != 1025 { continue; }
        let lower = compiled.text.windows(4).position(|bytes| bytes == [0xf3, 0x0f, 0x5f, 0xc1]).unwrap();
        let object_text = u32le(&object, 40) as usize;
        let mut bad_clamp = object;
        bad_clamp[object_text + lower + 3] = 0xc8;
        let error = verify_native_object(&compiled, &bad_clamp).unwrap_err();
        assert!(error.contains("differs from the requested Plan encoding"));
        fs::write(dir.join("refused-reversed-clamp.obj"), bad_clamp).unwrap();
        fs::write(dir.join("refused-reversed-clamp.txt"), error).unwrap();

        let conversion = compiled.text.windows(4).position(|bytes| bytes == [0xf3, 0x0f, 0x2d, 0xc0]).unwrap();
        let pe = u32le(&image, 0x3c) as usize;
        let text_rva = u32le(&image, pe + 24 + 20);
        let text_offset = section_file_offset(&image, pe, text_rva);
        let mut truncated = image;
        truncated[text_offset + conversion + 2] = 0x2c;
        let error = verify_internal_native_text(&truncated, &compiled.text, compiled.block_offset, compiled.query_offset).unwrap_err();
        assert!(error.contains("text differs from the object"));
        fs::write(dir.join("refused-truncating-conversion.dll"), truncated).unwrap();
        fs::write(dir.join("refused-truncating-conversion.txt"), error).unwrap();
    }
}

#[test]
fn c412_cross_fed_ring_images_bind_both_history_ranges() {
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = include_str!("../../docs/development/C411/cross-fed-rings.aud");
    let program = musicalqlang::compile(source, None).unwrap();
    let original = Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap();
    let output = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap()).join("mixed");
    let reference = workspace.join("artifacts/development-C411/review-01/build-01-data");
    for (first, second) in [(1, 1025), (1025, 3), (MAX_RING_CAPACITY, 1025)] {
        let mut plan = original.clone();
        plan.delays[0].capacity = first;
        plan.delays[1].capacity = second;
        let dir = output.join(format!("{first}-{second}"));
        let artifact = build_native_ring(&plan, &dir).unwrap();
        assert_eq!(artifact.backend, Backend::Native);
        assert_eq!(artifact.dll.file_name().unwrap(), "native-f32-ring.dll");
        let descriptor = module::descriptor(&plan).unwrap();
        assert_eq!(descriptor, fs::read(artifact.dll.with_extension("descriptor.bin")).unwrap());
        let (tick, block) = native::encode_f32_ring(&plan).unwrap();
        for (mode, entry) in [("tick", &tick), ("block", &block)] {
            let path = reference.join(format!("c411-cross-fed-{first}-{second}-{mode}/native.bin"));
            assert_eq!(entry.bytes, fs::read(path).unwrap());
        }
        let compiled = ordinary_native_object(tick.bytes, &block.bytes, &descriptor).unwrap();
        let object = fs::read(&artifact.object).unwrap();
        let image = fs::read(&artifact.dll).unwrap();
        verify_native_object(&compiled, &object).unwrap();
        verify_internal_native_text(&image, &compiled.text, compiled.block_offset, compiled.query_offset).unwrap();

        if first != 1025 {
            continue;
        }
        let first_history = u32::try_from(plan.ring_head_offset(0) + 4).unwrap().to_le_bytes();
        let second_history = u32::try_from(plan.ring_head_offset(1) + 4).unwrap().to_le_bytes();
        let locate = |opcode| {
            compiled.text.windows(9).position(|bytes|
                bytes[..5] == [0xf3, 0x0f, opcode, 0x84, 0x81] && bytes[5..] == second_history).unwrap() + 5
        };
        let object_text = u32le(&object, 40) as usize;
        let offset = object_text + locate(0x10);
        let mut crossed_read = object;
        crossed_read[offset..offset + 4].copy_from_slice(&first_history);
        let error = verify_native_object(&compiled, &crossed_read).unwrap_err();
        assert!(error.contains("differs from the requested Plan encoding"));
        fs::write(dir.join("refused-crossed-history-read.obj"), crossed_read).unwrap();
        fs::write(dir.join("refused-crossed-history-read.txt"), error).unwrap();

        let pe = u32le(&image, 0x3c) as usize;
        let text_rva = u32le(&image, pe + 24 + 20);
        let offset = section_file_offset(&image, pe, text_rva) + locate(0x11);
        let mut crossed_write = image;
        crossed_write[offset..offset + 4].copy_from_slice(&first_history);
        let error = verify_internal_native_text(&crossed_write, &compiled.text, compiled.block_offset, compiled.query_offset).unwrap_err();
        assert!(error.contains("text differs from the object"));
        fs::write(dir.join("refused-crossed-history-write.dll"), crossed_write).unwrap();
        fs::write(dir.join("refused-crossed-history-write.txt"), error).unwrap();
    }
}

#[test]
fn c416_unwritten_ring_images_preserve_the_absent_write() {
    let source = include_str!("../../docs/development/C416/frozen-ring.aud");
    let program = musicalqlang::compile(source, None).unwrap();
    let mut mixed = Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap();
    assert_eq!(mixed.delays.len(), 2);
    assert!(mixed.delays.iter().all(|delay| delay.write.is_some()));
    mixed.delays[0].write = None;
    let mut frozen = mixed.clone();
    frozen.delays[1].write = None;
    let out = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    for (label, plan) in [("mixed", mixed), ("all-frozen", frozen)] {
        let artifact = build_native_ring(&plan, &out.join(label)).unwrap();
        assert_eq!(artifact.dll.file_name().unwrap(), "native-f32-ring.dll");
        let descriptor = module::descriptor(&plan).unwrap();
        let (tick, block) = native::encode_f32_ring(&plan).unwrap();
        let compiled = ordinary_native_object(tick.bytes, &block.bytes, &descriptor).unwrap();
        let object = fs::read(&artifact.object).unwrap();
        let image = fs::read(&artifact.dll).unwrap();
        verify_native_object(&compiled, &object).unwrap();
        verify_internal_native_text(&image, &compiled.text, compiled.block_offset, compiled.query_offset).unwrap();
    }
}
