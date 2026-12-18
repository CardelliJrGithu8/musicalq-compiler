use musicalqcompiler::{
    emit_llvm_completion_legacy, emit_llvm_completion_legacy_events,
    public::{self, Layout, Storage},
    LANGUAGE_REVISION,
};
use std::{env, fs::OpenOptions, io::Write, path::Path};

const PROFILES: [(&str, &str, (u32, u32, u32)); 3] = [
    (
        "incoming",
        include_str!("../docs/development/C035/fixtures/incoming.aud"),
        (44, 20, 28),
    ),
    (
        "computed",
        include_str!("../docs/development/C035/fixtures/computed.aud"),
        (44, 20, 28),
    ),
    (
        "latched",
        include_str!("../docs/development/C035/fixtures/latched.aud"),
        (48, 24, 32),
    ),
];

fn retain(path: &Path, bytes: impl AsRef<[u8]>) {
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .unwrap();
    file.write_all(bytes.as_ref()).unwrap();
    file.sync_all().unwrap();
}

#[test]
fn canonical_completion_preserves_the_two_control_legacy_layout() {
    let destination = env::var_os("C197_EMISSION_OUT");
    let destination = destination.as_deref().map(Path::new);
    if let Some(destination) = destination {
        assert!(destination.is_absolute());
        std::fs::create_dir(destination).unwrap();
        retain(
            &destination.join("language-revision.txt"),
            LANGUAGE_REVISION,
        );
    }

    for (profile, source, (bytes, parameters, report)) in PROFILES {
        let program = musicalqlang::compile(source, None).unwrap();
        let plan = public::lower_with_storage(&program, Storage::Legacy).unwrap();
        let layout = Layout::new(&program, &plan).unwrap();
        assert_eq!(
            (
                layout.state_bytes,
                layout.parameter_offset,
                layout.completion_offset(&plan)
            ),
            (bytes, parameters, Some(report)),
            "{profile}"
        );
        let ordinary = emit_llvm_completion_legacy(&program).unwrap();
        let events = emit_llvm_completion_legacy_events(&program).unwrap();
        if let Some(destination) = destination {
            retain(&destination.join(format!("{profile}.aud")), source);
            retain(
                &destination.join(format!("{profile}.program.txt")),
                program.dump(),
            );
            retain(
                &destination.join(format!("{profile}.plan-layout.txt")),
                format!("{}\n{layout:#?}\n", plan.dump()),
            );
            retain(
                &destination.join(format!("{profile}.ordinary.ll")),
                ordinary,
            );
            retain(&destination.join(format!("{profile}.events.ll")), events);
        }
    }
}
