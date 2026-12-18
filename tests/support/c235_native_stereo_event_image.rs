//! Linked-image checks for the held C234 planar event objects.
use super::{audit_public_stereo_event_linked, audit_public_stereo_linked, u32le, Pe};
use crate::{artifact, public::{self, Layout, CHANNEL_EVENT_EXPORTS}};
use musicalqlang::table_resource::sha256;
use std::{env, fs, path::{Path, PathBuf}, process::Command};

const ORIGINAL: &str = include_str!("../../docs/development/C227/stereo_frame.aud");
const ALTERNATE: &str = include_str!("../../docs/development/C231/alternate.aud");
const FILES: [&str; 3] = ["stereo-public.dll", "stereo-public.lib", "stereo-public.map"];

pub(super) fn link_twice(root: &Path, object: &Path, exports: &[&str]) -> (Vec<u8>, String) {
    fs::create_dir(root).unwrap();
    for label in ["link-01", "link-02"] {
        let out = root.join(label);
        fs::create_dir(&out).unwrap();
        let mut command = Command::new(artifact::tool("lld-link"));
        command.current_dir(&out).args(["/dll", "/noentry", "/nodefaultlib", "/machine:x64", "/timestamp:0",
            "/nxcompat", "/dynamicbase", "/opt:noref", "/map:stereo-public.map", "/out:stereo-public.dll"]);
        command.args(exports.iter().map(|name| format!("/export:{name}"))).arg(object);
        fs::write(out.join("link-command.txt"), format!("{command:?}\n")).unwrap();
        let result = command.output().unwrap();
        fs::write(out.join("link.stdout"), &result.stdout).unwrap();
        fs::write(out.join("link.stderr"), &result.stderr).unwrap();
        assert!(result.status.success());
    }
    let [dll, _, mapping] = FILES.map(|name| {
        let first = fs::read(root.join("link-01").join(name)).unwrap();
        assert_eq!(fs::read(root.join("link-02").join(name)).unwrap(), first);
        first
    });
    (dll, String::from_utf8(mapping).unwrap())
}

#[test]
#[ignore = "Requires sealed C234 artifacts and the bounded C235 link plan"]
fn stereo_event_images_bind_both_processes_and_reject_changed_payloads() {
    let inputs = PathBuf::from(env::var_os("C235_OBJECTS").expect("held C234 object root"));
    let root = PathBuf::from(env::var_os("C235_OUT").expect("exclusive link root"));
    assert!(root.is_absolute() && inputs.is_absolute());
    fs::create_dir(&root).unwrap();
    for (name, source, object_sha, frame) in [
        ("original", ORIGINAL, "e555704362c8b8f3caa034aae190bcbb9cde9431e9c3953d6edcd4d3c82c0302", 232),
        ("alternate", ALTERNATE, "9e09f0815a11a4330749c79aac7abcc30a738b7ad12cb68ba2c45c2b68a9bfe3", 248),
    ] {
        let input = inputs.join(name).join("stereo-public.obj");
        let object = fs::read(&input).unwrap();
        assert_eq!(sha256(&object), object_sha);
        let path = root.join(name);
        let (image, map) = link_twice(&path, &input, &CHANNEL_EVENT_EXPORTS);
        let program = musicalqlang::compile(source, None).unwrap();
        let plan = public::lower(&program).unwrap();
        let layout = Layout::new(&program, &plan).unwrap();
        let admit = |image: &[u8], map: &str| audit_public_stereo_event_linked(&program, &plan, &layout, &object, image, map);
        let facts = admit(&image, &map).unwrap();
        assert_eq!(facts.exports.len(), 8);
        assert_eq!(crate::public_image::verify_channels_with_events(&image).unwrap(), frame);
        assert_eq!(facts.sites.len(), 4);
        let target = |index: usize| facts.resources[index].rva;
        assert_eq!(facts.sites.iter().map(|site| (site.entry, site.target_rva)).collect::<Vec<_>>(),
            [("aud_process_channels", target(0)), ("aud_process_channels", target(1)),
             ("aud_process_channels_events", target(0)), ("aud_process_channels_events", target(1))]);
        let event = facts.event_unwind.as_ref().unwrap();
        assert!(facts.process_range.1 < event.process_range.0 && facts.unwind_rva + 8 == event.unwind_rva);
        assert!(audit_public_stereo_linked(&program, &plan, &layout, &object, &image, &map).is_err());
        fs::write(path.join("linked-facts.txt"), format!("sha256={}\n{facts:#?}\n", sha256(&image))).unwrap();
        if name != "alternate" { continue; }

        let pe = Pe::parse(&image, 2).unwrap();
        let directory = pe.bytes_at(pe.directories[0].0, 40).unwrap();
        let eat = pe.locate(u32le(directory, 28).unwrap(), 32).unwrap().1 as usize;
        let event_export = (0..8).map(|slot| eat + slot * 4)
            .find(|&slot| u32le(&image, slot).unwrap() == event.process_range.0).unwrap();
        let field = pe.locate(facts.sites[2].field_rva, 4).unwrap().1 as usize;
        let unwind = pe.locate(event.unwind_rva, 8).unwrap().1 as usize;
        let text = pe.sections[0].raw as usize;
        let reload = facts.object.events.as_ref().unwrap().state_reload_offset as usize;
        let pdata = pe.sections[2].raw as usize;
        for (label, at, value, reason) in [
            ("changed-event-export", event_export, 1, "public linked export object offset"),
            ("redirected-event-table", field, 4, "linked REL32 target/resource ID mismatch"),
            ("changed-event-state-reload", text + reload + 4, 8, "linked instruction/descriptor changed outside REL32"),
            ("changed-event-unwind-frame", unwind + 6, 1, "public linked unwind bytes"),
            ("changed-event-runtime-end", pdata + 16, 1, "public linked runtime function range"),
            ("changed-table-word", facts.resources[0].file_offset as usize, 1, "linked resource raw words"),
        ] {
            let mut changed = image.clone();
            changed[at] ^= value;
            fs::write(path.join(format!("{label}.dll")), &changed).unwrap();
            let error = admit(&changed, &map).unwrap_err();
            assert!(error.contains(reason), "{label}: {error}");
            println!("{label}: {error}");
        }
        let mut changed = image.clone();
        changed[pdata + 20..pdata + 24].copy_from_slice(&facts.unwind_rva.to_le_bytes());
        fs::write(path.join("event-unwind-points-to-ordinary.dll"), &changed).unwrap();
        assert!(admit(&changed, &map).unwrap_err().contains("public linked runtime function range"));
        let foreign = map.replace("stereo-public.obj", "other.obj");
        fs::write(path.join("foreign.map"), &foreign).unwrap();
        assert!(admit(&image, &foreign).unwrap_err().contains("map exact object/symbol anchor"));
    }
}
