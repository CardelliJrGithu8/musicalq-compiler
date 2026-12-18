use musicalqcompiler::{emit_native_completion_table_ring_effect, module, public::{Layout, Storage}, table_audit};
use musicalqlang::table_resource::sha256;
use std::{fs, path::Path};

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let program = musicalqlang::compile(include_str!("mono-table-ring.aud"), None).unwrap();
    let (plan, layout) = Layout::for_native_table_ring_completion_effect(&program).unwrap();
    let (peer, ssa) = Layout::for_table_ring_completion_effect(&program).unwrap();
    assert_eq!(layout.storage, Storage::Legacy);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (88, 24, Some(72)));
    assert_eq!(layout.fingerprint, 1836583);
    assert_eq!(layout.fingerprint, ssa.fingerprint);
    assert_eq!(module::descriptor(&plan).unwrap(), module::descriptor(&peer).unwrap());
    assert!(layout.exact_size());
    layout.verify_program(&program, &plan).unwrap();
    if args[0] != "emit" {
        let events = args[1] == "events";
        assert!(events || args[1] == "ordinary");
        let object = fs::read(&args[2]).unwrap();
        let status = match args[0].to_str().unwrap() {
            "audit-object" if args.len() == 3 => {
                table_audit::audit_public_completion_table_ring_object(&plan, &layout, events, &object).map(|_| ())
            }
            "audit-linked" if args.len() == 5 => {
                let image = fs::read(&args[3]).unwrap();
                let map = fs::read_to_string(&args[4]).unwrap();
                table_audit::audit_public_completion_table_ring_linked(&plan, &layout, events, &object, &image, &map).map(|_| ())
            }
            _ => panic!("invalid probe invocation"),
        };
        if let Err(error) = status {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    for (events, mode) in [(false, "ordinary"), (true, "events")] {
        let object = emit_native_completion_table_ring_effect(&program, events).unwrap();
        let facts = table_audit::audit_public_completion_table_ring_object(&plan, &layout, events, &object.object).unwrap();
        assert_eq!(facts.events.is_some(), events);
        assert!(table_audit::audit_public_completion_table_object(&plan, &layout, events, &object.object).is_err());
        assert!(musicalqcompiler::emit_native_completion_ring_delay_effect(&program, events).is_err());
        assert!(musicalqcompiler::emit_native_completion_legacy_table_effect(&program, events).is_err());
        let case = out.join(mode);
        fs::create_dir(&case).unwrap();
        fs::write(case.join("public-completion-table-rings.obj"), &object.object).unwrap();
        fs::write(case.join("body.s"), &object.assembly).unwrap();
        fs::write(case.join("body.bin"), &object.bytes).unwrap();
        let hashes = format!("{} {}\n", object.stack_bytes, sha256(&object.object));
        fs::write(case.join("result.txt"), hashes).unwrap();
    }
}
