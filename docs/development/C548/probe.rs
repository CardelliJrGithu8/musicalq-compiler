use std::{fmt::Write, fs, path::Path};

use musicalqcompiler::{emit_llvm_completion_ring_delay_effect, emit_llvm_planar_completion,
    module, public::{self, Layout, Storage}};
use musicalqlang::{ir::{Program, Type}, table_resource::sha256};

#[allow(dead_code)]
mod reference {
    include!("reference-probe.rs");

    pub fn fixture(inputs: usize, outputs: usize, rings: bool) -> String {
        source(inputs, outputs, rings)
    }
}

fn identity(program: &Program) -> u32 {
    let mut bytes = program.name.as_bytes().to_vec();
    bytes.extend([0xfc, program.inputs.len() as u8, program.outputs.len() as u8, 0]);
    for state in &program.states {
        bytes.extend(state.name.as_bytes());
        bytes.push(match state.initial.ty() { Type::F32 => 1, Type::I32 => 2, Type::Bool => 3 });
    }
    bytes.push(0xff);
    for parameter in &program.params {
        bytes.extend(parameter.name.as_bytes());
        bytes.push(0);
    }
    let words = if program.delays.is_empty() {
        (program.state_bytes() / 4) as u32
    } else {
        bytes.push(0xfe);
        for delay in &program.delays {
            bytes.extend(delay.name.as_bytes());
            bytes.push(4);
            bytes.extend(delay.capacity.to_le_bytes());
        }
        1
    };
    if program.completion.is_some() {
        bytes.extend([0xfd, 1]);
    }
    let hash = bytes.into_iter().fold(0x811c9dc5u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x01000193));
    (words << 20) | ((hash ^ (hash >> 20)) & 0xfffff)
}

fn inspect(ir: &str, inputs: usize, outputs: usize, rings: bool, events: bool) {
    assert!(ir.contains("\ndefine i32 @aud_process_channels("));
    assert!(!ir.contains("\ndefine i32 @aud_process("));
    assert!(!ir.contains("\ndefine i32 @aud_process_events("));
    assert!(ir.contains("\ndefine i32 @aud_completion_info_v1("));
    assert!(ir.contains("\ndefine i32 @aud_completion_read_v1("));
    assert_eq!(ir.contains("\ndefine i32 @aud_process_channels_events("), events);
    assert_eq!(ir.contains("\ndefine i32 @aud_query_events("), events);
    assert_eq!(ir.matches("%completion_dst3 = getelementptr").count(), if events { 2 } else { 1 });
    assert_eq!(ir.matches("store volatile i32 %completion_flags").count(), 1);
    let report = ir.find("store volatile i32 %completion_flags").unwrap();
    assert!(report < ir.find("  %commit_dst0 =").unwrap());
    if rings { assert!(report < ir.find("  %ring_head_ptr0 =").unwrap()); }
    assert_eq!(ir.matches(" = load volatile float, ptr %sample_ptr").count(), inputs);
    assert_eq!(ir.matches("store volatile float ").count(), outputs + usize::from(rings) * 2);
    let count = if events { 2 } else { 1 };
    for channel in 0..inputs {
        assert_eq!(ir.matches(&format!("%ic{channel} = load ptr, ptr %ic{channel}slot")).count(), count);
    }
    for channel in 0..outputs {
        assert_eq!(ir.matches(&format!("%oc{channel} = load ptr, ptr %oc{channel}slot")).count(), count);
    }
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let mut coverage = String::new();
    for inputs in 0..=8 {
        for outputs in 1..=8 {
            if inputs <= 1 && outputs == 1 { continue; }
            for rings in [false, true] {
                let source = reference::fixture(inputs, outputs, rings);
                let program = musicalqlang::compile(&source, None).unwrap();
                let (plan, layout) = Layout::for_planar_completion(&program).unwrap();
                layout.verify_program(&program, &plan).unwrap();
                assert_eq!(layout.storage, Storage::Ssa);
                assert_eq!(layout.context_words(&plan), 7);
                assert_eq!(layout.fingerprint, identity(&program));
                let (size, parameters, report) = if rings { (100, 24, 84) } else { (48, 20, 32) };
                assert_eq!((layout.state_bytes, layout.parameter_offset, layout.completion_offset(&plan)), (size, parameters, Some(report)));
                assert_eq!(layout.exact_size(), rings);
                assert!(public::emit_llvm(&plan, &layout).is_err());
                assert!(public::emit_llvm_with_events(&plan, &layout).is_err());
                for events in [false, true] {
                    let ir = emit_llvm_planar_completion(&program, events).unwrap();
                    inspect(&ir, inputs, outputs, rings, events);
                    writeln!(coverage, "{inputs}\t{outputs}\t{}\t{}\t{}\t{}",
                             u8::from(rings), u8::from(events), layout.fingerprint, sha256(ir.as_bytes())).unwrap();
                    if matches!((inputs, outputs), (0, 2) | (3, 2) | (8, 8)) {
                        let stem = format!("{inputs}x{outputs}-{}-{}", if rings { "rings" } else { "plain" },
                                           if events { "events" } else { "ordinary" });
                        fs::write(out.join(format!("{stem}.ll")), ir).unwrap();
                        if !events {
                            fs::write(out.join(format!("{stem}.aud")), &source).unwrap();
                            fs::write(out.join(format!("{stem}.descriptor")), module::descriptor(&plan).unwrap()).unwrap();
                        }
                    }
                }
                if (inputs, outputs, rings) == (3, 2, true) {
                    let changed = musicalqlang::compile(&source.replace("tap(history, distance)", "tap(history, distance + 0.5)"), None).unwrap();
                    let (alternative, other) = Layout::for_planar_completion(&changed).unwrap();
                    assert_eq!(layout.fingerprint, other.fingerprint);
                    assert!(layout.verify_program(&changed, &plan).unwrap_err().contains("certificate differs"));
                    assert!(layout.verify_program(&program, &alternative).unwrap_err().contains("certificate"));
                }
            }
        }
    }
    let mono = musicalqlang::compile(include_str!("ring-effect.aud"), None).unwrap();
    assert!(emit_llvm_planar_completion(&mono, false).is_err());
    for (events, expected) in [
        (false, "a12ba94d87a1ccc4b4b7d7506535051404a4e87d98234f10c7d685801e257b8e"),
        (true, "cda5b4c8b163aa7860bd6d3b5e623ec149ee07ec3144b8f56b43bdd9d41427e3"),
    ] {
        let predecessor = emit_llvm_completion_ring_delay_effect(&mono, events).unwrap();
        assert_eq!(sha256(predecessor.as_bytes()), expected);
    }
    fs::write(out.join("coverage.tsv"), coverage).unwrap();
}
