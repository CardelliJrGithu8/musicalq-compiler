#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::public::{self, CHANNEL_EVENT_EXPORTS, CHANNEL_EXPORTS};
use musicalqcompiler::table_audit::{audit_public_stereo_event_linked, audit_public_stereo_linked};
use std::{env, fs, path::PathBuf};

const SOURCE: &str = include_str!("../docs/development/C465/stereo-numeric-tables.aud");

#[test]
fn stereo_numeric_tables_bind_both_public_process_entries() {
    let root = env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join(format!("c465-stereo-numeric-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    for (label, events, exports) in [
        ("ordinary", false, &CHANNEL_EXPORTS[..]),
        ("events", true, &CHANNEL_EVENT_EXPORTS[..]),
    ] {
        let directory = root.join(label);
        let build = if events { public::build_native_tables_with_events } else { public::build_native_tables };
        let admit = if events { audit_public_stereo_event_linked } else { audit_public_stereo_linked };
        let built = build(&program, &directory, 3).unwrap();
        let object = fs::read(&built.object).unwrap();
        let image = fs::read(&built.dll).unwrap();
        let map = fs::read_to_string(built.dll.with_extension("map")).unwrap();
        let audit = |object: &[u8], image: &[u8]| {
            admit(&program, &built.plan, &built.layout, object, image, &map)
        };
        let facts = audit(&object, &image).unwrap();
        assert_eq!(facts.exports.len(), exports.len());
        assert!(exports.iter().all(|name| facts.exports.iter().any(|(actual, _)| actual.as_str() == *name)));
        assert_eq!(facts.resources.iter().map(|resource| resource.bytes).collect::<Vec<_>>(), [12, 20]);
        assert_eq!(facts.sites.len(), if events { 8 } else { 4 });
        assert_eq!(facts.event_unwind.is_some(), events);

        let object_text = facts.object.text_file_offset as usize;
        let pe = u32::from_le_bytes(image[60..64].try_into().unwrap()) as usize;
        let optional_bytes = u16::from_le_bytes(image[pe + 20..pe + 22].try_into().unwrap()) as usize;
        let section = pe + 24 + optional_bytes;
        assert_eq!(&image[section..section + 8], b".text\0\0\0");
        let image_text = u32::from_le_bytes(image[section + 20..section + 24].try_into().unwrap()) as usize;
        let events = facts.object.events.as_ref();
        let mut bodies = vec![("ordinary", facts.object.body_start, facts.object.body_end)];
        if let Some(events) = events {
            bodies.push(("events", events.body_start, events.body_end));
        }
        for (entry, start, end) in bodies {
            let text = &object[object_text + start as usize..object_text + end as usize];
            let restore = [0xd3, 0xe0, 0x4c, 0x89, 0xc1];
            let offset = start as usize + text.windows(restore.len()).position(|code| code == restore).unwrap() + 4;
            let mut changed_object = object.clone();
            changed_object[object_text + offset] ^= 1;
            let error = audit(&changed_object, &image).unwrap_err();
            assert!(error.contains("instruction mismatch"), "{entry}: {error}");
            fs::write(directory.join(format!("refused-{entry}-shift-restore.obj")), changed_object).unwrap();

            let mut changed_image = image.clone();
            changed_image[image_text + offset] ^= 1;
            let error = audit(&object, &changed_image).unwrap_err();
            assert!(error.contains("linked instruction/descriptor changed"), "{entry}: {error}");
            fs::write(directory.join(format!("refused-{entry}-shift-restore.dll")), changed_image).unwrap();
        }
        fs::write(directory.join("machine-facts.txt"), format!("{facts:#?}\n")).unwrap();
    }
}
