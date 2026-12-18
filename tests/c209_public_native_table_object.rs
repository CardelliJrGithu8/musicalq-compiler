//! Construction and offline controls. No generated code is linked or called.
use musicalqcompiler::{native_public, plan::Instruction, public, table_audit};
use std::{fs, path::PathBuf};

#[test]
fn public_table_object_binds_resources_and_state_publication() {
    let program = musicalqlang::compile(include_str!("../docs/development/C209/public_tables.aud"), None)
        .expect("public table fixture");
    let plan = public::lower(&program).unwrap();
    let layout = public::Layout::new(&program, &plan).unwrap();
    assert_eq!(layout.parameter_offset, 20);
    assert_eq!(layout.state_bytes, 24);
    let encoded = native_public::encode_tables(&plan, &layout).unwrap();
    let facts = table_audit::audit_public_object(&plan, &layout, &encoded.object).unwrap();
    assert_eq!(encoded.functions.iter().map(|entry| entry.name).collect::<Vec<_>>(), public::EXPORTS);
    assert_eq!(encoded.functions[5].start, facts.process_offset);
    assert_eq!(facts.sites.iter().map(|site| site.resource).collect::<Vec<_>>(), [0, 1, 0, 1]);
    assert_eq!(facts.resources.iter().map(|row| (row.word_count, row.section_offset))
        .collect::<Vec<_>>(), [(3, 0), (2, 12)]);
    let rdata = facts.rdata_file_offset as usize;
    let words: Vec<_> = encoded.object[rdata..rdata + 20].chunks_exact(4)
        .map(|raw| u32::from_le_bytes(raw.try_into().unwrap())).collect();
    assert_eq!(words, [0x8000_0000, 0x3f00_0000, 0xc000_0000, 0x3e80_0000, 0x3f80_0000]);
    assert!(facts.process_offset < facts.body_start && facts.body_start < facts.body_end
        && facts.body_end < facts.state_reload_offset);
    let reload = (facts.text_file_offset + facts.state_reload_offset) as usize;
    assert_eq!(&encoded.object[reload..reload + 8], [0x4c, 0x8b, 0x84, 0x24, 0, 0, 0, 0]);

    assert!(native_public::encode(&plan, &layout).is_err());
    assert!(native_public::encode_with_events(&plan, &layout).is_err());
    let ssa = public::Layout::new_ssa(&program, &plan).unwrap();
    assert!(native_public::encode_tables(&plan, &ssa).is_err());
    let mut plain = plan.clone();
    plain.tables.clear();
    for value in &mut plain.values {
        if matches!(value.instruction, Instruction::TableRead { .. } | Instruction::TableReadWrap { .. }
            | Instruction::TableLerpWrap { .. } | Instruction::TableCycle { .. })
        {
            value.instruction = Instruction::Constant(0);
        }
    }
    let old = native_public::encode(&plain, &layout).unwrap();
    let process = facts.process_offset as usize;
    assert_eq!(old.functions[5].start as usize, process);
    assert_eq!(old.bytes[..process], encoded.bytes[..process]);
    assert!(native_public::encode_tables(&plain, &layout).is_err());

    let first_reloc = u32::from_le_bytes(encoded.object[44..48].try_into().unwrap()) as usize;
    let unwind_reloc = u32::from_le_bytes(encoded.object[84..88].try_into().unwrap()) as usize;
    let controls = [
        ("wrong_state_base", reload + 4, 8, "public table state pointer reload"),
        ("wrong_table_binding", first_reloc + 4, 1, "public table relocation site or resource"),
        ("changed_signed_zero", rdata + 3, 0x80, "public resource word mismatch"),
        ("writeable_resource", 179, 0x80, "public table section identity and permissions"),
        ("wrong_unwind_target", unwind_reloc + 4, 1, "public process unwind relocation"),
    ];
    let out = std::env::var_os("C209_CONSTRUCTION_OUT").map(PathBuf::from);
    if let Some(out) = &out {
        assert!(out.is_absolute());
        fs::create_dir(out).unwrap();
        fs::write(out.join("public-native.obj"), &encoded.object).unwrap();
        fs::write(out.join("public-native.s"), encoded.assembly).unwrap();
        fs::write(out.join("public-native-text.bin"), encoded.bytes).unwrap();
        fs::write(out.join("facts.txt"), format!("{facts:#?}\n")).unwrap();
    }
    for (name, offset, xor, expected) in controls {
        let mut altered = encoded.object.clone();
        altered[offset] ^= xor;
        let refusal = table_audit::audit_public_object(&plan, &layout, &altered).unwrap_err();
        assert!(refusal.contains(expected), "{name}: {refusal}");
        println!("{name}: {refusal}");
        if let Some(out) = &out {
            fs::write(out.join(format!("{name}.obj")), altered).unwrap();
        }
    }
}
