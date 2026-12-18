use musicalqcompiler::{artifact, native, plan::Plan, table_audit};
use std::{env, fs, path::Path};

const SOURCE: &str = include_str!("../docs/development/C204/wrap.aud");

#[test]
fn wrapped_reads_bind_nonzero_divisors_and_preserve_parameter_bits() {
    let program = musicalqlang::compile(SOURCE, Some("NativeWrappedTable")).unwrap();
    let plan = Plan::lower(&program).unwrap();
    for length in [1, 2, 3, 255, 65535, 65536] {
        let mut sized = plan.clone();
        sized.tables[0].resize(length, 0);
        for encoding in [
            native::encode_table_tick(&sized).unwrap(),
            native::encode_table_block(&sized).unwrap(),
        ] {
            let [site] = encoding.relocations.as_slice() else {
                panic!("exactly one table address")
            };
            let field = site.offset as usize;
            let code = &encoding.encoding.bytes[field - 38..field + 10];
            assert_eq!(&code[12..14], &[0x41, 0xb8]);
            assert_eq!(&code[14..18], &(length as u32).to_le_bytes());
            assert_eq!(&code[6..11], &[0x66, 0x48, 0x0f, 0x6e, 0xe2]);
            assert_eq!(&code[30..35], &[0x66, 0x48, 0x0f, 0x7e, 0xe2]);
            assert_eq!(&code[38..42], &[0; 4]);
        }
    }
    assert!(native::encode(&plan)
        .err()
        .unwrap()
        .contains("unsupported in C028"));

    if let Some(destination) = env::var_os("C204_CONSTRUCTION_OUT") {
        let destination = Path::new(&destination);
        assert!(destination.is_absolute());
        let built = artifact::build_table_native(&plan, destination).unwrap();
        let object = fs::read(&built.object).unwrap();
        let image = fs::read(&built.dll).unwrap();
        let map = fs::read_to_string(built.dll.with_extension("map")).unwrap();
        let audited = table_audit::audit_linked(&plan, &object, &image, &map).unwrap();
        assert_eq!(audited.object.sites.len(), 2);
        let controls = destination.join("controls");
        fs::create_dir(&controls).unwrap();
        for site in &audited.object.sites {
            assert_eq!(site.upper_bound, 2);
            assert_eq!(site.relocation_offset - site.clamp_offset, 38);
            let start = (audited.object.text_file_offset + site.clamp_offset) as usize;
            for (label, offset, value) in [
                ("zero-divisor", 14, 0),
                ("missing-sign-extension", 11, 0x90),
                ("wrong-rdx-restore", 33, 0x6e),
            ] {
                let mut changed = object.clone();
                assert_ne!(changed[start + offset], value);
                changed[start + offset] = value;
                fs::write(
                    controls.join(format!("{}-{label}.obj", site.entry)),
                    &changed,
                )
                .unwrap();
                let reason = table_audit::audit_object(&plan, &changed).unwrap_err();
                assert!(reason.contains("instruction mismatch"), "{reason}");
            }
        }
    }
}
