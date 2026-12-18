//! Bind the privately qualified C228 object to a reproducible planar image.
use super::{add, audit_stereo_table_frame, bad, check_runtime_function, linked_resources, linked_sites,
    map_symbols, require, u16le, u32le, LinkedResource, LinkedSite, Pe, ResourceFacts};
use crate::{artifact, native::TableRelocation, public::{self, CHANNEL_EXPORTS}, public_object::Object, Result};
use musicalqlang::table_resource::sha256;
use std::{env, fs, path::PathBuf, process::Command};

const OBJECT_SHA: &str = "2df6bec77c54133f10209d2c53426d554dcf78017ad624b24717d074529f198a";
const OBJECT_NAME: &str = "stereo-public.obj";
const PAYLOAD: [&str; 3] = ["stereo-public.dll", "stereo-public.lib", "stereo-public.map"];
const BODY: std::ops::Range<usize> = 2256..2692;
const PROC: &str = "aud_process_channels";
const XDATA: &str = ".xdata$aud_process_channels";
const MARKERS: [&str; 3] = ["mq_stereo_table_body_start", "mq_stereo_table_body_end", "aud_process_channels$end"];
const SOURCE: &str = include_str!("../../docs/development/C227/stereo_frame.aud");

#[derive(Debug)]
struct LinkedFrame {
    exports: Vec<(String, u32)>,
    resources: Vec<LinkedResource>,
    sites: Vec<LinkedSite>,
    process_range: (u32, u32),
    unwind_rva: u32,
}

fn admit(object: &[u8], image: &[u8], map: &str) -> Result<LinkedFrame> {
    require(sha256(object) == OBJECT_SHA, "exact C228 object identity")?;
    let coff = Object::read(object)?;
    let sections = coff.sections();
    let bytes = coff.raw_section(0)?;
    let program = musicalqlang::compile(SOURCE, None).map_err(|error| error.to_string())?;
    let plan = public::lower(&program)?;
    let symbol = |name: &str| coff.symbols().iter().flatten().find(|symbol| symbol.name == name)
        .ok_or_else(|| bad(format!("missing object symbol {name}")));
    let mut resources = Vec::new();
    for (id, table) in plan.tables.iter().enumerate() {
        let name = format!("mq_table_{id}");
        let index = coff.symbols().iter().position(|candidate| candidate.as_ref().is_some_and(|item| item.name == name))
            .ok_or_else(|| bad("missing object resource symbol"))?;
        let offset = symbol(&name)?.value;
        resources.push(ResourceFacts { id: id as u32, word_count: table.len() as u32,
            section_offset: offset as u32, symbol_index: index as u32 });
    }
    let relocations = sections[0].relocations.iter().map(|relocation| {
        require(relocation.kind == 4 && relocation.offset >= BODY.start && relocation.offset + 4 <= BODY.end, "object stereo REL32 range")?;
        let resource = resources.iter().find(|row| row.symbol_index as usize == relocation.symbol)
            .ok_or_else(|| bad("object stereo REL32 resource"))?;
        Ok(TableRelocation { offset: (relocation.offset - BODY.start) as u32, resource: resource.id })
    }).collect::<Result<Vec<_>>>()?;
    let mut read_sites = audit_stereo_table_frame(&plan, &bytes[BODY], &relocations)?;
    for site in &mut read_sites { site.relocation_offset += BODY.start as u32; }

    let pe = Pe::parse(image, 1)?;
    let [text, rdata, pdata] = pe.sections.as_slice() else { return Err(bad("stereo image section count")); };
    require(text.flags == 0x6000_0020 && rdata.flags == 0x4000_0040 && pdata.flags == 0x4000_0040
        && text.virtual_size as usize == bytes.len() && pdata.virtual_size == 12, "stereo image section permissions and extents")?;
    let mut names = CHANNEL_EXPORTS.to_vec();
    names.extend(MARKERS);
    names.push(XDATA);
    let anchors = map_symbols(map, &pe, resources.len(), &names, OBJECT_NAME)?;
    let exports = pe.exports(&CHANNEL_EXPORTS, true)?;
    for name in CHANNEL_EXPORTS.into_iter().chain(MARKERS) {
        let rva = add(text.rva, symbol(name)?.value as u32)?;
        require(anchors[name].section == 0 && anchors[name].rva == rva, "stereo linked map/object offset")?;
        if CHANNEL_EXPORTS.contains(&name) {
            require(exports.iter().any(|(export, target)| export == name && *target == rva), "stereo linked export/object offset")?;
        }
    }
    let resources = linked_resources(&pe, object, sections[3].raw as u32, &resources, &anchors)?;
    let (export_rva, export_bytes) = pe.directories[0];
    require(resources[0].rva == rdata.rva && add(resources[1].rva, resources[1].bytes)? == export_rva,
        "stereo linked resource and export extents")?;
    let unwind_rva = anchors[XDATA].rva;
    let export_end = add(export_rva, export_bytes)?;
    require(anchors[XDATA].section == 1 && unwind_rva == (add(export_end, 3)? & !3)
        && add(unwind_rva, 8)? == add(rdata.rva, rdata.virtual_size)?, "stereo linked unwind placement")?;
    require(pe.bytes_at(export_end, unwind_rva - export_end)?.iter().all(|byte| *byte == 0), "stereo linked unwind padding")?;
    require(pe.bytes_at(unwind_rva, 8)? == coff.raw_section(2)?, "stereo linked unwind bytes")?;
    let process_range = (anchors[PROC].rva, add(text.rva, text.virtual_size)?);
    require(pe.directories[3] == (pdata.rva, 12), "stereo linked exception directory placement")?;
    check_runtime_function(pe.bytes_at(pdata.rva, 12)?, process_range.0, process_range.1, unwind_rva)?;
    require(crate::public_image::verify_channels(image)? == 200, "stereo image stack frame")?;
    let sites = linked_sites(&pe, text.rva, bytes, &read_sites, &resources)?;
    Ok(LinkedFrame { exports, resources, sites, process_range, unwind_rva })
}

#[test]
#[ignore = "Requires the reviewed C228 object and a fresh bounded C229 link/admission plan"]
fn admits_reproducible_native_stereo_table_image() {
    let input = PathBuf::from(env::var_os("C229_OBJECT").expect("held C228 object"));
    let root = PathBuf::from(env::var_os("C229_LINK_OUT").expect("exclusive link root"));
    assert!(input.is_absolute() && root.is_absolute());
    let object = fs::read(&input).unwrap();
    assert_eq!(sha256(&object), OBJECT_SHA);
    let linker = artifact::tool("lld-link");
    fs::create_dir(&root).unwrap();
    for label in ["link-01", "link-02"] {
        let out = root.join(label);
        fs::create_dir(&out).unwrap();
        let mut command = Command::new(&linker);
        command.current_dir(&out).args(["/dll", "/noentry", "/nodefaultlib", "/machine:x64", "/timestamp:0",
            "/nxcompat", "/dynamicbase", "/opt:noref", "/map:stereo-public.map", "/out:stereo-public.dll"]);
        command.args(CHANNEL_EXPORTS.map(|name| format!("/export:{name}"))).arg(&input);
        fs::write(out.join("link-command.txt"), format!("{command:?}\n")).unwrap();
        let result = command.output().unwrap();
        fs::write(out.join("link.stdout"), &result.stdout).unwrap();
        fs::write(out.join("link.stderr"), &result.stderr).unwrap();
        assert!(result.status.success());
    }
    for name in PAYLOAD {
        assert_eq!(fs::read(root.join("link-01").join(name)).unwrap(), fs::read(root.join("link-02").join(name)).unwrap());
    }
    let image = fs::read(root.join("link-01").join(PAYLOAD[0])).unwrap();
    let map = fs::read_to_string(root.join("link-01").join(PAYLOAD[2])).unwrap();
    let facts = admit(&object, &image, &map).unwrap();
    assert_eq!(facts.exports.len(), 6);
    assert_eq!(facts.process_range.1 - facts.process_range.0, 2851 - 953);
    assert_eq!(facts.sites.len(), 2);
    let pe = Pe::parse(&image, 1).unwrap();
    let text = pe.sections[0].raw as usize;
    let optional = u32le(&image, 0x3c).unwrap() as usize + 24;
    let export_directory = pe.bytes_at(pe.directories[0].0, 40).unwrap();
    let eat_rva = u32le(export_directory, 28).unwrap();
    let eat = pe.locate(eat_rva, 24).unwrap().1 as usize;
    let process_entry = (0..6).map(|index| eat + 4 * index)
        .find(|at| u32le(&image, *at).unwrap() == facts.process_range.0).unwrap();
    assert_eq!(u16le(pe.bytes_at(facts.unwind_rva, 8).unwrap(), 6).unwrap() * 8, 200);
    let unwind = pe.locate(facts.unwind_rva, 8).unwrap().1 as usize;
    let first_table = facts.resources[0].file_offset as usize;
    for (label, at, change, reason) in [
        ("changed-export", process_entry, 1, "stereo linked export/object offset"),
        ("wrong-table-target", text + 2358, 4, "linked REL32 target/resource ID mismatch"),
        ("table-write-permission", optional + 240 + 40 + 39, 0x80, "stereo image section permissions and extents"),
        ("changed-table-word", first_table + 3, 0x80, "linked resource raw words"),
        ("changed-state-reload", text + 2774 + 4, 8, "linked instruction/descriptor changed outside REL32"),
        ("changed-unwind", unwind + 6, 1, "stereo linked unwind bytes"),
        ("changed-runtime-end", pe.sections[2].raw as usize + 4, 1, "public linked runtime function range"),
    ] {
        let mut changed = image.clone();
        changed[at] ^= change;
        fs::write(root.join(format!("{label}.dll")), &changed).unwrap();
        let error = admit(&object, &changed, &map).unwrap_err();
        assert!(error.contains(reason), "{label}: {error}");
        println!("{label}: {error}");
    }
    let foreign = map.replace(OBJECT_NAME, "foreign.obj");
    assert_ne!(foreign, map);
    fs::write(root.join("foreign.map"), &foreign).unwrap();
    assert!(admit(&object, &image, &foreign).unwrap_err().contains("map exact object/symbol anchor"));
    fs::write(root.join("linked-facts.txt"), format!("sha256={}\n{facts:#?}\n", sha256(&image))).unwrap();
}
