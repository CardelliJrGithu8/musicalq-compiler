//! The general reader consumes generated and retained artifacts without loading them.
use super::super::{encode_body, Body, PublicEncoding};
use crate::{artifact, public::{self, Layout, CHANNEL_EXPORTS}, table_audit::{audit_public_stereo_linked, audit_public_stereo_object}};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{env, fs, path::{Path, PathBuf}, process::Command};

const ORIGINAL: &str = include_str!("../../docs/development/C227/stereo_frame.aud");
const ALTERNATE: &str = include_str!("../../docs/development/C231/alternate.aud");
const ARTIFACT: &str = "stereo-public";

fn link(out: &Path, object: &[u8]) -> (Vec<u8>, String) {
    fs::create_dir(out).unwrap();
    fs::write(out.join(format!("{ARTIFACT}.obj")), object).unwrap();
    let linker = artifact::tool("lld-link");
    let mut command = Command::new(linker);
    command.current_dir(out).args(["/dll", "/noentry", "/nodefaultlib", "/machine:x64", "/timestamp:0",
        "/nxcompat", "/dynamicbase", "/opt:noref", "/map:stereo-public.map", "/out:stereo-public.dll"]);
    command.args(CHANNEL_EXPORTS.map(|name| format!("/export:{name}"))).arg("stereo-public.obj");
    fs::write(out.join("link-command.txt"), format!("{command:?}\n")).unwrap();
    let result = command.output().unwrap();
    fs::write(out.join("link.stdout"), &result.stdout).unwrap();
    fs::write(out.join("link.stderr"), &result.stderr).unwrap();
    assert!(result.status.success());
    (fs::read(out.join(format!("{ARTIFACT}.dll"))).unwrap(),
        fs::read_to_string(out.join(format!("{ARTIFACT}.map"))).unwrap())
}

fn emit(program: &Program) -> (crate::plan::Plan, Layout, PublicEncoding) {
    let plan = public::lower(program).unwrap();
    let layout = Layout::new(program, &plan).unwrap();
    let encoding = encode_body(&plan, &layout, false, Body::Tables, true).unwrap();
    (plan, layout, encoding)
}

#[test]
#[ignore = "Requires the verified C229 image and reviewed bounded C231 construction plan"]
fn admits_verified_program_geometry_and_rejects_same_layout_replacements() {
    let prior = PathBuf::from(env::var_os("C231_RETAINED_IMAGE").expect("retained C229 artifact directory"));
    let prior_object = PathBuf::from(env::var_os("C231_RETAINED_OBJECT").expect("retained C228 object"));
    let root = PathBuf::from(env::var_os("C231_CONSTRUCTION_OUT").expect("exclusive construction root"));
    assert!(prior.is_absolute() && prior_object.is_absolute() && root.is_absolute());
    fs::create_dir(&root).unwrap();
    let original = musicalqlang::compile(ORIGINAL, None).unwrap();
    let (old_plan, old_layout, old_encoding) = emit(&original);
    let old_object = fs::read(prior_object).unwrap();
    let old_image = fs::read(prior.join(format!("{ARTIFACT}.dll"))).unwrap();
    let old_map = fs::read_to_string(prior.join(format!("{ARTIFACT}.map"))).unwrap();
    assert_eq!(sha256(&old_image), "4e19ff12f8c0c35f49a4456173ba844c5cb4e52e5052948fe72756706271bbcc");
    assert_eq!(sha256(&old_object), "2df6bec77c54133f10209d2c53426d554dcf78017ad624b24717d074529f198a");
    assert_eq!(old_encoding.object, old_object);
    let retained = audit_public_stereo_linked(&original, &old_plan, &old_layout, &old_object, &old_image, &old_map).unwrap();
    fs::write(root.join("retained-facts.txt"), format!("{retained:#?}\n")).unwrap();

    let alternate = musicalqlang::compile(ALTERNATE, None).unwrap();
    let (plan, layout, encoding) = emit(&alternate);
    assert_eq!(layout.state_bytes, 32);
    assert_eq!(layout.parameter_offset, 28);
    assert_ne!(encoding.stack_bytes, old_encoding.stack_bytes);
    assert_ne!(plan.channels.as_ref().unwrap().outputs, old_plan.channels.as_ref().unwrap().outputs);
    let facts = audit_public_stereo_object(&alternate, &plan, &layout, &encoding.object).unwrap();
    assert_eq!(facts.resources.iter().map(|row| row.word_count).collect::<Vec<_>>(), [4, 5]);
    let (image, map) = link(&root.join("alternate"), &encoding.object);
    let linked = audit_public_stereo_linked(&alternate, &plan, &layout, &encoding.object, &image, &map).unwrap();
    assert_eq!(linked.object, facts);
    fs::write(root.join("alternate-facts.txt"), format!("image_sha256={}\n{linked:#?}\n", sha256(&image))).unwrap();

    let mut changed_table = alternate.clone();
    changed_table.tables[0].elements[2] = 0.375f32.to_bits();
    let (changed_plan, changed_layout, changed_encoding) = emit(&changed_table);
    assert_eq!((changed_layout.fingerprint, changed_layout.state_bytes), (layout.fingerprint, layout.state_bytes));
    assert!(audit_public_stereo_object(&alternate, &changed_plan, &changed_layout, &changed_encoding.object)
        .unwrap_err().contains("public Program and Plan differ"));
    let (changed_image, changed_map) = link(&root.join("changed-resource"), &changed_encoding.object);
    audit_public_stereo_linked(&changed_table, &changed_plan, &changed_layout, &changed_encoding.object, &changed_image, &changed_map).unwrap();
    assert!(audit_public_stereo_object(&alternate, &plan, &layout, &changed_encoding.object).unwrap_err().contains("public resource word mismatch"));
    assert!(audit_public_stereo_linked(&alternate, &plan, &layout, &encoding.object, &changed_image, &changed_map)
        .unwrap_err().contains("linked resource raw words"));

    let text = facts.text_file_offset as usize;
    let code = &encoding.bytes;
    let query = code.windows(10).position(|word| word == [0xc7, 0x81, 20, 0, 0, 0, 2, 0, 0, 0]).unwrap();
    let empty = code.windows(6).position(|word| word == [0x41, 0x83, 0xf9, 0, 0x0f, 0x84]).unwrap();
    for (label, offset, mask, expected) in [
        ("changed-query", query + 6, 3, "instruction mismatch"),
        ("changed-empty-target", empty + 6, 1, "stereo status branch target"),
        ("changed-state-reload", facts.state_reload_offset as usize + 4, 8, "public table state pointer reload"),
    ] {
        let mut altered = encoding.object.clone();
        altered[text + offset] ^= mask;
        fs::write(root.join(format!("{label}.obj")), &altered).unwrap();
        let refusal = audit_public_stereo_object(&alternate, &plan, &layout, &altered).unwrap_err();
        assert!(refusal.contains(expected), "{label}: {refusal}");
        println!("{label}: {refusal}");
    }
    let clamped = musicalqlang::compile(&ALTERNATE.replace("table_read_wrap(", "table_read("), None).unwrap();
    let (clamp_plan, clamp_layout, clamp_object) = emit(&clamped);
    audit_public_stereo_object(&clamped, &clamp_plan, &clamp_layout, &clamp_object.object).unwrap();
    assert!(audit_public_stereo_object(&alternate, &plan, &layout, &clamp_object.object).is_err());
}
