use musicalqcompiler::{module::descriptor, public::Layout, table_audit::audit_public_planar_completion_table_linked};
use std::{fs, path::Path};

fn main() {
    let arguments: Vec<_> = std::env::args_os().collect();
    assert_eq!(arguments.len(), 5, "mode, fixture directory, image and map required");
    let events = match arguments[1].to_str() {
        Some("ordinary") => false,
        Some("events") => true,
        _ => panic!("unknown process mode"),
    };
    let directory = Path::new(&arguments[2]);
    let source = fs::read_to_string(directory.join("fixture.aud")).unwrap();
    let program = musicalqlang::compile(&source, None).unwrap();
    let (plan, layout) = Layout::for_native_planar_table_completion(&program).unwrap();
    assert_eq!(descriptor(&plan).unwrap(), fs::read(directory.join("fixture.descriptor")).unwrap());
    let object = fs::read(directory.join("public-planar-completion-tables.obj")).unwrap();
    let image = fs::read(&arguments[3]).unwrap();
    let map = fs::read_to_string(&arguments[4]).unwrap();
    match audit_public_planar_completion_table_linked(&plan, &layout, events, &object, &image, &map) {
        Ok(report) => {
            assert_eq!(report.event_unwind.is_some(), events);
            println!("table fixups\t{}", report.sites.len());
            println!("layout fingerprint\t{}", layout.fingerprint);
            println!("{report:#?}");
        }
        Err(reason) => {
            eprintln!("{reason}");
            std::process::exit(1);
        }
    }
}
