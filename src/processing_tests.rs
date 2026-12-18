use super::*;
use std::ops::Range;

fn baseline() -> ProcessingAnalysis {
    let program = musicalqlang::compile(include_str!("../docs/development/C035/fixtures/computed.aud"), None).unwrap();
    analyze_llvm_completion_events(&program, ProcessingRequest { frames: 64, events: 64 }, "changed-ir.aud").unwrap()
}

#[test]
fn legacy_input_preflight_and_segment_address_are_required() {
    let source = include_str!("../docs/development/C123/fixtures/public_child_delay_01.aud");
    let program = musicalqlang::compile(source, Some("Parent")).unwrap();
    let analysis = analyze_llvm_legacy_events(&program, ProcessingRequest::default(), "fixed-delay.aud").unwrap();
    assert_eq!(analysis.status(), Status::Permitted, "{}", analysis.json());
    assert_eq!(analysis.layout().state_bytes, 44);
    assert_eq!(analysis.module_ir(), public::emit_llvm_with_events(analysis.plan(), analysis.layout()).unwrap());
    assert_eq!(analysis.fixed_ir_allocation_bytes(), analysis.layout().context_words(analysis.plan()) * 4 + 24);
    assert!(analysis.effects().iter().any(|effect| effect.kind == "constrained-fp"));
    for (name, from, to) in [
        ("INPUT_RANGE", "%innooverflow = icmp uge i64 %inend, %inputaddr", "%innooverflow = icmp uge i64 %inputaddr, %inputaddr"),
        ("AUDIO_ALIAS", "%buffersok = and i1 %both, %aliasok", "%buffersok = and i1 %both, true"),
        ("SPLIT_INPUT", "%inputsegment = getelementptr float, ptr %input, i64 %start64",
                        "%inputsegment = getelementptr float, ptr %input, i64 0"),
    ] {
        let changed = replace_event_once(analysis.module_ir(), from, to);
        let refusal = blocked(name, &analysis, &changed, Status::Unknown, "MQC-P0002");
        assert!(refusal.diagnostics().iter().any(|diagnostic| diagnostic.message.contains(from)));
    }
}

#[test]
fn mono_table_ring_events_admit_the_exact_source_effects() {
    let source = include_str!("../docs/development/C583/mono-table-ring.aud");
    let program = musicalqlang::compile(source, None).unwrap();
    let analysis = analyze_llvm_mono_table_ring_events(&program, ProcessingRequest::default(), "mono-table-ring.aud").unwrap();
    assert_eq!(analysis.status(), Status::Permitted, "{}", analysis.json());
    assert_eq!(analysis.module_ir(), crate::emit_llvm_completion_table_ring_effect(&program, true).unwrap());
    assert_eq!(analysis.layout().state_bytes, 88);
    assert!(analysis.effects().iter().any(|effect| effect.kind == "immutable-table-address"));
    assert!(analysis.effects().iter().any(|effect| effect.kind == "constrained-fp" && effect.detail.contains("fptosi")));

    let ir = analysis.module_ir();
    let controls = [
        replace_event_once(ir, "%sized = icmp eq i32 %sizeword, 88", "%sized = icmp eq i32 %sizeword, 84"),
        replace_once(ir, "@aud_table_0 = internal constant", "@aud_table_0 = internal global"),
        replace_once(ir, "getelementptr [3 x i32], ptr @aud_table_0", "getelementptr [4 x i32], ptr @aud_table_0"),
        replace_once(ir, "srem i32 %v1, 3", "srem i32 %v1, 0"),
        replace_once(ir, "float %tap_rounded6, metadata !\"fpexcept.strict\"", "float %tap_rounded6, metadata !\"fpexcept.ignore\""),
    ];
    for changed in controls {
        let observed = inspect_changed(&analysis, &changed);
        assert_eq!(observed.status(), Status::Unknown, "{}", observed.json());
    }
}

#[test]
fn generator_table_ring_events_check_ignored_input_and_segment_output() {
    let program = musicalqlang::compile(include_str!("../docs/development/C596/generator-table-ring.aud"), None).unwrap();
    let analysis = analyze_llvm_generator_table_ring_events(&program, ProcessingRequest::default(), "generator.aud").unwrap();
    assert_eq!(analysis.status(), Status::Permitted, "{}", analysis.json());
    assert_eq!(analysis.module_ir(), crate::emit_llvm_completion_table_ring_generator(&program, true).unwrap());
    assert!(!analysis.plan().has_input && analysis.layout().exact_size());
    assert_eq!(analysis.layout().state_bytes, 72);
    assert!(analysis.effects().iter().any(|effect| effect.kind == "immutable-table-address"));
    assert!(analyze_llvm_mono_table_ring_events(&program, ProcessingRequest::default(), "generator.aud").is_err());

    let ir = analysis.module_ir();
    for (name, changed, expected) in [
        ("INPUT", replace_event_once(ir, "store ptr %input, ptr %block, align 8",
            "%extra_input = load float, ptr %input, align 4\n  store ptr %input, ptr %block, align 8"),
            "unexpected input operand"),
        ("BLOCK", insert_body(ir, "  %extra_input = load ptr, ptr %block, align 8\n"),
            "unexpected block operand"),
        ("OUTPUT", replace_event_once(ir, "getelementptr float, ptr %output, i64 %start64",
            "getelementptr float, ptr %output, i64 0"), "%outputsegment"),
        ("SIZE", replace_event_once(ir, "%sized = icmp eq i32 %sizeword, 72", "%sized = icmp eq i32 %sizeword, 68"), "%sized"),
        ("TABLE", replace_once(ir, "@aud_table_0 = internal constant", "@aud_table_0 = internal global"), "table"),
    ] {
        let refusal = blocked(name, &analysis, &changed, Status::Unknown, "MQC-P0002");
        assert!(refusal.diagnostics().iter().any(|diagnostic| diagnostic.message.contains(expected)));
    }
}

fn body_range(ir: &str) -> Range<usize> {
    let header = "define internal void @mq_public_body_v1(";
    assert_eq!(ir.matches(header).count(), 1);
    let start = ir.find(header).unwrap();
    let end = start + ir[start..].find("\n}\n").unwrap() + 3;
    start..end
}

fn insert_body(ir: &str, instructions: &str) -> String {
    let body = body_range(ir);
    let at = body.start + ir[body].find("entry:\n").unwrap() + "entry:\n".len();
    let mut result = ir.to_owned();
    result.insert_str(at, instructions);
    result
}

fn replace_once(ir: &str, from: &str, to: &str) -> String {
    assert_eq!(ir.matches(from).count(), 1, "causal selector {from}");
    let result = ir.replacen(from, to, 1);
    assert_ne!(result, ir);
    result
}

fn replace_event_once(ir: &str, from: &str, to: &str) -> String {
    let header = "define i32 @aud_process_events(";
    assert_eq!(ir.matches(header).count(), 1);
    let start = ir.find(header).unwrap();
    let end = start + ir[start..].find("\n}\n").unwrap() + 3;
    let selected = &ir[start..end];
    assert_eq!(selected.matches(from).count(), 1, "event-scoped causal selector {from}");
    let replacement = selected.replacen(from, to, 1);
    let mut result = ir.to_owned();
    result.replace_range(start..end, &replacement);
    assert_ne!(result, ir);
    assert_eq!(&result[..start], &ir[..start]);
    assert_eq!(&result[start + replacement.len()..], &ir[end..]);
    result
}

fn blocked(label: &str, base: &ProcessingAnalysis, ir: &str, expected: Status, code: &str) -> ProcessingAnalysis {
    let result = inspect_changed(base, ir);
    assert_eq!(result.status(), expected, "{}", result.json());
    assert!(!result.admitted());
    assert!(result.diagnostics().iter().any(|diagnostic| diagnostic.code == code), "{}", result.json());
    println!("C098_CONTROL_{label}={}", result.json());
    result
}

#[test]
fn reached_body_allocators_and_transitive_edges_are_causal() {
    let base = baseline();
    assert!(base.admitted(), "{}", base.json());
    let direct = format!("declare ptr @malloc(i64) strictfp\n{}", insert_body(base.module_ir(), "  %processing_heap = call ptr @malloc(i64 8) strictfp\n"));
    let report = blocked("BODY_ALLOCATOR", &base, &direct, Status::Violation, "MQC-P0001");
    assert!(report.call_edges().iter().any(|edge| edge.caller == "mq_public_body_v1" && edge.callee == "malloc" && edge.chain.first().map(String::as_str) == Some("aud_process_events")));
    assert!(report.diagnostics().iter().any(|diagnostic| diagnostic.message.contains("malloc")));
    let indirect = format!("declare ptr @malloc(i64) strictfp\n{}\ndefine internal void @processing_bridge() strictfp {{\nentry:\n  %processing_heap = call ptr @malloc(i64 8) strictfp\n  ret void\n}}\n", insert_body(base.module_ir(), "  call void @processing_bridge() strictfp\n"));
    let report = blocked("TRANSITIVE_ALLOCATOR", &base, &indirect, Status::Violation, "MQC-P0001");
    assert!(report.call_edges().iter().any(|edge| edge.caller == "processing_bridge" && edge.callee == "malloc" && edge.chain.iter().any(|name| name == "mq_public_body_v1")));
}

#[test]
fn unresolved_indirect_and_changed_asm_behavior_are_unknown() {
    let base = baseline();
    let range = body_range(base.module_ir());
    let mut unresolved = base.module_ir().to_owned();
    unresolved.replace_range(range, "declare void @mq_public_body_v1(ptr, ptr, ptr) strictfp\n");
    blocked("DECLARED_BODY", &base, &unresolved, Status::Unknown, "MQC-P0002");
    let indirect = insert_body(base.module_ir(), "  %processing_target = load ptr, ptr %parameters, align 4\n  call void %processing_target() strictfp\n");
    blocked("INDIRECT_CALL", &base, &indirect, Status::Unknown, "MQC-P0002");
    let changed_asm = replace_once(base.module_ir(), "asm sideeffect \"stmxcsr $0\"", "asm sideeffect \"nop\"");
    blocked("CHANGED_ASM", &base, &changed_asm, Status::Unknown, "MQC-P0002");
}

#[test]
fn actual_allocations_must_match_the_certified_private_shape() {
    let base = baseline();
    let dynamic = replace_once(base.module_ir(), "  %frames32 = load i32, ptr %frames_ptr, align 4\n", "  %frames32 = load i32, ptr %frames_ptr, align 4\n  %processing_dynamic = alloca i8, i32 %frames32, align 8\n");
    let dynamic = blocked("DYNAMIC_ALLOCA", &base, &dynamic, Status::Unknown, "MQC-P0002");
    assert!(dynamic.diagnostics().iter().any(|diagnostic| diagnostic.message.contains("alloca")));
    let extra = insert_body(base.module_ir(), "  %processing_extra = alloca [1048576 x i8], align 16\n");
    let extra = blocked("EXTRA_FIXED_ALLOCA", &base, &extra, Status::Unknown, "MQC-P0002");
    assert!(extra.diagnostics().iter().any(|diagnostic| diagnostic.message.contains("alloca")));
    let shape = format!("%context = alloca [{} x i32], align 16", base.layout().context_words(base.plan()));
    let wrong_count = format!("%context = alloca [{} x i32], align 16", base.layout().context_words(base.plan()) + 1);
    blocked("CONTEXT_COUNT", &base, &replace_event_once(base.module_ir(), &shape, &wrong_count), Status::Unknown, "MQC-P0002");
    blocked("BLOCK_ALIGNMENT", &base, &replace_event_once(base.module_ir(), "%block = alloca [24 x i8], align 8", "%block = alloca [24 x i8], align 4"), Status::Unknown, "MQC-P0002");
}

#[test]
fn actual_guard_and_progress_anchors_are_required() {
    let base = baseline();
    for (label, from, to) in [
        ("EVENT_BOUND", "%countok = icmp ule i32 %count, 4096", "%countok = icmp ule i32 %count, 4097"),
        ("CURSOR_PROGRESS", "%next_cursor = add i32 %cursor, 1", "%next_cursor = add i32 %cursor, 0"),
        ("FRAME_PROGRESS", "%next = add nuw i64 %frame, 1", "%next = add nuw i64 %frame, 0"),
    ] {
        blocked(label, &base, &replace_once(base.module_ir(), from, to), Status::Unknown, "MQC-P0002");
    }
}

#[test]
fn malformed_unknown_and_cyclic_reachable_code_fails_closed() {
    let base = baseline();
    let body = &base.module_ir()[body_range(base.module_ir())];
    blocked("DUPLICATE_BODY", &base, &format!("{}\n{body}", base.module_ir()), Status::Unknown, "MQC-P0002");
    let mut unclosed = base.module_ir().to_owned();
    unclosed.remove(body_range(base.module_ir()).end - 2);
    blocked("MALFORMED_BODY", &base, &unclosed, Status::Unknown, "MQC-P0002");
    blocked("UNKNOWN_OPCODE", &base, &insert_body(base.module_ir(), "  fence seq_cst\n"), Status::Unknown, "MQC-P0002");
    blocked("ATOMIC_LOAD", &base, &insert_body(base.module_ir(), "  %processing_atomic = load atomic i32, ptr %parameters seq_cst, align 4\n"), Status::Unknown, "MQC-P0002");
    blocked("ATOMIC_STORE", &base, &insert_body(base.module_ir(), "  store atomic i32 0, ptr %parameters seq_cst, align 4\n"), Status::Unknown, "MQC-P0002");
    let cycle = format!("{}\ndefine internal void @processing_cycle(ptr %context, ptr %parameters, ptr %block) strictfp {{\nentry:\n  call void @mq_public_body_v1(ptr %context, ptr %parameters, ptr %block) strictfp\n  ret void\n}}\n", insert_body(base.module_ir(), "  call void @processing_cycle(ptr %context, ptr %parameters, ptr %block) strictfp\n"));
    blocked("REACHABLE_CYCLE", &base, &cycle, Status::Unknown, "MQC-P0002");
    let mixed = format!("declare ptr @malloc(i64) strictfp\n{}", insert_body(base.module_ir(), "  %processing_heap = call ptr @malloc(i64 8) strictfp\n  fence seq_cst\n"));
    let mixed = blocked("VIOLATION_DOMINATES_UNKNOWN", &base, &mixed, Status::Violation, "MQC-P0001");
    assert!(mixed.diagnostics().iter().any(|diagnostic| diagnostic.code == "MQC-P0002"));
}

#[test]
fn reached_helper_cfg_cycles_are_unknown_and_acyclic_helpers_are_permitted() {
    let base = baseline();
    let acyclic = format!("{}\ndefine internal void @processing_pure_helper(i1 %condition) strictfp {{\nentry:\n  br i1 %condition, label %left, label %right\nleft:\n  br label %done\nright:\n  br label %done\ndone:\n  ret void\n}}\n", insert_body(base.module_ir(), "  call void @processing_pure_helper(i1 true) strictfp\n"));
    let permitted = inspect_changed(&base, &acyclic);
    println!("C098_ACYCLIC_HELPER={}", permitted.json());
    assert_eq!(permitted.status(), Status::Permitted, "{}", permitted.json());
    assert!(permitted.admitted());
    assert!(permitted.call_edges().iter().any(|edge| edge.callee == "processing_pure_helper"));
    let cyclic = format!("{}\ndefine internal void @processing_cfg_cycle() strictfp {{\nentry:\n  br label %spin\nspin:\n  br label %spin\n}}\n", insert_body(base.module_ir(), "  call void @processing_cfg_cycle() strictfp\n"));
    let cyclic = blocked("HELPER_CFG_CYCLE", &base, &cyclic, Status::Unknown, "MQC-P0002");
    assert!(cyclic.diagnostics().iter().any(|diagnostic| diagnostic.message.contains("uncontracted helper CFG cycle")
        && diagnostic.message.contains("processing_cfg_cycle")), "{}", cyclic.json());
}

#[test]
fn inspection_limits_block_admission_before_unbounded_work() {
    let base = baseline();
    let oversized_name = format!("processing_{}", "x".repeat(MAX_SYMBOL_BYTES));
    let oversized = format!("{}\ndefine internal void @{oversized_name}() {{\nentry:\n  ret void\n}}\n", base.module_ir());
    blocked("SYMBOL_BYTE_LIMIT", &base, &oversized, Status::Unknown, "MQC-P0002");
    blocked("MODULE_BYTE_LIMIT", &base, &" ".repeat(MAX_MODULE_BYTES + 1), Status::Unknown, "MQC-P0002");
    blocked("MODULE_LINE_LIMIT", &base, &format!("{}{}", base.module_ir(), "\n".repeat(MAX_LINES + 1)), Status::Unknown, "MQC-P0002");
    let mut definitions = base.module_ir().to_owned();
    for index in 0..=MAX_FUNCTIONS {
        definitions.push_str(&format!("\ndefine internal void @processing_unused{index}() strictfp {{\nentry:\n  ret void\n}}\n"));
    }
    blocked("FUNCTION_LIMIT", &base, &definitions, Status::Unknown, "MQC-P0002");
    let mut deep = insert_body(base.module_ir(), "  call void @processing_depth0() strictfp\n");
    for index in 0..=MAX_GRAPH_DEPTH {
        let instruction = if index == MAX_GRAPH_DEPTH { String::new() } else { format!("  call void @processing_depth{}() strictfp\n", index + 1) };
        deep.push_str(&format!("\ndefine internal void @processing_depth{index}() strictfp {{\nentry:\n{instruction}  ret void\n}}\n"));
    }
    blocked("GRAPH_DEPTH_LIMIT", &base, &deep, Status::Unknown, "MQC-P0002");
}
