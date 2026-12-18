use musicalqcompiler::{emit_llvm_completion_legacy_table_generator, emit_native_completion_legacy_table_generator,
    module, plan::Plan, public::{Layout, Storage}, table_audit};
use musicalqlang::table_resource::sha256;
use std::{fs, path::Path};

fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let source = include_str!("generator-table.aud");
    let program = musicalqlang::compile(source, None).unwrap();
    let plan = Plan::lower(&program).unwrap();
    let layout = Layout::new(&program,&plan).unwrap();
    layout.verify_program(&program,&plan).unwrap();
    assert_eq!(layout.storage,Storage::Legacy);
    assert!(!layout.exact_size() && !plan.has_input && plan.channels.is_none() && plan.delays.is_empty());
    assert_eq!(program.states[0].name,"TableGenerator.index");
    assert_eq!(program.params[0].name,"TableGenerator.on_id");
    assert_eq!(program.params[1].name,"TableGenerator.off_id");
    assert_eq!((layout.state_bytes,layout.parameter_offset,layout.completion_offset(&plan),layout.fingerprint),
               (44,20,Some(28),12_331_285));
    let changed = musicalqlang::compile(&source.replace("0.25, -0.5", "0.75, -0.5"), None).unwrap();
    let changed_plan = Plan::lower(&changed).unwrap();
    assert_eq!(Layout::new(&changed,&changed_plan).unwrap().fingerprint,layout.fingerprint);
    assert!(layout.verify(&changed_plan).is_err());

    if args[0] != "emit" {
        let events = args[1] == "events";
        assert!(events || args[1] == "ordinary");
        let object = fs::read(&args[2]).unwrap();
        let status = match args[0].to_str().unwrap() {
            "audit-object" if args.len() == 3 => {
                table_audit::audit_public_generator_table_object(&plan,&layout,events,&object).map(|_| ())
            }
            "audit-linked" if args.len() == 5 => {
                let image = fs::read(&args[3]).unwrap();
                let map = fs::read_to_string(&args[4]).unwrap();
                table_audit::audit_public_generator_table_linked(&plan,&layout,events,&object,&image,&map).map(|_| ())
            }
            _ => panic!("invalid probe command"),
        };
        if let Err(error) = status {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }

    assert_eq!(args.len(),2);
    let out = Path::new(&args[1]);
    fs::write(out.join("effect.descriptor"),module::descriptor(&plan).unwrap()).unwrap();
    fs::write(out.join("layout.txt"),format!("44 20 28 {}\n",layout.fingerprint)).unwrap();
    for (events,mode) in [(false,"ordinary"),(true,"events")] {
        let native = emit_native_completion_legacy_table_generator(&program,events).unwrap();
        let decoded = table_audit::audit_public_generator_table_object(&plan,&layout,events,&native.object).unwrap();
        assert_eq!(decoded.events.is_some(),events);
        assert!(table_audit::audit_public_completion_table_object(&plan,&layout,events,&native.object).is_err());
        let llvm = emit_llvm_completion_legacy_table_generator(&program,events).unwrap();
        assert!(llvm.contains("@aud_table_0 = internal constant [3 x i32]"));
        assert!(!llvm.contains("%input_ptr = load") && !llvm.contains("%inputsegment ="));
        assert_eq!(llvm.contains("define i32 @aud_process_events("),events);
        fs::write(out.join(format!("{mode}.ll")),llvm).unwrap();

        let case = out.join(mode);
        fs::create_dir(&case).unwrap();
        fs::write(case.join("public-completion-tables.obj"),&native.object).unwrap();
        fs::write(case.join("body.s"),&native.assembly).unwrap();
        fs::write(case.join("body.bin"),&native.bytes).unwrap();
        fs::write(case.join("result.txt"),format!("{} {}\n",native.stack_bytes,sha256(&native.object))).unwrap();
    }
}
