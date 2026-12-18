#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{public, table_audit};
use std::{env, fs, path::PathBuf};

const SYNTH: &str = include_str!("../docs/development/C470/stereo-synth.aud");
const EFFECT: &str = include_str!("../docs/development/C470/mono-to-stereo.aud");
const SIDECHAIN: &str = include_str!("../docs/development/C474/sidechain-tables.aud");
const DOWNMIX: &str = include_str!("../docs/development/C477/downmix.aud");
const WIDE: &str = include_str!("../docs/development/C477/wide.aud");

#[test]
fn planar_table_images_bind_declared_inputs() {
    let root = env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT")
        .map(PathBuf::from).unwrap_or_else(env::temp_dir)
        .join(format!("c470-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    for (shape, source, (inputs, outputs), sites) in [
        ("synth", SYNTH, (0, 2), 2),
        ("effect", EFFECT, (1, 2), 2),
        ("sidechain", SIDECHAIN, (3, 2), 2),
        ("downmix", DOWNMIX, (2, 1), 1),
        ("wide", WIDE, (8, 8), 8),
    ] {
        let program = musicalqlang::compile(source, None).unwrap();
        assert_eq!((program.inputs.len(), program.outputs.len()), (inputs, outputs));
        let input_names = format!("{:?}", program.inputs).replace(", ", ",");
        for (route, events) in [("ordinary", false), ("events", true)] {
            let directory = root.join(shape).join(route);
            let build = if events { public::build_native_tables_with_events } else { public::build_native_tables };
            let admit = if events { table_audit::audit_public_stereo_event_linked } else { table_audit::audit_public_stereo_linked };
            let artifact = build(&program, &directory, 3).unwrap();
            let metadata = fs::read_to_string(artifact.dll.with_extension("metadata.json")).unwrap();
            assert!(metadata.contains(&format!("\"input_channels\":{inputs},")));
            assert!(metadata.contains(&format!("\"input_names\":{input_names},")));
            assert!(metadata.contains(&format!("\"output_channels\":{outputs},")));
            let object = fs::read(&artifact.object).unwrap();
            let image = fs::read(&artifact.dll).unwrap();
            let map = fs::read_to_string(artifact.dll.with_extension("map")).unwrap();
            let audit = |object: &[u8], image: &[u8]| admit(&program, &artifact.plan, &artifact.layout, object, image, &map);
            let facts = audit(&object, &image).unwrap();
            assert_eq!(facts.exports.len(), if events { 8 } else { 6 });
            assert_eq!(facts.sites.len(), sites * (1 + usize::from(events)));
            assert_eq!(facts.resources.len(), 1);

            let object_text = facts.object.text_file_offset as usize;
            let pe = u32::from_le_bytes(image[60..64].try_into().unwrap()) as usize;
            let optional_size = u16::from_le_bytes(image[pe+20..pe+22].try_into().unwrap()) as usize;
            let section = pe + 24 + optional_size;
            assert_eq!(&image[section..section+8], b".text\0\0\0");
            let image_text = u32::from_le_bytes(image[section+20..section+24].try_into().unwrap()) as usize;
            let code = &object[object_text..object_text + facts.object.text_size as usize];
            let query_count = [0xc7, 0x81, 20, 0, 0, 0, inputs as u8, 0, 0, 0];
            let query = code[..facts.object.process_offset as usize]
                .windows(query_count.len()).position(|bytes| bytes == query_count).unwrap() + 6;
            let mut changes = vec![("input-count", query, 1)];
            if outputs != 2 {
                let query_outputs = [0xc7, 0x81, 24, 0, 0, 0, outputs as u8, 0, 0, 0];
                let query = code[..facts.object.process_offset as usize].windows(query_outputs.len())
                    .position(|bytes| bytes == query_outputs).unwrap() + 6;
                changes.push(("output-count", query, 1));
            }
            if matches!(inputs, 1 | 3 | 8) {
                let (start, end) = facts.object.events.as_ref().map_or((facts.object.process_offset, facts.object.body_start),
                    |entry| (entry.process_offset, entry.body_start));
                let load = [0x4c, 0x8b, 0x92, (inputs as u8 - 1) * 8, 0, 0, 0];
                let offset = code[start as usize..end as usize].windows(load.len()).position(|bytes| bytes == load).unwrap();
                let control = match inputs { 1 => "second-input-pointer", 3 => "redirected-key-pointer", _ => "redirected-last-input" };
                changes.push((control, start as usize + offset + 3, 8));
                if outputs == 8 {
                    let load = [0x4d, 0x8b, 0x90, 56, 0, 0, 0];
                    let offset = code[start as usize..end as usize].windows(load.len()).position(|bytes| bytes == load).unwrap();
                    changes.push(("redirected-last-output", start as usize + offset + 3, 8));
                }
            }
            for (name, offset, mask) in changes {
                let mut refused_object = object.clone();
                refused_object[object_text + offset] ^= mask;
                let error = audit(&refused_object, &image).unwrap_err();
                assert!(error.contains("instruction mismatch"), "{shape}/{route}/{name}: {error}");
                fs::write(directory.join(format!("refused-{name}.obj")), refused_object).unwrap();
                let mut refused_image = image.clone();
                refused_image[image_text + offset] ^= mask;
                let error = audit(&object, &refused_image).unwrap_err();
                assert!(error.contains("linked instruction/descriptor changed"), "{shape}/{route}/{name}: {error}");
                fs::write(directory.join(format!("refused-{name}.dll")), refused_image).unwrap();
            }
            fs::write(directory.join("machine-facts.txt"), format!("{facts:#?}\n")).unwrap();
        }
    }
    for input_overflow in [true, false] {
        let mut program = musicalqlang::compile(WIDE, None).unwrap();
        let outside = root.join(if input_overflow { "nine-input-refusal" } else { "nine-output-refusal" });
        if input_overflow { program.inputs.push("spare".into()); }
        else { program.outputs.push(program.outputs[0].clone()); }
        let error = public::build_native_tables_with_events(&program, &outside, 3).err().unwrap();
        assert!(error.contains("at most 8"), "{error}");
        assert!(!outside.exists());
    }
}
