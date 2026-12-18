use std::{fs, path::Path};

use musicalqcompiler::{
    emit_llvm_completion_legacy_fixed_delay_effect, emit_llvm_completion_legacy_table_effect,
    emit_llvm_completion_ring_delay_effect, module::descriptor, plan::{DelayPolicy, Plan}, public::{self, Layout, Storage},
};
use musicalqlang::ir::{Program, Type};

const SOURCE: &str = include_str!("ring-effect.aud");

fn reference_identity(program: &Program) -> u32 {
    // Extend the pinned ordinary-ring fingerprint with the documented
    // completion field in language ABI order, after the delay fields.
    let mut input = program.name.as_bytes().to_vec();
    input.extend([u8::from(program.has_input()), 0]);
    for state in &program.states {
        input.extend(state.name.as_bytes());
        input.push(match state.initial.ty() { Type::F32 => 1, Type::I32 => 2, Type::Bool => 3 });
    }
    input.push(0xff);
    for parameter in &program.params {
        input.extend(parameter.name.as_bytes());
        input.push(0);
    }
    input.push(0xfe);
    for delay in &program.delays {
        input.extend(delay.name.as_bytes());
        input.push(4);
        input.extend(delay.capacity.to_le_bytes());
    }
    if program.completion.is_some() {
        input.extend([0xfd, 1]);
    }
    let hash = input.iter().fold(0x811c9dc5u32, |hash, b| (hash ^ u32::from(*b)).wrapping_mul(0x01000193));
    (1 << 20) | ((hash ^ (hash >> 20)) & 0xfffff)
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let histogram = musicalqlang::compile(SOURCE, None).unwrap();
    let (plan, layout) = Layout::for_ring_delay_completion(&histogram).unwrap();
    assert_eq!(layout.storage, Storage::Ssa);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (100, 24, Some(84)));
    assert_eq!((layout.header_words(), layout.context_words(&plan), layout.report_offset(&plan)), (5, 7, Some(12)));
    assert_eq!(histogram.state_bytes(), layout.state_bytes as usize);
    assert_eq!(histogram.ring_word(2) * 4, layout.completion_offset(&plan).unwrap() as usize);
    layout.verify_program(&histogram, &plan).unwrap();
    let mut plain = histogram.clone();
    plain.completion = None;
    assert_eq!(musicalqlang::backend::module_identity(&plain).unwrap(), reference_identity(&plain));
    let tag = reference_identity(&histogram);
    fs::write(out.join("identity.txt"), format!("expected={tag:08x} emitted={:08x}\n", layout.fingerprint)).unwrap();
    assert_eq!(layout.fingerprint, tag, "ring and completion fields must follow the pinned language ABI order");

    let changed = musicalqlang::compile(&SOURCE.replace("tap(history, distance)", "tap(history, distance + 0.5)"), None).unwrap();
    let (changed_plan, changed_layout) = Layout::for_ring_delay_completion(&changed).unwrap();
    assert_eq!(changed_layout.fingerprint, layout.fingerprint);
    assert!(layout.verify_program(&changed, &plan).unwrap_err().contains("certificate differs"));
    assert!(layout.verify_program(&histogram, &changed_plan).unwrap_err().contains("certificate"));
    assert!(Plan::lower_with_delays(&histogram, DelayPolicy::RingAlways).unwrap_err().contains("delay"));
    assert!(public::emit_llvm(&plan, &layout).unwrap_err().contains("completion"));
    assert!(public::emit_llvm_with_events(&plan, &layout).unwrap_err().contains("completion"));
    let plain_plan = Plan::lower_with_delays(&plain, DelayPolicy::RingAlways).unwrap();
    let plain_layout = Layout::new_ssa(&plain, &plain_plan).unwrap();
    assert_ne!(plain_layout.fingerprint, layout.fingerprint);
    let fixed = musicalqlang::compile(include_str!("delay-effect.aud"), None).unwrap();
    let tables = musicalqlang::compile(include_str!("table_effect.aud"), None).unwrap();
    fs::write(out.join("processor.descriptor"), descriptor(&plan).unwrap()).unwrap();
    fs::write(out.join("layout.txt"), format!("{} {} {} {}\n", layout.state_bytes, layout.parameter_offset,
               layout.completion_offset(&plan).unwrap(), layout.fingerprint)).unwrap();
    for (events, mode) in [(false, "ordinary"), (true, "events")] {
        let ir = emit_llvm_completion_ring_delay_effect(&histogram, events).unwrap();
        let capture = ir.find("store volatile i32 %completion_flags").unwrap();
        let state_commit = ir.find("  %commit_dst0 =").unwrap();
        let first_ring = ir.find("  %ring_head_ptr0 =").unwrap();
        assert!(capture < state_commit && state_commit < first_ring);
        assert!(ir.contains("%completion_src3 = getelementptr i8, ptr %context, i64 24"));
        assert!(ir.contains("%completion_dst3 = getelementptr i8, ptr %state, i64 96"));
        assert!(ir.contains("%ring_head_ptr0 = getelementptr i8, ptr %parameters, i64 12"));
        assert!(ir.contains("%ring_head_ptr1 = getelementptr i8, ptr %parameters, i64 16"));
        assert!(ir.contains("%ring_base0 = getelementptr i8, ptr %parameters, i64 20"));
        assert!(ir.contains("%ring_base1 = getelementptr i8, ptr %parameters, i64 32"));
        assert!(ir.contains("%size_valid = icmp eq i32 %state_bytes, 100"));
        assert_eq!(ir.matches("%completion_dst3 = getelementptr").count(), if events { 2 } else { 1 });
        fs::write(out.join(format!("{mode}.ll")), ir).unwrap();
        fs::write(out.join(format!("fixed-{mode}.ll")), emit_llvm_completion_legacy_fixed_delay_effect(&fixed, events).unwrap()).unwrap();
        fs::write(out.join(format!("table-{mode}.ll")), emit_llvm_completion_legacy_table_effect(&tables, events).unwrap()).unwrap();
    }
}
