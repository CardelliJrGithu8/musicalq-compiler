use std::{fs, path::Path};

use musicalqcompiler::{plan::Plan, public::Layout, table_audit::audit_public_completion_table_linked};

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 4);
    assert!(args[1] == "ordinary" || args[1] == "events");
    assert_eq!(musicalqcompiler::LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    let directory = Path::new(&args[2]);
    let program = musicalqlang::compile(include_str!("lerp_cycle.aud"), None).unwrap();
    let plan = Plan::lower(&program).unwrap();
    let layout = Layout::new(&program, &plan).unwrap();
    let object = fs::read(directory.join("public-completion-tables.obj")).unwrap();
    let map = fs::read_to_string(directory.join("effect.map")).unwrap();
    let image = fs::read(&args[3]).unwrap();
    match audit_public_completion_table_linked(&plan, &layout, args[1] == "events", &object, &image, &map) {
        Ok(facts) => println!("{facts:#?}"),
        Err(error) => { eprintln!("{error}"); std::process::exit(1); }
    }
}
