//! Build the private planar object without loading or linking a DSP image.
use super::super::{encode_body, encode_tables, encode_tables_with_events, Body};
use crate::public::{self, Layout};
use musicalqlang::table_resource::sha256;
use std::{env, fs, path::PathBuf};

const SOURCE: &str = include_str!("../../docs/development/C227/stereo_frame.aud");
const MONO: &str = include_str!("../../docs/development/C209/public_tables.aud");

#[test]
fn ordinary_planar_table_object_wraps_the_admitted_frame() {
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let plan = public::lower(&program).unwrap();
    let layout = Layout::new(&program, &plan).unwrap();
    let artifact = encode_body(&plan, &layout, false, Body::Tables, true).unwrap();
    assert_eq!(artifact.functions.iter().map(|function| function.name).collect::<Vec<_>>(), public::CHANNEL_EXPORTS);
    let process = &artifact.functions[5];
    assert_eq!((process.stack_bytes, artifact.stack_bytes), (200, 200));
    assert_eq!(process.end as usize, artifact.bytes.len());
    assert!(process.epilog_start.unwrap() > process.start);
    let ssa = Layout::new_ssa(&program, &plan).unwrap();
    assert!(encode_body(&plan, &ssa, false, Body::Tables, true).is_err());
    assert!(encode_tables(&plan, &layout).is_err());
    assert!(encode_tables_with_events(&plan, &layout).is_err());

    let mono = musicalqlang::compile(MONO, None).unwrap();
    let mono_plan = public::lower(&mono).unwrap();
    let mono_layout = Layout::new(&mono, &mono_plan).unwrap();
    let ordinary = encode_tables(&mono_plan, &mono_layout).unwrap();
    let events = encode_tables_with_events(&mono_plan, &mono_layout).unwrap();
    assert_eq!(sha256(&ordinary.object), "f5a82d503112a4e71e8e9f4ef701f76340fad84fce42b5f68bae7d624bc83c00");
    assert_eq!(sha256(&events.object), "f07bd27857e1577315f4eca99dfe8fe09fe5da0310681146f379dd7cc007aab9");

    if let Some(out) = env::var_os("C228_CONSTRUCTION_OUT").map(PathBuf::from) {
        assert!(out.is_absolute());
        fs::create_dir(&out).unwrap();
        fs::write(out.join("stereo-public.obj"), artifact.object).unwrap();
        fs::write(out.join("stereo-public.s"), artifact.assembly).unwrap();
        fs::write(out.join("stereo-public-text.bin"), artifact.bytes).unwrap();
        fs::write(out.join("layout.txt"), format!("{layout:#?}\n{:#?}\n", artifact.functions)).unwrap();
    }
}
