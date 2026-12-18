//! Machine-code construction and negative controls for the eight-entry table object.
use musicalqcompiler::{native_public, public, table_audit};
use musicalqlang::table_resource::sha256;
use std::{fs, path::PathBuf};

fn word(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

fn at(bytes: &[u8], pattern: &[u8]) -> usize {
    let mut matches = bytes.windows(pattern.len()).enumerate().filter(|(_, bytes)| *bytes == pattern);
    let offset = matches.next().expect("missing audited pattern").0;
    assert!(matches.next().is_none(), "ambiguous audited pattern");
    offset
}

#[test]
fn public_table_event_object_reuses_the_ordinary_code_and_resources() {
    let program = musicalqlang::compile(include_str!("../docs/development/C209/public_tables.aud"), None).unwrap();
    let plan = public::lower(&program).unwrap();
    let layout = public::Layout::new(&program, &plan).unwrap();
    let ordinary = native_public::encode_tables(&plan, &layout).unwrap();
    assert_eq!(sha256(&ordinary.object), "f5a82d503112a4e71e8e9f4ef701f76340fad84fce42b5f68bae7d624bc83c00");
    let encoding = native_public::encode_tables_with_events(&plan, &layout).unwrap();
    let facts = table_audit::audit_public_event_object(&plan, &layout, &encoding.object).unwrap();
    let event = facts.events.as_ref().unwrap();
    assert_eq!(encoding.functions.iter().map(|function| function.name).collect::<Vec<_>>(), public::EVENT_EXPORTS);
    assert_eq!(event.query_offset as usize, ordinary.bytes.len());
    assert_eq!(encoding.bytes[..ordinary.bytes.len()], ordinary.bytes);
    assert_eq!(event.process_offset, encoding.functions[7].start);
    assert_eq!(encoding.functions[7].stack_bytes, layout.frame_bytes + 32);
    assert_eq!(facts.resources.iter().map(|r| (r.section_offset, r.word_count)).collect::<Vec<_>>(), [(0, 3), (12, 2)]);
    assert_eq!(facts.sites.iter().map(|s| (s.entry, s.resource)).collect::<Vec<_>>(), [
        ("aud_process", 0), ("aud_process", 1), ("aud_process", 0), ("aud_process", 1),
        ("aud_process_events", 0), ("aud_process_events", 1), ("aud_process_events", 0), ("aud_process_events", 1),
    ]);
    assert!(table_audit::audit_public_object(&plan, &layout, &encoding.object).is_err());
    assert!(table_audit::audit_public_event_object(&plan, &layout, &ordinary.object).is_err());
    assert!(native_public::encode_with_events(&plan, &layout).is_err());

    let text = facts.text_file_offset as usize;
    let code = &encoding.bytes[event.process_offset as usize..event.body_start as usize];
    let event_prefix = text + event.process_offset as usize;
    let validate = event_prefix + at(code, &[0x49, 0x83, 0xc2, 12, 0x41, 0xff, 0xcb, 0x0f, 0x85]) + 9;
    let apply = event_prefix + at(code, &[0x44, 0x89, 0x90, 0, 0, 0, 0]);
    let gain_index = event_prefix + at(code, &[0x41, 0x8b, 0x81, 4, 0, 0, 0, 0x83, 0xf8, 1]) + 9;
    let repeat = text + event.body_end as usize + at(&encoding.bytes[event.body_end as usize..],
        &[0x3b, 0x84, 0x24, 24, 0, 0, 0, 0x0f, 0x82]) + 9;
    let relocs = word(&encoding.object, 44);
    let unwind_relocs = word(&encoding.object, 84);
    let unwind = word(&encoding.object, 120);
    let controls = [
        ("validation_loop_branch", validate, 1, "public event branch target"),
        ("event_gain_destination", apply + 3, 4, "instruction mismatch"),
        ("event_gain_index_bound", gain_index, 2, "instruction mismatch"),
        ("event_loop_branch", repeat, 1, "public event branch target"),
        ("event_state_reload", text + event.state_reload_offset as usize + 4, 8, "public table state pointer reload"),
        ("event_table_symbol", relocs + 4 * 10 + 4, 1, "public table relocation site or resource"),
        ("event_unwind_symbol", unwind_relocs + 5 * 10 + 4, 1, "public process unwind relocation"),
        ("event_frame_unwind", unwind + 14, 1, "public table large unwind"),
    ];

    let out = std::env::var_os("C213_CONSTRUCTION_OUT").map(PathBuf::from);
    if let Some(out) = &out {
        assert!(out.is_absolute());
        fs::create_dir(out).unwrap();
        fs::write(out.join("public-native.obj"), &encoding.object).unwrap();
        fs::write(out.join("public-native.s"), &encoding.assembly).unwrap();
        fs::write(out.join("public-native-text.bin"), &encoding.bytes).unwrap();
        fs::write(out.join("facts.txt"), format!("{facts:#?}\n")).unwrap();
    }
    for (name, offset, xor, expected) in controls {
        let mut altered = encoding.object.clone();
        altered[offset] ^= xor;
        let error = table_audit::audit_public_event_object(&plan, &layout, &altered).unwrap_err();
        assert!(error.contains(expected), "{name}: {error}");
        println!("{name}: {error}");
        if let Some(out) = &out { fs::write(out.join(format!("{name}.obj")), altered).unwrap(); }
    }
}

#[test]
fn public_table_event_object_accepts_an_inputless_unused_resource() {
    let source = "table unused: f32[1] = [-0.0]; processor Unused { output y: sample; process { y = 0.25; } }";
    let program = musicalqlang::compile(source, None).unwrap();
    let plan = public::lower(&program).unwrap();
    let layout = public::Layout::new(&program, &plan).unwrap();
    let encoding = native_public::encode_tables_with_events(&plan, &layout).unwrap();
    let facts = table_audit::audit_public_event_object(&plan, &layout, &encoding.object).unwrap();
    assert!(facts.sites.is_empty() && facts.events.is_some());
    assert_eq!(&encoding.object[facts.rdata_file_offset as usize..][..4], &0x8000_0000u32.to_le_bytes());
    assert!(encoding.functions[5].stack_bytes < 128);
}
