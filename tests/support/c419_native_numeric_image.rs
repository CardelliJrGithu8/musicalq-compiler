use super::{build, readmit_native_numeric, Backend};
use crate::plan::Plan;
use std::{fs, path::{Path, PathBuf}};

fn u32le(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset+4].try_into().unwrap())
}

#[test]
fn c419_numeric_images_match_exact_scalar_entries_and_refuse_changed_code() {
    let program = musicalqlang::compile(include_str!("../../docs/development/C418/scalar-numeric.aud"), None).unwrap();
    let plan = Plan::lower(&program).unwrap();
    let root = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let references = Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C418/review-01/build-01-data");
    let mut entries = Vec::new();
    for method in ["tick", "block"] {
        entries.extend(fs::read(references.join(format!("c418-scalar-numeric-{method}/native.bin"))).unwrap());
    }
    for opt in [0, 3] {
        let directory = root.join(format!("numeric-{opt}"));
        let artifact = build(&plan, Backend::Native, &directory, opt).unwrap();
        let object = fs::read(&artifact.object).unwrap();
        let image = fs::read(&artifact.dll).unwrap();
        let metadata = fs::read(artifact.dll.with_extension("metadata.json")).unwrap();
        let text = fs::read(artifact.dll.with_extension("bin")).unwrap();
        assert!(text.starts_with(&entries));
        readmit_native_numeric(&plan, opt, &object, &image, &metadata).unwrap();

        let min = text.windows(4).position(|bytes| bytes == [0xf3, 0x0f, 0x5d, 0xc1]).unwrap();
        let mut swapped = object.clone();
        let raw_object = u32le(&object, 40) as usize;
        swapped[raw_object+min+3] = 0xc8;
        let error = readmit_native_numeric(&plan, opt, &swapped, &image, &metadata).unwrap_err();
        assert!(error.contains("object differs from the requested Plan encoding"));
        fs::write(directory.join("refused-swapped-min.obj"), swapped).unwrap();
        fs::write(directory.join("refused-swapped-min.txt"), error).unwrap();

        let truncation = text.windows(4).position(|bytes| bytes == [0xf3, 0x0f, 0x2c, 0xc0]).unwrap();
        let pe = u32le(&image, 0x3c) as usize;
        let optional_size = u16::from_le_bytes(image[pe+20..pe+22].try_into().unwrap()) as usize;
        let first_section = pe + 24 + optional_size;
        assert_eq!(&image[first_section..first_section+8], b".text\0\0\0");
        let raw_image = u32le(&image, first_section+20) as usize;
        let mut rounded = image.clone();
        rounded[raw_image+truncation+2] = 0x2d;
        let error = readmit_native_numeric(&plan, opt, &object, &rounded, &metadata).unwrap_err();
        assert!(error.contains("text differs from the object"));
        fs::write(directory.join("refused-rounded-conversion.dll"), rounded).unwrap();
        fs::write(directory.join("refused-rounded-conversion.txt"), error).unwrap();
    }
}

#[test]
fn c423_integer_images_refuse_changed_counts_and_context_restoration() {
    use crate::plan::{Instruction, UnaryOp};

    let source = include_str!("../../docs/development/C422/scalar-integer.aud");
    let program = musicalqlang::compile(source, None).unwrap();
    let plan = Plan::lower(&program).unwrap();
    let root = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").unwrap());
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C422/review-01/build-01-data");
    let mut entries = Vec::new();
    for method in ["tick", "block"] {
        entries.extend(fs::read(reference.join(format!("c422-scalar-integer-{method}/native.bin"))).unwrap());
    }
    let scratch = |input| {
        let value = plan.values.iter().position(|value|
            matches!(value.instruction, Instruction::Unary(UnaryOp::ToI32, operand) if operand == input)).unwrap();
        plan.scratch_offset(value).to_le_bytes()
    };
    let left = scratch(0);
    let right = scratch(1);
    for opt in [0, 3] {
        let directory = root.join(format!("integer-{opt}"));
        let built = build(&plan, Backend::Native, &directory, opt).unwrap();
        let object = fs::read(&built.object).unwrap();
        let image = fs::read(&built.dll).unwrap();
        let metadata = fs::read(built.dll.with_extension("metadata.json")).unwrap();
        let text = fs::read(built.dll.with_extension("bin")).unwrap();
        assert!(text.starts_with(&entries));
        readmit_native_numeric(&plan, opt, &object, &image, &metadata).unwrap();

        let count = text.windows(7).position(|bytes|
            bytes[..3] == [0x41, 0x8b, 0x88] && bytes[3..] == right).unwrap() + 3;
        let at = u32le(&object, 40) as usize + count;
        let mut crossed = object.clone();
        crossed[at..at+4].copy_from_slice(&left);
        let error = readmit_native_numeric(&plan, opt, &crossed, &image, &metadata).unwrap_err();
        assert!(error.contains("object differs from the requested Plan encoding"));
        fs::write(directory.join("refused-wrong-shift-count.obj"), crossed).unwrap();
        fs::write(directory.join("refused-wrong-shift-count.txt"), error).unwrap();

        let restore = text.windows(3).position(|bytes| bytes == [0x4c, 0x89, 0xc1]).unwrap();
        let pe = u32le(&image, 0x3c) as usize;
        let optional = u16::from_le_bytes(image[pe+20..pe+22].try_into().unwrap()) as usize;
        let section = pe + 24 + optional;
        assert_eq!(&image[section..section+8], b".text\0\0\0");
        let text_offset = u32le(&image, section+20) as usize;
        let mut narrow = image.clone();
        narrow[text_offset+restore] = 0x44;
        let error = readmit_native_numeric(&plan, opt, &object, &narrow, &metadata).unwrap_err();
        assert!(error.contains("text differs from the object"));
        fs::write(directory.join("refused-narrow-context.dll"), narrow).unwrap();
        fs::write(directory.join("refused-narrow-context.txt"), error).unwrap();
    }
}
