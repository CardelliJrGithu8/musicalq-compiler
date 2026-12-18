use super::*;

const SOURCE: &str = include_str!("../../docs/development/C238/mixed.aud");
const EVENT_QUERY: &str = "\ndefine i32 @aud_query_events";
const ORDINARY_QUERY: &str = "\ndefine i32 @aud_query";

#[test]
fn callback_fp_ir_only_moves_mode_transitions() {
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let plan = lower(&program).unwrap();
    let layout = Layout::new_ssa(&program, &plan).unwrap();
    let baseline = emit_llvm_events_inner(&plan, &layout, LlvmOptions::default(), true).unwrap();
    let candidate = emit_llvm_callback_fp_events(&plan, &layout).unwrap();
    let (ordinary, events) = baseline.split_once(EVENT_QUERY).unwrap();
    let (candidate_bodies, candidate_events) = candidate.split_once(EVENT_QUERY).unwrap();
    let body_label = format!("\ndefine internal void @{}", llvm::CALLBACK_FP_BODY);
    let helper = candidate_bodies.strip_prefix(ordinary).unwrap().strip_prefix(&body_label).unwrap();
    let legacy = ordinary.split_once("\ndefine internal void @mq_public_body_v1").unwrap()
        .1.split_once(ORDINARY_QUERY).unwrap().0;

    let mut setup = String::new();
    llvm::install_block_fp(&mut setup, layout.saved_mode_offset(&plan));
    let old_finish = format!("label %loop, label %restore\nrestore:\n{}  br label %done\ndone:", llvm::RESTORE_BLOCK_FP);
    assert_eq!(helper, legacy.replacen(&setup, "", 1).replacen(&old_finish, "label %loop, label %done\ndone:", 1));
    assert!(!helper.contains("mxcsr"));
    assert_eq!(candidate_events,
        events.replacen("\nexecute:\n", &format!("\nexecute:\n{setup}"), 1)
            .replacen("@mq_public_body_v1(", &format!("@{}(", llvm::CALLBACK_FP_BODY), 1)
            .replacen("\nfinish_copy:\n", &format!("\nfinish_copy:\n{}", llvm::RESTORE_BLOCK_FP), 1));
}

#[test]
fn callback_fp_refuses_unrelated_table_and_storage_shapes() {
    let mono = include_str!("../../docs/development/C209/public_tables.aud");
    let plain = "processor Plain { input a: sample; input b: sample; output x: sample; output y: sample;
        process { x = a; y = b; } }";
    for (source, reason) in [
        (mono, CallbackFpReason::StereoRequired),
        (plain, CallbackFpReason::ImmutableTablesRequired),
    ] {
        let program = musicalqlang::compile(source, None).unwrap();
        let plan = lower(&program).unwrap();
        let layout = Layout::new_ssa(&program, &plan).unwrap();
        let refusal = emit_llvm_callback_fp_events(&plan, &layout).unwrap_err();
        assert_eq!(refusal.reason, reason);
        assert_eq!(refusal.message, "callback-scoped FP requires the LLVM SSA stereo table event profile without rings");
        if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
            assert_eq!(inspect_callback_fp(&program).outcome, Err(refusal));
        }
    }
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let plan = lower(&program).unwrap();
    let layout = Layout::new(&program, &plan).unwrap();
    assert!(emit_llvm_callback_fp_events(&plan, &layout).is_err());
}
