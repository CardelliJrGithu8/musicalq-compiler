use musicalqcompiler::{artifact::Backend, module, native_public, public::{self, Layout, Storage}, LANGUAGE_REVISION};
use musicalqlang::table_resource::sha256;
use std::{fs, path::PathBuf};

const SOURCE: &str = include_str!("../docs/development/C123/fixtures/public_child_delay_01.aud");
const ORDINARY: [&str; 6] = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process"];
const EVENTS: [&str; 2] = ["aud_query_events", "aud_process_events"];

#[test]
fn construct_legacy_public_fixed_delay_events() {
    assert_eq!(LANGUAGE_REVISION, "a3fe0e663b1cfe65f6a08a13e85e5cdb524f70a8");
    let program = musicalqlang::compile(SOURCE, Some("Parent")).unwrap();
    let plan = public::lower_with_storage(&program, Storage::Legacy).unwrap();
    assert_eq!(sha256(plan.dump().as_bytes()), "b006ebf135313b0b94fb850a7218d2120cad514fff9c6bcf3ca1b729f3d8caa7");
    assert_eq!(sha256(&module::descriptor(&plan).unwrap()), "c29d0dc1313c81c2c2f687f91b2c174fea9277a03d6bb43b0b274d655e48a5d2");
    let layout = Layout::new(&program, &plan).unwrap();
    assert_eq!((layout.state_bytes, layout.parameter_offset), (44, 40));

    let native_plain = native_public::encode(&plan, &layout).unwrap();
    let native_events = native_public::encode_with_events(&plan, &layout).unwrap();
    let names: Vec<_> = native_events.functions.iter().map(|item| item.name).collect();
    assert_eq!(names, [ORDINARY.as_slice(), EVENTS.as_slice()].concat());
    for (before, after) in native_plain.functions.iter().zip(&native_events.functions) {
        assert_eq!((before.name, before.start, before.end, before.stack_bytes, before.prolog_bytes),
                   (after.name, after.start, after.end, after.stack_bytes, after.prolog_bytes));
    }
    assert!(native_events.bytes.starts_with(&native_plain.bytes));
    let ir = public::emit_llvm_with_events(&plan, &layout).unwrap();
    assert!(ir.starts_with(&public::emit_llvm(&plan, &layout).unwrap()));
    for name in ORDINARY.into_iter().chain(EVENTS) {
        assert_eq!(ir.matches(&format!("\ndefine i32 @{name}(")).count(), 1, "{name}");
    }

    let Some(out) = std::env::var_os("MUSICALQ_C312_OUT").map(PathBuf::from) else { return; };
    assert!(out.is_absolute());
    fs::create_dir(&out).unwrap();
    for (label, backend, opt) in [("native", Backend::Native, 3), ("llvm-o0", Backend::Llvm, 0), ("llvm-o3", Backend::Llvm, 3)] {
        let directory = out.join(label);
        public::build_with_events(&program, backend, &directory, opt).unwrap();
        if backend == Backend::Native {
            assert_eq!(fs::read(directory.join("public-native.obj")).unwrap(), native_events.object);
        } else {
            assert_eq!(fs::read(directory.join("public-llvm.ll")).unwrap(), ir.as_bytes());
        }
    }
}
