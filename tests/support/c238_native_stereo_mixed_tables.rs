//! Bind the mixed-read stereo objects to both linked process families.
use super::{audit_prepared_stereo_event_linked, audit_prepared_stereo_linked, stereo_event_image::link_twice,
    u32le, Pe, PublicLinkedTableFacts, ReadSite};
use crate::{native_public, plan::{Instruction, Plan}, public::{self, Layout}, public_image, Result};
use musicalqlang::table_resource::sha256;
use std::{env, fs, path::PathBuf};

const MIXED: &str = include_str!("../../docs/development/C238/mixed.aud");
const ORDINARY: &str = "aud_process_channels";
const EVENTS: &str = "aud_process_channels_events";
type Verify = fn(&[u8]) -> Result<usize>;
type Audit = fn(&Plan, &Layout, &[u8], &[u8], &str) -> Result<PublicLinkedTableFacts>;

fn check_sites(plan: &Plan, facts: &PublicLinkedTableFacts, entry: &str) {
    let mut operations = Vec::new();
    for (site, linked) in facts.object.sites.iter().zip(&facts.sites) {
        if site.entry != entry { continue; }
        let (operation, expected_resource) = match plan.values[site.value].instruction {
            Instruction::TableRead { resource, .. } => ("clamp", resource),
            Instruction::TableReadWrap { resource, .. } => ("wrap", resource),
            Instruction::TableLerpWrap { resource, .. } => ("lerp", resource),
            Instruction::TableCycle { resource, .. } => ("cycle", resource),
            _ => panic!("non-table instruction at decoded read site"),
        };
        assert_eq!(site.resource, expected_resource);
        assert_eq!(linked.entry, entry);
        assert_eq!(linked.target_rva, facts.resources[site.resource as usize].rva);
        assert_eq!(linked.field_rva, facts.text_rva + site.relocation_offset);
        operations.push((operation, site.resource, site.upper_bound));
    }
    operations.sort_unstable();
    assert_eq!(operations, [("clamp", 0, 2), ("cycle", 1, 4), ("lerp", 1, 4), ("wrap", 0, 2)]);
}

#[test]
#[ignore = "Writes private mixed stereo objects and links the bounded C238 artifacts"]
fn stereo_mixed_reads_bind_object_and_linked_image_in_both_abis() {
    let root = PathBuf::from(env::var_os("C238_OUT").expect("exclusive C238 artifact root"));
    assert!(root.is_absolute());
    fs::create_dir(&root).unwrap();
    let program = musicalqlang::compile(MIXED, None).unwrap();
    let plan = public::lower(&program).unwrap();
    let layout = Layout::new(&program, &plan).unwrap();
    layout.verify_program(&program, &plan).unwrap();

    let ordinary = native_public::encode_stereo_tables(&plan, &layout).unwrap();
    let events = native_public::encode_stereo_tables_with_events(&plan, &layout).unwrap();
    assert_eq!(events.bytes[..ordinary.bytes.len()], ordinary.bytes);
    for (label, encoded, slots, expected_sites, process, exports, verify, audit) in [
        ("ordinary", &ordinary, 1, 4, ORDINARY, &public::CHANNEL_EXPORTS[..], public_image::verify_channels as Verify,
            audit_prepared_stereo_linked as Audit),
        ("events", &events, 2, 8, EVENTS, &public::CHANNEL_EVENT_EXPORTS[..], public_image::verify_channels_with_events,
            audit_prepared_stereo_event_linked),
    ] {
        let dir = root.join(label);
        fs::create_dir(&dir).unwrap();
        let object = dir.join("stereo-public.obj");
        fs::write(&object, &encoded.object).unwrap();
        fs::write(dir.join("stereo-public.s"), &encoded.assembly).unwrap();
        let (image, map) = link_twice(&dir.join("linked"), &object, exports);
        assert_eq!(verify(&image).unwrap(), encoded.stack_bytes);
        let admit = |object: &[u8], image: &[u8]| audit(&plan, &layout, object, image, &map);
        let facts = admit(&encoded.object, &image).unwrap();
        assert_eq!(facts.exports.len(), exports.len());
        assert_eq!(facts.sites.len(), expected_sites);
        assert_eq!(facts.object.sites.len(), expected_sites);
        assert_eq!(facts.event_unwind.is_some(), slots == 2);
        check_sites(&plan, &facts, ORDINARY);
        if slots == 2 { check_sites(&plan, &facts, EVENTS); }
        fs::write(dir.join("linked-facts.txt"), format!("sha256={}\nobject_sha256={}\nstack={}\n{facts:#?}\n",
            sha256(&image), sha256(&encoded.object), encoded.stack_bytes)).unwrap();

        let find_site = |predicate: fn(&Instruction) -> bool| -> &ReadSite {
            facts.object.sites.iter().find(|site| site.entry == process && predicate(&plan.values[site.value].instruction)).unwrap()
        };
        let clamp = find_site(|i| matches!(i, Instruction::TableRead { .. }));
        let lerp = find_site(|i| matches!(i, Instruction::TableLerpWrap { .. }));
        let cycle = find_site(|i| matches!(i, Instruction::TableCycle { .. }));
        let clamp_upper = clamp.clamp_offset as usize + 17;
        assert_eq!(u32le(&encoded.bytes, clamp_upper).unwrap(), clamp.upper_bound);
        let find_code = |site: &ReadSite, needle: &[u8]| {
            let start = site.clamp_offset as usize;
            start + encoded.bytes[start..].windows(needle.len()).position(|window| window == needle).unwrap()
        };
        let lerp_endpoint = find_code(lerp, &[0x3d, 0, 0, 0x80, 0x3f, 0x0f, 0x82]) + 7;
        let cycle_range = find_code(cycle, &[0x41, 0x81, 0xf8, 0, 0, 0x80, 0x4a]) + 6;
        for (name, offset, reason) in [
            ("clamp-upper", clamp_upper, "instruction mismatch"),
            ("lerp-branch", lerp_endpoint, "lerp interior target"),
            ("cycle-normalization", cycle_range, "instruction mismatch"),
        ] {
            let mut changed = encoded.object.clone();
            changed[facts.object.text_file_offset as usize + offset] ^= 1;
            fs::write(dir.join(format!("{name}.obj")), &changed).unwrap();
            let refusal = admit(&changed, &image).unwrap_err();
            assert!(refusal.contains(reason), "{label}/{name}: {refusal}");
            println!("{label}/{name}: {refusal}");
        }

        let pe = Pe::parse(&image, slots).unwrap();
        let site = facts.sites.iter().find(|site| site.entry == process && site.resource == 0).unwrap();
        let offset = pe.locate(site.field_rva, 4).unwrap().1 as usize;
        let target = i64::from(facts.resources[1].rva);
        let displacement = i32::try_from(target - i64::from(site.field_rva) - 4).unwrap();
        let mut changed = image.clone();
        changed[offset..offset + 4].copy_from_slice(&displacement.to_le_bytes());
        fs::write(dir.join("redirected-read.dll"), &changed).unwrap();
        let refusal = admit(&encoded.object, &changed).unwrap_err();
        assert!(refusal.contains("linked REL32 target/resource ID mismatch"), "{label}: {refusal}");
        println!("{label}/redirected-read: {refusal}");
    }
}
