use musicalqcompiler::{module::descriptor, public::Layout, table_audit::audit_public_planar_completion_table_ring_linked};
use std::{fs, path::Path};

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 5);
    let events = match args[1].to_str() {
        Some("ordinary") => false,
        Some("events") => true,
        _ => panic!("unknown process mode"),
    };
    let directory = Path::new(&args[2]);
    let source = fs::read_to_string(directory.join("fixture.aud")).unwrap();
    let program = musicalqlang::compile(&source, None).unwrap();
    let (plan, layout) = Layout::for_native_planar_table_ring_completion(&program).unwrap();
    assert_eq!(descriptor(&plan).unwrap(), fs::read(directory.join("fixture.descriptor")).unwrap());
    let object = fs::read(directory.join("public-planar-completion-table-rings.obj")).unwrap();
    let image = fs::read(&args[3]).unwrap();
    let map = fs::read_to_string(&args[4]).unwrap();
    match audit_public_planar_completion_table_ring_linked(&plan, &layout, events, &object, &image, &map) {
        Ok(facts) => {
            assert_eq!(facts.event_unwind.is_some(), events);
            println!("table fixups\t{}", facts.sites.len());
            println!("layout fingerprint\t{}", layout.fingerprint);
            println!("{facts:#?}");
        }
        Err(reason) => {
            eprintln!("{reason}");
            std::process::exit(1);
        }
    }
}
