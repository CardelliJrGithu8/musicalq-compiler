use std::{fs, path::Path};

use musicalqcompiler::{
    emit_llvm_completion_legacy_table_effect, emit_native_completion_legacy,
    emit_native_completion_legacy_effect, emit_native_completion_legacy_events,
    native_public::{self, PublicEncoding},
    plan::Plan,
    public::{Layout, EVENT_EXPORTS, EXPORTS},
};

const TABLE: &str = include_str!("table_effect.aud");
const MONO: &str = include_str!("mono_effect.aud");
const GENERATOR: &str = include_str!("incoming.aud");

fn save(directory: &Path, prefix: &str, encoding: &PublicEncoding) {
    fs::write(directory.join(format!("{prefix}.coff")), &encoding.object).unwrap();
    fs::write(directory.join(format!("{prefix}.text")), &encoding.bytes).unwrap();
    fs::write(directory.join(format!("{prefix}.s")), &encoding.assembly).unwrap();
}

fn compiled(text: &str) -> musicalqlang::ir::Program {
    musicalqlang::compile(text, None).unwrap()
}

fn emit(directory: &Path) {
    let effect = compiled(TABLE);
    let mono = compiled(MONO);
    let generator = compiled(GENERATOR);
    let mut ordinary_table = effect.clone();
    ordinary_table.completion = None;
    let ordinary_plan = Plan::lower(&ordinary_table).unwrap();
    let ordinary_layout = Layout::new(&ordinary_table, &ordinary_plan).unwrap();
    for events in [false, true] {
        let mode = if events { "events" } else { "ordinary" };
        let native_generator = if events { emit_native_completion_legacy_events(&generator) }
            else { emit_native_completion_legacy(&generator) }.unwrap();
        let mut simple = (if events { EVENT_EXPORTS.as_slice() } else { EXPORTS.as_slice() }).to_vec();
        let plain = if events { native_public::encode_tables_with_events(&ordinary_plan, &ordinary_layout) }
            else { native_public::encode_tables(&ordinary_plan, &ordinary_layout) }.unwrap();
        assert_eq!(plain.functions.iter().map(|entry| entry.name).collect::<Vec<_>>(), simple);
        simple.extend(["aud_completion_info_v1", "aud_completion_read_v1"]);
        assert_eq!(native_generator.functions.iter().map(|entry| entry.name).collect::<Vec<_>>(), simple);
        save(directory, &format!("plain-table-{mode}"), &plain);
        save(directory, &format!("generator-{mode}"), &native_generator);
        save(directory, &format!("mono-{mode}"), &emit_native_completion_legacy_effect(&mono, events).unwrap());
        fs::write(directory.join(format!("table-llvm-{mode}.ll")),
                  emit_llvm_completion_legacy_table_effect(&effect, events).unwrap()).unwrap();
        #[cfg(native_table_completion)]
        candidate(directory, mode, events, simple, &effect, &mono, &generator, &ordinary_table);
    }
}

#[cfg(native_table_completion)]
fn candidate(directory: &Path, mode: &str, events: bool, exports: Vec<&str>, effect: &musicalqlang::ir::Program,
    mono: &musicalqlang::ir::Program, generator: &musicalqlang::ir::Program, report_free: &musicalqlang::ir::Program) {
    use musicalqcompiler::{emit_native_completion_legacy_table_effect as emit, table_audit};
    let code = emit(effect, events).unwrap();
    let again = emit(effect, events).unwrap();
    assert_eq!(code.object, again.object);
    assert_eq!(code.bytes, again.bytes);
    assert_eq!(code.assembly, again.assembly);
    assert_eq!(code.functions.iter().map(|entry| entry.name).collect::<Vec<_>>(), exports);
    let plan = Plan::lower(effect).unwrap();
    let layout = Layout::new(effect, &plan).unwrap();
    let facts = table_audit::audit_public_completion_table_object(&plan, &layout, events, &code.object).unwrap();
    assert_eq!(facts.resources.iter().map(|table| table.word_count).collect::<Vec<_>>(), [4, 3]);
    assert_eq!(facts.sites.len(), if events { 4 } else { 2 });
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (48, 24, Some(32)));
    assert!(code.stack_bytes < 4096);
    assert!(emit(mono, events).err().unwrap().contains("immutable tables"));
    assert!(emit(generator, events).err().unwrap().contains("mono input/output"));
    assert!(emit(report_free, events).err().unwrap().contains("completion declaration"));
    assert!(emit_native_completion_legacy_effect(effect, events).err().unwrap().contains("table-free"));
    save(directory, &format!("table-{mode}"), &code);
    fs::write(directory.join(format!("table-{mode}.facts")), format!("{facts:#?}\n")).unwrap();

    let extended = TABLE.replace("state n: i32 = -3;", "state n: i32 = -3; state gate: bool = true;")
        .replace("table_read_wrap(steps, n)", "table_lerp_wrap(steps, n, x) + table_cycle(tails, x)")
        .replace("completion cell > 0.5,", "gate <- !gate; completion cell > 0.5 && gate,");
    let extended = compiled(&extended);
    let extended_plan = Plan::lower(&extended).unwrap();
    let extended_layout = Layout::new(&extended, &extended_plan).unwrap();
    let new_ops = emit(&extended, events).unwrap();
    let extended_facts = table_audit::audit_public_completion_table_object(
        &extended_plan, &extended_layout, events, &new_ops.object).unwrap();
    assert_eq!(extended_facts.sites.len(), if events { 6 } else { 3 });
    save(directory, &format!("lerp-cycle-{mode}"), &new_ops);
    fs::write(directory.join(format!("lerp-cycle-{mode}.facts")), format!("{extended_facts:#?}\n")).unwrap();
}

#[cfg(native_table_completion)]
fn audit(action: &str, events: bool, directory: &Path, object: &Path, image: Option<&Path>, layout: &Layout, plan: &Plan) {
    use musicalqcompiler::table_audit::{audit_public_completion_table_linked, audit_public_completion_table_object};
    let code = fs::read(object).unwrap();
    let outcome = if action == "object" {
        audit_public_completion_table_object(plan, layout, events, &code).map(|facts| format!("{facts:#?}"))
    } else {
        assert_eq!(action, "linked");
        let binary = fs::read(image.unwrap()).unwrap();
        let mapping = fs::read_to_string(directory.join("effect.map")).unwrap();
        audit_public_completion_table_linked(plan, layout, events, &code, &binary, &mapping)
            .map(|facts| format!("{facts:#?}"))
    };
    match outcome {
        Ok(facts) => println!("{facts}"),
        Err(error) => { eprintln!("{error}"); std::process::exit(1); }
    }
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(musicalqcompiler::LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
    if args.len() == 3 && args[1] == "emit" {
        emit(Path::new(&args[2]));
        return;
    }
    #[cfg(native_table_completion)]
    {
        assert!(args.len() == 5 || args.len() == 6);
        assert!(args[2] == "ordinary" || args[2] == "events");
        let program = compiled(TABLE);
        let plan = Plan::lower(&program).unwrap();
        let layout = Layout::new(&program, &plan).unwrap();
        audit(&args[1], args[2] == "events", Path::new(&args[3]), Path::new(&args[4]),
              args.get(5).map(|value| Path::new(value)), &layout, &plan);
        return;
    }
    #[cfg(not(native_table_completion))]
    panic!("invalid probe command");
}
