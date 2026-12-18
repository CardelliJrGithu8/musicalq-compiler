//! Static admission controls for internal planar table objects.
use super::{audit_allocated_planar_table_object, audit_internal_planar_table_object, u32le};
use crate::{native, plan::{DelayPolicy, Plan}};
use std::{env, fs, path::Path};

fn lower(source: &str) -> Plan {
    let program = musicalqlang::compile(source, None).unwrap();
    Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap()
}

#[test]
fn unused_planar_table_keeps_exact_data_with_no_relocations() {
    let plan = lower(r#"
        table preserved: f32[2] = [1.0, -2.0];
        processor Passthrough {
            input i: sample;
            output a: sample;
            output b: sample;
            process { a = i; b = i; }
        }
    "#);
    let encoded = native::encode_planar_table_object(&plan).unwrap();
    let receipt = audit_internal_planar_table_object(&plan, &encoded.object).unwrap();
    assert_eq!(receipt.resources.len(), 1);
    assert_eq!(receipt.resources[0].word_count, 2);
    assert!(receipt.sites.is_empty());
    assert_eq!(encoded.stack_bytes, 40);
    assert_eq!(encoded.functions.len(), 2);
    assert_eq!(encoded.functions[1].start % 16, 0);
    let (allocated, body, _) = native::allocated_planar_table_object_parts(&plan).unwrap();
    let allocated = audit_allocated_planar_table_object(&plan, &allocated.object, &allocated, &body).unwrap();
    assert_eq!(allocated.resources, receipt.resources);
    assert!(allocated.sites.is_empty());

    let without_tables = lower(r#"
        processor Passthrough {
            input i: sample;
            output a: sample;
            output b: sample;
            process { a = i; b = i; }
        }
    "#);
    assert!(native::encode_planar_table_object(&without_tables).is_err());
    assert!(native::encode_planar_block(&plan).is_err());
    assert!(native::encode_allocated_planar_table_object(&without_tables).is_err());
}

#[test]
fn c511_allocated_planar_table_object_checks_addresses_and_frame_index() {
    let source = include_str!("../../docs/development/C511/table-ring.aud");
    let plan = lower(source);
    let (encoded, body, report) = native::allocated_planar_table_object_parts(&plan).unwrap();
    let facts = audit_allocated_planar_table_object(&plan, &encoded.object, &encoded, &body).unwrap();
    assert_eq!(encoded.stack_bytes, 56);
    assert_eq!(facts.sites.iter().map(|site| (site.entry, site.resource)).collect::<Vec<_>>(),
               [("planar", 0), ("planar", 0), ("planar", 1), ("planar", 1)]);
    assert!(report.spill_stores > 0 && report.spill_reloads > 0);
    let code = facts.text_file_offset as usize;
    let find = |bytes: &[u8]| encoded.bytes.windows(bytes.len()).position(|window| window == bytes).unwrap();
    let frame_index = code + find(&[0x45,0x31,0xc9]) + 2;
    let head = plan.ring_head_offset(0).to_le_bytes();
    let ring_base = code + find(&[0x8b,0x81,head[0],head[1],head[2],head[3]]) + 1;
    let wrap_restore = code + facts.sites[1].relocation_offset as usize - 4;
    let relocation = u32le(&encoded.object, 44).unwrap() as usize;
    let unwind = u32le(&encoded.object, 120).unwrap() as usize;
    for (offset, replacement, diagnostic) in [
        (frame_index, 0xc0, "allocated planar code/descriptor differs"),
        (ring_base, 0x82, "allocated planar code/descriptor differs"),
        (wrap_restore, encoded.object[wrap_restore] ^ 1, "instruction mismatch"),
        (relocation + 4, facts.resources[1].symbol_index as u8, "relocation site or resource"),
        (unwind + 1, 0, "unwind"),
    ] {
        let mut changed = encoded.object.clone();
        assert_ne!(changed[offset], replacement);
        changed[offset] = replacement;
        let error = audit_allocated_planar_table_object(&plan, &changed, &encoded, &body).unwrap_err();
        assert!(error.contains(diagnostic), "{offset}: {error}");
    }
    if let Some(out) = env::var_os("C511_OBJECTS") {
        let out = Path::new(&out);
        fs::create_dir(out).unwrap();
        fs::write(out.join("planar.obj"), &encoded.object).unwrap();
        fs::write(out.join("planar.s"), &encoded.assembly).unwrap();
        fs::write(out.join("planar.plan"), plan.dump()).unwrap();
        fs::write(out.join("planar.descriptor.bin"), crate::module::descriptor(&plan).unwrap()).unwrap();
        let scratch = native::encode_planar_table_object(&plan).unwrap();
        fs::write(out.join("scratch.obj"), &scratch.object).unwrap();
    }
    println!("C511 admitted four allocated table reads and refused five inconsistent objects");
}

#[test]
#[ignore = "requires the retained C498 source fixtures and a fresh static output directory"]
fn mixed_planar_table_objects_bind_frame_counter_rings_and_relocations() {
    let sources = env::var_os("C500_SOURCES").expect("C500_SOURCES");
    let output = env::var_os("C500_OUTPUT").expect("C500_OUTPUT");
    let output = Path::new(&output);
    fs::create_dir(output).unwrap();
    for (shape, frame) in [("0-2",24), ("3-2",56), ("8-8",136), ("3-2-large",56)] {
        let source = fs::read_to_string(Path::new(&sources).join(shape).join("table-ring.aud")).unwrap();
        let plan = lower(&source);
        let encoded = native::encode_planar_table_object(&plan).unwrap();
        let facts = audit_internal_planar_table_object(&plan, &encoded.object).unwrap();
        assert_eq!(encoded.stack_bytes, frame);
        assert_eq!(plan.delays.len(), 2);
        assert_eq!(facts.sites.iter().map(|site| site.resource).collect::<Vec<_>>(), [0,0,1,1]);
        let code = facts.text_file_offset as usize;
        let find = |bytes: &[u8]| encoded.bytes.windows(bytes.len()).position(|window| window == bytes).unwrap();
        let index_init = find(&[0x45,0x31,0xc9]);
        let first_head = find(&[0x8b,0x81,plan.ring_head_offset(0) as u8,
            (plan.ring_head_offset(0) >> 8) as u8, 0, 0]);
        let table_relocation = u32le(&encoded.object, 44).unwrap() as usize;
        let unwind = u32le(&encoded.object, 120).unwrap() as usize;
        for (offset, replacement, expect) in [
            (code + index_init + 2, 0xc0, "instruction mismatch"),
            (code + first_head + 1, 0x82, "instruction mismatch"),
            (table_relocation + 4, facts.resources[1].symbol_index as u8, "relocation site or resource"),
            (unwind + 1, 0, "unwind"),
        ] {
            let mut changed = encoded.object.clone();
            assert_ne!(changed[offset], replacement);
            changed[offset] = replacement;
            let error = audit_internal_planar_table_object(&plan, &changed).unwrap_err();
            assert!(error.contains(expect), "{shape} {offset}: {error}");
            println!("{shape} refused {} at object byte {offset}", error);
        }
        let directory = output.join(shape);
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join("planar.obj"), &encoded.object).unwrap();
        fs::write(directory.join("planar.s"), &encoded.assembly).unwrap();
        fs::write(directory.join("planar.plan"), plan.dump()).unwrap();
        fs::write(directory.join("table-ring.aud"), &source).unwrap();
        println!("{shape} admitted four table sites, two ring layouts and a {frame}-byte stack");
    }
}
