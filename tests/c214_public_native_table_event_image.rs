//! Read the exact C213 object and both C214 links without loading the DLL.
use musicalqcompiler::{public, table_audit};
use musicalqlang::table_resource::sha256;
use std::{env, fs, path::PathBuf};

fn word(bytes: &[u8], offset: usize) -> usize {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize
}

fn export_pointer(image: &[u8], directory: usize, rdata: usize, base: usize, name: &str) -> usize {
    let names = base + word(image, directory + 32) - rdata;
    let ordinals = base + word(image, directory + 36) - rdata;
    let addresses = base + word(image, directory + 28) - rdata;
    let index = (0..word(image, directory + 24)).find(|&index| {
        let at = base + word(image, names + 4 * index) - rdata;
        image[at..].starts_with(name.as_bytes()) && image[at + name.len()] == 0
    }).expect("event export");
    let ordinal = u16::from_le_bytes(image[ordinals + 2 * index..][..2].try_into().unwrap());
    addresses + 4 * usize::from(ordinal)
}

#[test]
#[ignore = "Requires the held C213 COFF and both bounded C214 link outputs"]
fn linked_public_event_table_binds_both_processes_and_shared_data() {
    let repo = PathBuf::from(env::var_os("C214_REPOSITORY").expect("compiler evidence root"));
    let root = repo.join("artifacts/development-C214/review-01");
    let out = root.join("image-01");
    assert!(root.is_absolute());
    fs::create_dir(&out).unwrap();
    let object = fs::read(repo.join("artifacts/development-C213/review-01/construction-01/public-native.obj")).unwrap();
    let file = fs::read(root.join("link-01/public-native.dll")).unwrap();
    let map = fs::read_to_string(root.join("link-01/public-native.map")).unwrap();
    for name in ["public-native.dll", "public-native.lib", "public-native.map"] {
        assert_eq!(fs::read(root.join("link-01").join(name)).unwrap(), fs::read(root.join("link-02").join(name)).unwrap(), "{name}");
    }
    assert_eq!(sha256(&object), "f07bd27857e1577315f4eca99dfe8fe09fe5da0310681146f379dd7cc007aab9");
    assert_eq!(sha256(&file), "6c593ccddddba628587685192d9f66c6bd5272a2eeb91b7432503f9104d9ce25");
    let program = musicalqlang::compile(include_str!("../docs/development/C209/public_tables.aud"), None).unwrap();
    let plan = public::lower(&program).unwrap();
    let layout = public::Layout::new(&program, &plan).unwrap();
    let facts = table_audit::audit_public_event_linked(&plan, &layout, &object, &file, &map).unwrap();
    let event = facts.event_unwind.as_ref().unwrap();
    assert_eq!(facts.process_range, (0x13af, 0x193f));
    assert_eq!(facts.unwind_rva, 0x3108);
    assert_eq!(event.process_range, (0x19c2, 0x2139));
    assert_eq!(event.unwind_rva, 0x3110);
    assert_eq!(facts.exports.len(), 8);
    assert_eq!(facts.sites.iter().map(|s| (s.entry, s.target_rva)).collect::<Vec<_>>(), [
        ("aud_process", 0x3000), ("aud_process", 0x300c), ("aud_process", 0x3000), ("aud_process", 0x300c),
        ("aud_process_events", 0x3000), ("aud_process_events", 0x300c), ("aud_process_events", 0x3000), ("aud_process_events", 0x300c),
    ]);
    fs::write(out.join("linked-facts.txt"), format!("{facts:#?}\n")).unwrap();

    let old = repo.join("artifacts/development-C210/review-01/link-01");
    let old_object = fs::read(repo.join("artifacts/development-C209/review-01/construction-01/public-native.obj")).unwrap();
    let old_dll = fs::read(old.join("public-native.dll")).unwrap();
    let old_map = fs::read_to_string(old.join("public-native.map")).unwrap();
    let ordinary = table_audit::audit_public_linked(&plan, &layout, &old_object, &old_dll, &old_map).unwrap();
    assert!(ordinary.event_unwind.is_none());
    assert_eq!(facts.process_range, ordinary.process_range);
    assert!(table_audit::audit_public_linked(&plan, &layout, &object, &file, &map).is_err());
    assert!(table_audit::audit_public_event_linked(&plan, &layout, &object, &old_dll, &map).is_err());

    let optional = word(&file, 0x3c) + 24;
    let sections = optional + 240;
    let text = word(&file, sections + 20);
    let rdata = word(&file, sections + 52);
    let data_file = word(&file, sections + 60);
    let pdata = word(&file, sections + 100);
    let exports = data_file + word(&file, optional + 112) - rdata;
    let redirected = export_pointer(&file, exports, rdata, data_file, "aud_process_events");
    let ref_file = text + (facts.sites[4].field_rva - facts.text_rva) as usize;
    let controls = [
        ("shift_event_table", ref_file, 4, "linked REL32 target"),
        ("change_event_body", text + facts.object.events.as_ref().unwrap().state_reload_offset as usize + 4, 8,
            "linked instruction/descriptor changed"),
        ("writeable_resources", sections + 79, 0x80, "public image section permissions"),
        ("redirect_event_export", redirected, 1, "public linked export object offset"),
        ("shorten_event_range", pdata + 16, 1, "public linked runtime function range"),
        ("wrong_event_unwind_pointer", pdata + 20, 8, "public linked runtime function range"),
        ("change_event_stack", data_file + event.unwind_rva as usize - rdata + 6, 1, "public linked unwind bytes"),
        ("omit_event_unwind_directory_row", optional + 116 + 3 * 8, 0x14, "PE public exception directory"),
    ];
    for (name, offset, mask, expected) in controls {
        let mut changed = file.clone();
        changed[offset] ^= mask;
        let refusal = table_audit::audit_public_event_linked(&plan, &layout, &object, &changed, &map).unwrap_err();
        assert!(refusal.contains(expected), "{name}: {refusal}");
        println!("{name}: {refusal}");
        fs::write(out.join(format!("{name}.dll")), changed).unwrap();
    }
    let changed = map.replace("public-native.obj", "foreign.obj");
    let refusal = table_audit::audit_public_event_linked(&plan, &layout, &object, &file, &changed).unwrap_err();
    assert!(refusal.contains("map exact object/symbol anchor"));
    println!("foreign_map: {refusal}");
    fs::write(out.join("foreign.map"), changed).unwrap();
}
