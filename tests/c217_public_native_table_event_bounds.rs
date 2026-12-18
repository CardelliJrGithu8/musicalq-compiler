//! Program-boundary resource construction and static linked admission.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{plan::MAX_TABLE_ELEMENTS, public, table_audit};
use musicalqlang::table_resource::sha256;
use std::{env, fs, path::PathBuf};

const SOURCE: &str = include_str!("../docs/development/C217/boundary.aud");

#[test]
fn public_native_event_table_lengths_admit_exact_linked_words() {
    let root = env::var_os("C217_CONSTRUCTION_OUT").map(PathBuf::from)
        .unwrap_or_else(|| env::temp_dir().join(format!("musicalq-public-table-boundary-{}", std::process::id())));
    assert!(root.is_absolute());
    fs::create_dir(&root).unwrap();
    let mut program = musicalqlang::compile(SOURCE, Some("NativeEventBoundary")).unwrap();
    assert_eq!(program.tables[0].elements, [0x8000_0000]);
    assert_eq!(program.tables[1].elements.len(), 3);
    // The accepted source token limit prevents a single literal of this length.
    program.tables[1].elements = (-32768..32768).map(|value| (value as f32).to_bits()).collect();
    assert_eq!(program.tables[1].elements.len(), MAX_TABLE_ELEMENTS);
    let plan = public::lower(&program).unwrap();
    assert_eq!(plan.state_initial, [i32::MAX as u32]);
    let table_layout = public::Layout::new(&program, &plan).unwrap();
    assert_eq!(table_layout.state_bytes, 24);
    for length in [0, MAX_TABLE_ELEMENTS + 1] {
        let mut invalid = program.clone();
        invalid.tables[1].elements.resize(length, 0);
        let destination = root.join(format!("refused-{length}"));
        let error = public::build_native_tables_with_events(&invalid, &destination, 3).err().unwrap();
        assert!(!destination.exists());
        assert!(error.contains("table") || error.contains("Table"), "{error}");
        fs::write(root.join(format!("refusal-{length}.txt")), &error).unwrap();
        println!("refusal-{length}: {error}");
    }

    let built = public::build_native_tables_with_events(&program, &root.join("qualified"), 3).unwrap();
    let object = fs::read(&built.object).unwrap();
    let image = fs::read(&built.dll).unwrap();
    let map = fs::read_to_string(built.dll.with_extension("map")).unwrap();
    let facts = table_audit::audit_public_event_linked(&built.plan, &built.layout, &object, &image, &map).unwrap();
    assert_eq!(facts.exports.len(), 8);
    assert!(facts.event_unwind.is_some());
    let [one, large] = facts.resources.as_slice() else { panic!("expected both resource extents"); };
    assert_eq!((one.bytes, large.bytes), (4, 262_144));
    assert_eq!(large.rva, one.rva + one.bytes);
    assert_eq!(large.file_offset, one.file_offset + one.bytes);
    assert_eq!([one.characteristics, large.characteristics], [0x4000_0040; 2]);
    assert_eq!(&image[one.file_offset as usize..][..4], &0x8000_0000u32.to_le_bytes());
    for (i, word) in image[large.file_offset as usize..][..large.bytes as usize].chunks_exact(4).enumerate() {
        assert_eq!(u32::from_le_bytes(word.try_into().unwrap()), ((i as i32 - 32768) as f32).to_bits());
    }
    assert_eq!(facts.object.sites.len(), 8);
    for row in facts.object.sites.chunks_exact(4) {
        assert_eq!(row.iter().map(|site| (site.resource, site.upper_bound)).collect::<Vec<_>>(),
            [(0, 0), (1, 65_535), (1, 65_535), (1, 65_535)]);
    }
    for site in &facts.sites {
        assert_eq!(site.target_rva, facts.resources[site.resource as usize].rva);
    }

    let mut changed = image.clone();
    let edge = facts.sites.iter().find(|site| site.entry == "aud_process_events" && site.resource == 1).unwrap();
    let pe = u32::from_le_bytes(image[0x3c..0x40].try_into().unwrap()) as usize;
    let text_offset = u32::from_le_bytes(image[pe + 264 + 20..][..4].try_into().unwrap()) as usize;
    let at = text_offset + (edge.field_rva - facts.text_rva) as usize;
    let displacement = i32::from_le_bytes(changed[at..][..4].try_into().unwrap());
    let last_cell = displacement.checked_add(262_140).unwrap();
    changed[at..at + 4].copy_from_slice(&last_cell.to_le_bytes());
    let refusal = table_audit::audit_public_event_linked(&built.plan, &built.layout, &object, &changed, &map).unwrap_err();
    assert!(refusal.contains("linked REL32 target"), "{refusal}");
    fs::write(root.join("last-cell-is-not-base.dll"), changed).unwrap();
    fs::write(root.join("last-cell-refusal.txt"), &refusal).unwrap();
    fs::write(root.join("facts.txt"), format!("{facts:#?}\n")).unwrap();
    fs::write(root.join("digest.txt"), format!("object={}\nimage={}\n", sha256(&object), sha256(&image))).unwrap();
    println!("last-cell base control: {refusal}");
}
