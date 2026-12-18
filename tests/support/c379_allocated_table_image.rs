use super::{audit_allocated_linked, audit_allocated_object, u32le, AllocatedTableCode, Pe};
use crate::{artifact::{self, Backend}, module, native};
use std::{fs, path::{Path, PathBuf}};

const SOURCE: &str = include_str!("../../docs/development/C379/mixed.aud");

#[test]
fn allocated_table_factory_binds_linked_object_image_and_read_sites() {
    let data = std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/conformance"));
    let root = data.join("allocated-table-factory");
    let plan = crate::compile(SOURCE, None).unwrap();
    let built = artifact::build_allocated_table_native(&plan, &root.join("allocated")).unwrap();
    assert_eq!(built.backend, Backend::NativeAllocated);
    let bytes = fs::read(&built.object).unwrap();
    let image = fs::read(&built.dll).unwrap();
    let map = fs::read_to_string(built.object.with_extension("map")).unwrap();

    let (tick, block, _) = native::encode_allocated_tables(&plan).unwrap();
    let mut text = tick.encoding.bytes;
    let block_offset = text.len().next_multiple_of(16) as u32;
    text.resize(block_offset as usize, 0x90);
    text.extend(block.encoding.bytes);
    let query_offset = module::append_native_query(&mut text, &module::descriptor(&plan).unwrap()).unwrap();
    let code = AllocatedTableCode { text: &text, block_offset, query_offset };
    let linked = audit_allocated_linked(&plan, &bytes, &image, &map, code).unwrap();
    assert_eq!(linked.object.sites.iter().map(|site| (site.entry, site.resource, site.upper_bound)).collect::<Vec<_>>(),
        [("tick", 0, 2), ("tick", 1, 4), ("block", 0, 2), ("block", 1, 4)]);
    assert_eq!(linked.allocated_json(), fs::read_to_string(built.object.with_extension("table-audit.json")).unwrap());
    assert!(fs::read_to_string(built.object.with_extension("allocation.txt")).unwrap()
        .contains("Table reads use verified positive table lengths"));
    assert!(artifact::build_allocated_table_native(&plan, &root.join("allocated")).is_err());

    let controls = root.join("refused-copies");
    fs::create_dir(&controls).unwrap();
    let base = linked.object.text_file_offset as usize;
    let relocation = u32le(&bytes, 44).unwrap() as usize;
    let symbols = u32le(&bytes, 8).unwrap() as usize;
    for (label, offset, mask, reason) in [
        ("scale", base + linked.object.sites[0].relocation_offset as usize + 9, 0x40, "instruction mismatch"),
        ("divisor", base + linked.object.sites[1].clamp_offset as usize + 12, 1, "instruction mismatch"),
        ("resource", relocation + 4, 7, "REL32 field/resource/type mismatch"),
        ("entry", symbols + 18 + 8, 1, "allocated entry offsets"),
    ] {
        let mut changed = bytes.clone();
        changed[offset] ^= mask;
        fs::write(controls.join(format!("{label}.obj")), &changed).unwrap();
        let refusal = audit_allocated_object(&plan, &changed, code).unwrap_err();
        assert!(refusal.contains(reason), "{label}: {refusal}");
        fs::write(controls.join(format!("{label}.txt")), refusal).unwrap();
    }

    let (_, offset) = Pe::parse(&image, 0).unwrap().locate(linked.sites[0].field_rva, 4).unwrap();
    let mut changed = image.clone();
    changed[offset as usize] ^= 4;
    fs::write(controls.join("linked-target.dll"), &changed).unwrap();
    let refusal = audit_allocated_linked(&plan, &bytes, &changed, &map, code).unwrap_err();
    assert!(refusal.contains("linked REL32 target/resource ID mismatch"), "{refusal}");
    fs::write(controls.join("linked-target.txt"), refusal).unwrap();

    let predecessor = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("artifacts/development-C204/review-01/wrapped-object-01");
    let legacy_plan = crate::compile(include_str!("../../docs/development/C204/wrap.aud"), None).unwrap();
    let legacy = artifact::build_table_native(&legacy_plan, &root.join("legacy")).unwrap();
    for suffix in ["obj", "dll", "plan", "descriptor.bin", "metadata.json", "table-audit.json"] {
        let want = predecessor.join(format!("native-tables.{suffix}"));
        assert_eq!(fs::read(legacy.dll.with_extension(suffix)).unwrap(), fs::read(want).unwrap(), "{suffix}");
    }
}


#[test]
fn allocated_table_lerp_binds_both_loads_and_fraction_control_flow() {
    let data = std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/conformance"));
    let root = data.join("allocated-table-lerp");
    let plan = crate::compile(include_str!("../../docs/development/C381/lerp.aud"), None).unwrap();
    let image = artifact::build_allocated_table_native(&plan, &root.join("allocated")).unwrap();
    let bytes = fs::read(&image.object).unwrap();

    let (tick, block, report) = native::encode_allocated_tables(&plan).unwrap();
    assert!(report.spill_stores > 0 && report.spill_reloads > 0);
    assert!(report.processing_work_bound.contains("bounded local forward branches"));
    assert!(tick.encoding.assembly.contains(".Llerp_allocated_tick_"));
    assert!(block.encoding.assembly.contains(".Llerp_allocated_block_"));
    let mut text = tick.encoding.bytes;
    let block_offset = text.len().next_multiple_of(16) as u32;
    text.resize(block_offset as usize, 0x90);
    text.extend(block.encoding.bytes);
    let query_offset = module::append_native_query(&mut text, &module::descriptor(&plan).unwrap()).unwrap();
    let code = AllocatedTableCode { text: &text, block_offset, query_offset };
    let bound = audit_allocated_object(&plan, &bytes, code).unwrap();
    assert_eq!(bound.sites.iter().map(|site| (site.resource, site.upper_bound)).collect::<Vec<_>>(),
        [(0, 2), (1, 0), (0, 2), (1, 0)]);
    let site = bound.sites.first().unwrap();
    let field = bound.text_file_offset as usize + site.relocation_offset as usize;
    let left = (bytes[field + 8] >> 3) & 3;
    let controls = root.join("refused-copies");
    fs::create_dir(&controls).unwrap();
    for (name, offset, edited, reason) in [
        ("successor-scale", 13, 0xd0, "instruction mismatch"),
        ("fraction-alias", 27, 0xc0 | (left << 3), "interpolation registers alias"),
        ("endpoint-target", 35, bytes[field + 35] ^ 1, "lerp endpoint target"),
    ] {
        let mut changed = bytes.clone();
        changed[field + offset] = edited;
        fs::write(controls.join(format!("{name}.obj")), &changed).unwrap();
        let refusal = audit_allocated_object(&plan, &changed, code).unwrap_err();
        assert!(refusal.contains(reason), "{name}: {refusal}");
        fs::write(controls.join(format!("{name}.txt")), refusal).unwrap();
    }

    let mut maximum = plan.clone();
    maximum.tables[0] = (-32768..32768).map(|value| (value as f32).to_bits()).collect();
    let maximum = artifact::build_allocated_table_native(&maximum, &root.join("maximum")).unwrap();
    assert!(fs::read_to_string(maximum.object.with_extension("table-audit.json")).unwrap().contains("\"upper_bound\":65535"));

    let predecessor = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("artifacts/development-C207/review-01/construction-01/three");
    let legacy_plan = crate::compile(include_str!("../../docs/development/C177/lerp.aud"), Some("D6Lerp")).unwrap();
    let legacy = artifact::build_table_native(&legacy_plan, &root.join("legacy")).unwrap();
    for suffix in ["obj", "dll", "plan", "descriptor.bin", "metadata.json", "table-audit.json"] {
        assert_eq!(fs::read(legacy.dll.with_extension(suffix)).unwrap(),
            fs::read(predecessor.join(format!("native-tables.{suffix}"))).unwrap(), "{suffix}");
    }
}


#[test]
fn allocated_table_cycle_binds_raw_phase_and_both_cell_addresses() {
    let data = std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/conformance"));
    let root = data.join("allocated-table-cycle");
    let plan = crate::compile(include_str!("../../docs/development/C383/cycle.aud"), None).unwrap();
    let built = artifact::build_allocated_table_native(&plan, &root.join("allocated")).unwrap();
    let bytes = fs::read(&built.object).unwrap();
    let (tick, block, report) = native::encode_allocated_tables(&plan).unwrap();
    assert!(report.spill_reloads > 0 && report.spill_stores > 0);
    assert!(tick.encoding.assembly.contains(".Lcycle_allocated_tick_"));
    assert!(block.encoding.assembly.contains(".Lcycle_allocated_block_"));
    let phase_mask = "sbb r8d, r8d\n  and eax, r8d";
    assert_eq!(tick.encoding.assembly.matches(phase_mask).count(), 2);
    assert_eq!(block.encoding.assembly.matches(phase_mask).count(), 2);
    let mut text = tick.encoding.bytes;
    let block_offset = text.len().next_multiple_of(16) as u32;
    text.resize(block_offset as usize, 0x90);
    text.extend(block.encoding.bytes);
    let query_offset = module::append_native_query(&mut text, &module::descriptor(&plan).unwrap()).unwrap();
    let canonical = AllocatedTableCode { text: &text, block_offset, query_offset };
    let bound = audit_allocated_object(&plan, &bytes, canonical).unwrap();
    assert_eq!(bound.sites.iter().map(|site| (site.resource, site.upper_bound)).collect::<Vec<_>>(),
        [(0, 2), (1, 0), (0, 2), (1, 0)]);
    let first = bound.sites.first().unwrap();
    let start = bound.text_file_offset as usize + first.clamp_offset as usize;
    let field = bound.text_file_offset as usize + first.relocation_offset as usize;
    let offset = |sequence: &[u8]| {
        let sites: Vec<_> = bytes[start..field].windows(sequence.len())
            .enumerate().filter_map(|(index, bytes)| (bytes == sequence).then_some(start + index))
            .collect();
        let [index] = sites.as_slice() else { panic!("unexpected cycle opcode count"); };
        *index
    };
    let controls = root.join("refused-copies");
    fs::create_dir(&controls).unwrap();
    for (label, at, replacement, reason) in [
        ("phase-bound", offset(&[0x41,0x81,0xf8,0,0,0x80,0x4a]) + 6, 0x4b, "instruction mismatch"),
        ("phase-mask", offset(&[0x45,0x19,0xc0,0x44,0x21,0xc0]) + 2, 0xc8, "instruction mismatch"),
        ("conversion", offset(&[0xf3,0x0f,0x2c]) + 2, 0x2d, "instruction mismatch"),
        ("floor-target", offset(&[0x0f,0x86]) + 2, 5, "cycle floor correction target"),
        ("successor-scale", field + 13, 0xd0, "instruction mismatch"),
    ] {
        let mut changed = bytes.clone();
        changed[at] = replacement;
        fs::write(controls.join(format!("{label}.obj")), &changed).unwrap();
        let refused = audit_allocated_object(&plan, &changed, canonical).unwrap_err();
        assert!(refused.contains(reason), "{label}: {refused}");
        fs::write(controls.join(format!("{label}.txt")), refused).unwrap();
    }

    let mut maximum = plan.clone();
    maximum.tables[0] = (-32768..32768).map(|value| (value as f32).to_bits()).collect();
    let maximum = artifact::build_allocated_table_native(&maximum, &root.join("maximum")).unwrap();
    assert!(fs::read_to_string(maximum.object.with_extension("table-audit.json")).unwrap().contains("\"upper_bound\":65535"));

    let predecessor = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("artifacts/development-C208/review-01/construction-01/three");
    let legacy_plan = crate::compile(include_str!("../../docs/development/C178/cycle.aud"), Some("D6Cycle")).unwrap();
    let legacy = artifact::build_table_native(&legacy_plan, &root.join("legacy")).unwrap();
    for suffix in ["obj", "dll", "plan", "descriptor.bin", "metadata.json", "table-audit.json"] {
        assert_eq!(fs::read(legacy.dll.with_extension(suffix)).unwrap(),
            fs::read(predecessor.join(format!("native-tables.{suffix}"))).unwrap(), "{suffix}");
    }
}

#[test]
fn c390_matching_scratch_table_images_are_admitted() {
    use musicalqlang::table_resource::sha256;

    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let output = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT")
        .expect("C390 requires a bounded output directory"));
    let fixtures = include_str!("../../docs/development/C390/fixtures.tsv");
    for row in fixtures.lines() {
        let [label, source, allocated, digest, words]: [&str; 5] =
            row.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let source = fs::read_to_string(manifest.join(source)).unwrap();
        let allocated = manifest.join(allocated);
        let expected_words = words.parse::<usize>().unwrap();
        let mut plan = crate::compile(&source, None).unwrap();
        if expected_words == 65_536 {
            plan.tables[0] = (-32768..32768).map(|value| (value as f32).to_bits()).collect();
        }
        assert_eq!(plan.tables[0].len(), expected_words);
        assert_eq!(sha256(&fs::read(&allocated).unwrap()), digest);
        assert_eq!(fs::read(allocated.with_extension("plan")).unwrap(), plan.dump().as_bytes());
        let scratch = artifact::build_table_native(&plan, &output.join(label)).unwrap();
        for suffix in ["plan", "descriptor.bin"] {
            assert_eq!(fs::read(scratch.dll.with_extension(suffix)).unwrap(),
                fs::read(allocated.with_extension(suffix)).unwrap(), "{label} {suffix}");
        }
        let object = fs::read(&scratch.object).unwrap();
        let image = fs::read(&scratch.dll).unwrap();
        assert_ne!(sha256(&image), digest);
        let map = fs::read_to_string(scratch.dll.with_extension("map")).unwrap();
        let linked = super::audit_linked(&plan, &object, &image, &map).unwrap();
        assert_eq!(linked.json(), fs::read_to_string(scratch.dll.with_extension("table-audit.json")).unwrap());
        assert!(linked.sites.iter().any(|site| site.entry == "tick"));
        assert!(linked.sites.iter().any(|site| site.entry == "block"));
    }
    assert_eq!(fixtures.lines().count(), 5);
}
