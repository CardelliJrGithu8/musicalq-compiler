//! Offline image review of the exact output from the admitted C209 object.
use musicalqcompiler::{public, table_audit};
use std::{env, fs, path::PathBuf};

fn word(bytes: &[u8], offset: usize) -> usize {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize
}

#[test]
#[ignore = "Requires the reviewed C210 link inputs and an exclusive evidence directory"]
fn public_table_image_joins_code_resources_and_unwind() {
    let root = PathBuf::from(env::var_os("C210_IMAGE_ROOT").expect("link outputs"));
    let object = PathBuf::from(env::var_os("C210_OBJECT").expect("admitted object"));
    let out = PathBuf::from(env::var_os("C210_IMAGE_REPORT").expect("exclusive results directory"));
    assert!(root.is_absolute() && object.is_absolute() && out.is_absolute());
    fs::create_dir(&out).unwrap();
    let original = fs::read(object).unwrap();
    let file = fs::read(root.join("public-native.dll")).unwrap();
    let map = fs::read_to_string(root.join("public-native.map")).unwrap();
    let program = musicalqlang::compile(include_str!("../docs/development/C209/public_tables.aud"), None).unwrap();
    let plan = public::lower(&program).unwrap();
    let layout = public::Layout::new(&program, &plan).unwrap();
    let facts = table_audit::audit_public_linked(&plan, &layout, &original, &file, &map).unwrap();
    assert_eq!(facts.process_range, (0x13af, 0x193f));
    assert_eq!(facts.unwind_rva, 0x20d0);
    assert_eq!(facts.resources.iter().map(|r| (r.rva, r.bytes)).collect::<Vec<_>>(), [(0x2000, 12), (0x200c, 8)]);
    assert_eq!(facts.sites.iter().map(|s| s.target_rva).collect::<Vec<_>>(), [0x2000, 0x200c, 0x2000, 0x200c]);
    fs::write(out.join("linked-facts.txt"), format!("{facts:#?}\n")).unwrap();

    // Derive mutation locations independently from PE fields.
    let optional = word(&file, 0x3c) + 24;
    let sections = optional + 240;
    let rdata = sections + 40;
    let pdata = sections + 80;
    let text_file = word(&file, sections + 20);
    let data_file = word(&file, rdata + 20);
    let pdata_file = word(&file, pdata + 20);
    let data_rva = word(&file, rdata + 12);
    let export_directory = data_file + word(&file, optional + 112) - data_rva;
    let address_table = data_file + word(&file, export_directory + 28) - data_rva;
    let controls = [
        ("shift_table_target", text_file + (facts.sites[0].field_rva - facts.text_rva) as usize, 4,
            "linked REL32 target"),
        ("changed_audio_code", text_file + facts.object.state_reload_offset as usize + 4, 8,
            "linked instruction/descriptor changed"),
        ("writeable_table_page", rdata + 39, 0x80, "public image section permissions"),
        ("changed_table_zero", data_file + 3, 0x80, "linked resource raw words"),
        ("redirected_export", address_table, 1, "public linked export object offset"),
        ("shortened_unwind_range", pdata_file + 4, 1, "public linked runtime function range"),
        ("changed_unwind_allocation", data_file + facts.unwind_rva as usize - data_rva + 6, 1,
            "public linked unwind bytes"),
        ("added_loader_directory", optional + 112 + 9 * 8, 1, "PE unexpected loader/runtime directory"),
    ];
    for (name, offset, mask, expected) in controls {
        let mut changed = file.clone();
        changed[offset] ^= mask;
        let refusal = table_audit::audit_public_linked(&plan, &layout, &original, &changed, &map).unwrap_err();
        assert!(refusal.contains(expected), "{name}: {refusal}");
        println!("{name}: {refusal}");
        fs::write(out.join(format!("{name}.dll")), changed).unwrap();
    }
    let alien_map = map.replace("public-native.obj", "foreign.obj");
    let refusal = table_audit::audit_public_linked(&plan, &layout, &original, &file, &alien_map).unwrap_err();
    assert!(refusal.contains("map exact object/symbol anchor"), "{refusal}");
    println!("foreign_object_map: {refusal}");
    fs::write(out.join("foreign_object.map"), alien_map).unwrap();
}
