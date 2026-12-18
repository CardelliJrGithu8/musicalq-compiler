use musicalqcompiler::{artifact::Backend, module, public::{self, Layout, Storage}, LANGUAGE_REVISION};
use musicalqlang::table_resource::sha256;
use std::{fs, path::PathBuf};

const SOURCE: &str = include_str!("../docs/development/C123/fixtures/public_child_delay_01.aud");

#[test]
fn construct_public_llvm_fixed_delay_at_o0_and_o3() {
    assert_eq!(LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    assert_eq!(sha256(SOURCE.as_bytes()), "a9714b455f4d5a7893bc2355f0f7d1a707fb30aec33d5e43f87512fa572aecbe");
    let program = musicalqlang::compile(SOURCE, Some("Parent")).unwrap();
    let plan = public::lower_with_storage(&program, Storage::Legacy).unwrap();
    assert_eq!(sha256(plan.dump().as_bytes()), "b006ebf135313b0b94fb850a7218d2120cad514fff9c6bcf3ca1b729f3d8caa7");
    assert_eq!(sha256(&module::descriptor(&plan).unwrap()), "c29d0dc1313c81c2c2f687f91b2c174fea9277a03d6bb43b0b274d655e48a5d2");
    let layout = Layout::new(&program, &plan).unwrap();
    assert_eq!((layout.state_bytes, layout.parameter_offset), (44, 40));
    let ir = public::emit_llvm(&plan, &layout).unwrap();
    let Some(out) = std::env::var_os("MUSICALQ_C310_OUT").map(PathBuf::from) else { return; };
    assert!(out.is_absolute());
    fs::create_dir(&out).unwrap();
    for opt in [0, 3] {
        let folder = out.join(format!("O{opt}"));
        public::build_with_options(&program, Backend::Llvm, &folder, opt, false, Storage::Legacy).unwrap();
        assert_eq!(fs::read(folder.join("public-llvm.ll")).unwrap(), ir.as_bytes());
    }
}
