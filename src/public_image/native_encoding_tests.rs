use super::{u32le, verify_native_encoding, Image};
use crate::{artifact::Backend, native_public, public::{self, Storage}};
use std::{fs, path::{Path, PathBuf}};

const GAIN: &str = "processor Gain {
    input x: sample;
    param gain: f32 = 0.5;
    output y: sample;
    process { y = x * gain; }
}";

fn artifact_root() -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C359"))
        .join("native-linked-controls")
}

fn read_image(bytes: &[u8], events: bool) -> Image<'_> {
    if events { Image::read_events(bytes) } else { Image::read(bytes) }.unwrap()
}

fn write_u32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

#[test]
fn c451_public_legacy_float_images_admit_complete_process_text() {
    let source = include_str!("../../docs/development/C418/scalar-numeric.aud");
    let program = musicalqlang::compile(source, None).unwrap();
    let root = artifact_root().join("c451-public-float");
    let mut previous = None;
    for opt in [0, 3] {
        let output = root.join(format!("opt-{opt}"));
        let artifact = public::build_with_options(&program, Backend::Native, &output, opt, false, Storage::Legacy).unwrap();
        let encoded = native_public::encode(&artifact.plan, &artifact.layout).unwrap();
        let image = fs::read(&artifact.dll).unwrap();
        assert_eq!(fs::read(&artifact.object).unwrap(), encoded.object);
        assert_eq!(crate::module::identity_version(&artifact.plan), 9);
        assert_eq!(encoded.functions.len(), 6);
        assert_eq!(verify_native_encoding(&image, &encoded, false).unwrap(), artifact.layout.frame_bytes);
        let parsed = Image::read(&image).unwrap();
        assert_eq!(parsed.exports().len(), 6);
        let process = encoded.functions.iter().find(|function| function.name == "aud_process").unwrap();
        let process_code = &encoded.bytes[process.start as usize..process.end as usize];
        for opcode in [
            [0xf3, 0x0f, 0x51, 0xc0].as_slice(),
            &[0x25, 0xff, 0xff, 0xff, 0x7f],
            &[0xf3, 0x0f, 0x5d, 0xc1],
            &[0xf3, 0x0f, 0x5f, 0xc1],
            &[0xf3, 0x0f, 0x2c, 0xc0],
        ] {
            assert_eq!(process_code.windows(opcode.len()).filter(|code| *code == opcode).count(), 1);
        }
        let conversion = process_code.windows(4).position(|code| code == [0xf3, 0x0f, 0x2c, 0xc0]).unwrap();
        let offset = parsed.sections()[0].raw + process.start as usize + conversion + 2;
        let mut mutant = image.clone();
        mutant[offset] = 0x2d;
        let error = verify_native_encoding(&mutant, &encoded, false).unwrap_err();
        fs::write(output.join("refused-rounded.dll"), mutant).unwrap();
        fs::write(output.join("refused-rounded.txt"), &error).unwrap();
        assert!(error.contains("linked text differs from the requested encoding"));
        if let Some(original) = &previous {
            assert_eq!(&image, original);
        }
        previous = Some(image);
    }
}

#[test]
fn c454_public_legacy_integer_images_admit_full_context_restores() {
    let source = include_str!("../../docs/development/C422/scalar-integer.aud");
    let program = musicalqlang::compile(source, None).unwrap();
    let root = artifact_root().join("c454-public-integer");
    let mut previous = None;
    for opt in [0, 3] {
        let output = root.join(format!("opt-{opt}"));
        let artifact = public::build_with_options(&program, Backend::Native, &output, opt, false, Storage::Legacy).unwrap();
        let encoded = native_public::encode(&artifact.plan, &artifact.layout).unwrap();
        let image = fs::read(&artifact.dll).unwrap();
        assert_eq!(fs::read(&artifact.object).unwrap(), encoded.object);
        assert_eq!(artifact.plan.state_types, [crate::plan::ScalarType::I32; 10]);
        assert_eq!(verify_native_encoding(&image, &encoded, false).unwrap(), artifact.layout.frame_bytes);
        let parsed = Image::read(&image).unwrap();
        assert_eq!(parsed.exports().len(), 6);
        let process = encoded.functions.iter().find(|function| function.name == "aud_process").unwrap();
        let process_code = &encoded.bytes[process.start as usize..process.end as usize];
        let restores: Vec<_> = process_code.windows(3).enumerate()
            .filter_map(|(offset, code)| (code == [0x4c, 0x89, 0xc1]).then_some(offset)).collect();
        assert_eq!(restores.len(), 3);
        let shift = |offset: usize| &process_code[offset - 2..offset];
        for code in [[0xd3, 0xe0], [0xd3, 0xf8], [0xd3, 0xe8]] {
            assert_eq!(restores.iter().filter(|offset| shift(**offset) == code).count(), 1);
        }
        assert_public_state_writeback(&artifact.plan, process_code);
        let offset = parsed.sections()[0].raw + process.start as usize + restores[0];
        let mut mutant = image.clone();
        mutant[offset] = 0x44;
        let error = verify_native_encoding(&mutant, &encoded, false).unwrap_err();
        fs::write(output.join("refused-context-width.dll"), mutant).unwrap();
        fs::write(output.join("refused-context-width.txt"), &error).unwrap();
        assert!(error.contains("linked text differs from the requested encoding"));
        if let Some(original) = &previous { assert_eq!(&image, original); }
        previous = Some(image);
    }
}

fn assert_public_state_writeback(plan: &crate::plan::Plan, process: &[u8]) {
    let mut epilog = vec![0x0f, 0xae, 0x91];
    epilog.extend_from_slice(&plan.saved_mode_offset().to_le_bytes());
    epilog.extend_from_slice(&[0x4c, 0x8b, 0x84, 0x24, 0, 0, 0, 0]);
    for slot in 0..plan.state_initial.len() as u32 {
        epilog.extend_from_slice(&[0x8b, 0x81]);
        epilog.extend_from_slice(&(slot * 4).to_le_bytes());
        epilog.extend_from_slice(&[0x41, 0x89, 0x80]);
        epilog.extend_from_slice(&(16 + slot * 4).to_le_bytes());
    }
    assert_eq!(process.windows(epilog.len()).filter(|code| *code == epilog).count(), 1);
}

#[test]
fn c455_isolated_integer_r8_writers_reload_public_state() {
    for expression in ["abs(to_i32(x))", "min(to_i32(x), 2)", "max(to_i32(x), 2)",
        "to_i32(x) << 5", "to_i32(x) >> 5", "to_i32(x) >>> 5"]
    {
        let source = format!("processor P {{ input x: sample; state n: i32 = 0; output y: sample;
            process {{ n <- {expression}; y = to_f32(n); }} }}");
        let program = musicalqlang::compile(&source, None).unwrap();
        let plan = crate::plan::Plan::lower(&program).unwrap();
        let layout = public::Layout::new(&program, &plan).unwrap();
        let encoded = native_public::encode(&plan, &layout).unwrap();
        let process = encoded.functions.iter().find(|function| function.name == "aud_process").unwrap();
        assert_public_state_writeback(&plan, &encoded.bytes[process.start as usize..process.end as usize]);
    }
}

#[test]
fn c458_public_legacy_numeric_events_bind_both_processing_entries() {
    for (label, source, integer) in [
        ("float", include_str!("../../docs/development/C418/scalar-numeric.aud"), false),
        ("integer", include_str!("../../docs/development/C422/scalar-integer.aud"), true),
    ] {
        let program = musicalqlang::compile(source, None).unwrap();
        let output = artifact_root().join("c458-legacy-numeric-events").join(label);
        let artifact = public::build_with_options(&program, Backend::Native, &output, 3, true, Storage::Legacy).unwrap();
        let (plan, layout) = (&artifact.plan, &artifact.layout);
        let encoded = native_public::encode_with_events(plan, layout).unwrap();
        let ordinary = native_public::encode(plan, layout).unwrap();
        assert!(encoded.bytes.starts_with(&ordinary.bytes));
        let image = fs::read(&artifact.dll).unwrap();
        assert_eq!(fs::read(&artifact.object).unwrap(), encoded.object);
        assert_eq!(verify_native_encoding(&image, &encoded, true).unwrap(), layout.frame_bytes + 32);
        let parsed = Image::read_events(&image).unwrap();
        assert_eq!(parsed.exports().len(), 8);
        let mut changed_offset = None;
        for name in ["aud_process", "aud_process_events"] {
            let function = encoded.functions.iter().find(|function| function.name == name).unwrap();
            let process = &encoded.bytes[function.start as usize..function.end as usize];
            let offset = if integer {
                assert_public_state_writeback(plan, process);
                let reload = process.windows(8).rposition(|code| code == [0x4c, 0x8b, 0x84, 0x24, 0, 0, 0, 0]).unwrap();
                reload + 4
            } else {
                let sqrt = process.windows(4).position(|code| code == [0xf3, 0x0f, 0x51, 0xc0]).unwrap();
                sqrt + 2
            };
            if name == "aud_process_events" {
                changed_offset = Some(parsed.sections()[0].raw + function.start as usize + offset);
            }
        }
        let mut changed = image;
        changed[changed_offset.unwrap()] = if integer { 8 } else { 0x52 };
        let error = verify_native_encoding(&changed, &encoded, true).unwrap_err();
        fs::write(output.join("refused-event-body.dll"), changed).unwrap();
        fs::write(output.join("refused-event-body.txt"), &error).unwrap();
        assert!(error.contains("linked text differs from the requested encoding"));
    }
}

#[test]
fn c462_public_mono_numeric_tables_bind_both_process_entries() {
    use crate::table_audit;

    let base = artifact_root().join("c462-public-mono-numeric-tables");
    for (label, source) in [
        ("float", include_str!("../../docs/development/C430/numeric-tables.aud")),
        ("integer", include_str!("../../docs/development/C443/integer-tables.aud")),
        ("prior", include_str!("../../docs/development/C209/public_tables.aud")),
    ] {
        let program = musicalqlang::compile(source, None).unwrap();
        let ordinary = public::build_native_tables(&program, &base.join(label).join("ordinary"), 3).unwrap();
        let output = base.join(label).join("events");
        let events = public::build_native_tables_with_events(&program, &output, 3).unwrap();
        let plan = &events.plan;
        let layout = &events.layout;
        let (ordinary_object, event_object) = (fs::read(&ordinary.object).unwrap(), fs::read(&events.object).unwrap());
        let ordinary_facts = table_audit::audit_public_object(plan, layout, &ordinary_object).unwrap();
        let event_facts = table_audit::audit_public_event_object(plan, layout, &event_object).unwrap();
        assert_eq!(ordinary_facts.resources.len(), event_facts.resources.len());
        for (plain, event) in ordinary_facts.resources.iter().zip(&event_facts.resources) {
            assert_eq!((plain.id, plain.word_count, plain.section_offset), (event.id, event.word_count, event.section_offset));
            assert_eq!(plain.symbol_index + 6, event.symbol_index);
        }
        assert_eq!(ordinary_facts.sites, event_facts.sites[..ordinary_facts.sites.len()]);
        assert_eq!(event_facts.sites.len(), 2 * ordinary_facts.sites.len());
        let plain_start = ordinary_facts.text_file_offset as usize;
        let event_start = event_facts.text_file_offset as usize;
        let plain_size = ordinary_facts.text_size as usize;
        assert_eq!(ordinary_object[plain_start..plain_start + plain_size], event_object[event_start..event_start + plain_size]);
        let image = fs::read(&events.dll).unwrap();
        let map = fs::read_to_string(events.dll.with_extension("map")).unwrap();
        let linked = table_audit::audit_public_event_linked(plan, layout, &event_object, &image, &map).unwrap();
        let plain = table_audit::audit_public_linked(plan, layout, &ordinary_object, &fs::read(&ordinary.dll).unwrap(),
            &fs::read_to_string(ordinary.dll.with_extension("map")).unwrap()).unwrap();
        assert_eq!((plain.exports.len(), linked.exports.len()), (6, 8));
        assert_eq!(plain.process_range, linked.process_range);
        assert!(linked.event_unwind.is_some());
        if label == "prior" { continue; }
        assert_eq!(linked.sites.len(), 8);
        let event = event_facts.events.unwrap();
        let sqrt = [0xf3, 0x0f, 0x51, 0xc0];
        let body_first = event_start + event.body_start as usize;
        let body_last = event_start + event.body_end as usize;
        let sqrt_offset = event_object[body_first..body_last].windows(sqrt.len()).position(|code| code == sqrt).unwrap();
        let code_offset = event.body_start as usize + sqrt_offset + 2;
        let mut changed = event_object.clone();
        changed[event_start + code_offset] = 0x52;
        assert!(table_audit::audit_public_event_object(plan, layout, &changed).is_err());
        fs::write(output.join("refused-sqrt.obj"), changed).unwrap();

        let pe = u32le(&image, 0x3c).unwrap() as usize;
        let first_section = pe + 24 + u16::from_le_bytes(image[pe + 20..pe + 22].try_into().unwrap()) as usize;
        assert_eq!(&image[first_section..first_section + 8], b".text\0\0\0");
        let text = u32le(&image, first_section + 20).unwrap() as usize;
        let first_event = linked.sites.iter().find(|site| site.entry == "aud_process_events").unwrap();
        let relocation = (first_event.field_rva - linked.text_rva) as usize;
        for (name, offset, xor, message) in [
            ("refused-sqrt", code_offset, 0x03, "linked instruction/descriptor changed"),
            ("refused-table", relocation, 0x04, "linked REL32 target"),
            ("refused-state-reload", event.state_reload_offset as usize + 4, 0x08, "linked instruction/descriptor changed"),
        ] {
            let mut changed = image.clone();
            changed[text + offset] ^= xor;
            let error = table_audit::audit_public_event_linked(plan, layout, &event_object, &changed, &map).unwrap_err();
            assert!(error.contains(message), "{name}: {error}");
            fs::write(output.join(format!("{name}.dll")), changed).unwrap();
        }
        fs::write(output.join("c462-facts.txt"), format!("{linked:#?}\n")).unwrap();
    }
}

#[test]
fn c359_plain_native_linked_export_and_unwind_changes_refuse() {
    let program = musicalqlang::compile(GAIN, None).unwrap();
    for (name, storage, opt, events) in [
        ("legacy-ordinary", Storage::Legacy, 0, false),
        ("legacy-events", Storage::Legacy, 0, true),
        ("compact-ordinary", Storage::Compact, 3, false),
        ("compact-events", Storage::Compact, 3, true),
    ] {
        let output = artifact_root().join(name);
        let build = public::build_with_options(&program, Backend::Native, &output, opt, events, storage).unwrap();
        let encoded = if events { native_public::encode_with_events(&build.plan, &build.layout) }
            else { native_public::encode(&build.plan, &build.layout) }.unwrap();
        assert_eq!(fs::read(&build.object).unwrap(), encoded.object);
        let original = fs::read(&build.dll).unwrap();
        let image = read_image(&original, events);
        assert_eq!(verify_native_encoding(&original, &encoded, events).unwrap(), image.maximum_stack);
        let text = &image.sections()[0];
        let code = text.raw..text.raw + text.virtual_size;

        let export = image.header().directories[0].0 as usize;
        let eat_rva = u32le(image.bytes_at(export, 40, false).unwrap(), 28).unwrap() as usize;
        let (left, right) = ("aud_query", "aud_release");
        let table_slot = |name| {
            let entry = image.exports().iter().find(|entry| entry.name == name).unwrap();
            (image.locate(eat_rva + entry.ordinal_index * 4, 4, false).unwrap().1, entry.rva as u32)
        };
        let (left_at, left_rva) = table_slot(left);
        let (right_at, right_rva) = table_slot(right);
        let mut crossed_exports = original.clone();
        write_u32(&mut crossed_exports, left_at, right_rva);
        write_u32(&mut crossed_exports, right_at, left_rva);

        let (runtime_rva, runtime_size) = image.header().directories[3];
        let row_rva = (runtime_rva + runtime_size - 12) as usize;
        let row = image.locate(row_rva, 12, false).unwrap().1;
        let end = u32le(&original, row + 4).unwrap();
        let mut changed_extent = original.clone();
        write_u32(&mut changed_extent, row + 4, end - 1);

        let unwind_rva = u32le(&original, row + 8).unwrap() as usize;
        let unwind = image.locate(unwind_rva, 8, false).unwrap().1;
        let mut changed_unwind = original.clone();
        match original[unwind + 5] & 0x0f {
            1 => {
                let units = u16::from_le_bytes(original[unwind + 6..unwind + 8].try_into().unwrap());
                changed_unwind[unwind + 6..unwind + 8].copy_from_slice(&(units + 2).to_le_bytes());
            }
            2 => changed_unwind[unwind + 5] ^= 0x10,
            other => panic!("unexpected native frame allocation {other}"),
        }
        for (label, bytes, expected) in [
            ("crossed-exports", crossed_exports, "Native export does not target the encoded function start"),
            ("changed-range", changed_extent, "Native unwind differs from the requested encoding"),
            ("changed-unwind", changed_unwind, "Native unwind differs from the requested encoding"),
        ] {
            fs::write(output.join(format!("{label}.dll")), &bytes).unwrap();
            assert_eq!(bytes[code.clone()], original[code.clone()], "{name} {label}");
            read_image(&bytes, events);
            assert_eq!(verify_native_encoding(&bytes, &encoded, events).unwrap_err(),
                       format!("public image rejected: {expected}"), "{name} {label}");
        }
    }
}
