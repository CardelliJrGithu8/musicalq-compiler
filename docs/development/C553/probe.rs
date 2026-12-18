use musicalqcompiler::{emit_native_completion_ring_delay_effect, emit_native_planar_completion,
    llvm, module::descriptor, native_public, public::{self, Layout, Storage}};
use musicalqlang::table_resource::sha256;
use std::{fmt::Write, fs, path::Path};

#[allow(dead_code)]
mod fixture {
    include!("reference-probe.rs");

    pub fn planar(inputs: usize, outputs: usize, rings: bool) -> String {
        source(inputs, outputs, rings)
    }

    pub fn program(source: &str) -> musicalqlang::ir::Program {
        compile(source)
    }
}

const COMMON: [&str; 6] = [
    "aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process_channels",
];
const MONO: &str = include_str!("ring-effect.aud");

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let mut coverage = String::new();
    for inputs in 0..=8 {
        for outputs in 1..=8 {
            if inputs <= 1 && outputs == 1 { continue; }
            for rings in [false, true] {
                let source = fixture::planar(inputs, outputs, rings);
                let program = fixture::program(&source);
                let (plan, native) = Layout::for_native_planar_completion(&program).unwrap();
                let (other, llvm) = Layout::for_planar_completion(&program).unwrap();
                assert_eq!(native.storage, Storage::Legacy);
                assert_eq!(llvm.storage, Storage::Ssa);
                let identity = |plan, layout: &Layout| (layout.state_bytes, layout.parameter_offset,
                    layout.completion_offset(plan), layout.fingerprint);
                assert_eq!(identity(&plan, &native), identity(&other, &llvm));
                let descriptor = descriptor(&plan).unwrap();
                assert_eq!(descriptor, musicalqcompiler::module::descriptor(&other).unwrap());
                native.verify_program(&program, &plan).unwrap();
                assert!(public::lower(&program).is_err());
                assert!(llvm::emit(&plan).is_err());
                assert!(native_public::encode(&plan, &native).is_err());
                assert!(native_public::encode_with_events(&plan, &native).is_err());

                if (inputs, outputs, rings) == (3, 2, true) {
                    let altered = fixture::program(&source.replace("tap(history, distance)", "tap(history, distance + 0.5)"));
                    let (_, layout) = Layout::for_native_planar_completion(&altered).unwrap();
                    assert_eq!(layout.fingerprint, native.fingerprint);
                    assert!(native.verify_program(&altered, &plan).unwrap_err().contains("certificate differs"));
                }
                let selected = matches!((inputs, outputs), (0, 2) | (3, 2) | (8, 8));
                for direct in [false, true] {
                    let code = emit_native_planar_completion(&program, direct).unwrap();
                    let mut exports = COMMON.to_vec();
                    if direct { exports.extend(["aud_query_events", "aud_process_channels_events"]); }
                    exports.extend(["aud_completion_info_v1", "aud_completion_read_v1"]);
                    assert_eq!(code.functions.iter().map(|f| f.name).collect::<Vec<_>>(), exports);
                    assert!(code.stack_bytes < 4096 && code.stack_bytes % 16 == 8);
                    writeln!(coverage, "{inputs}\t{outputs}\t{}\t{}\t{}\t{}\t{}",
                             u8::from(rings), u8::from(direct), native.fingerprint, code.stack_bytes,
                             sha256(&code.object)).unwrap();
                    if selected {
                        let storage = if rings { "rings" } else { "plain" };
                        let mode = if direct { "events" } else { "ordinary" };
                        let profile = format!("{inputs}x{outputs}-{storage}-{mode}");
                        fs::write(out.join(format!("{profile}.obj")), code.object).unwrap();
                        fs::write(out.join(format!("{profile}.bin")), code.bytes).unwrap();
                        fs::write(out.join(format!("{profile}.s")), code.assembly).unwrap();
                        if !direct {
                            fs::write(out.join(format!("{profile}.aud")), &source).unwrap();
                            fs::write(out.join(format!("{profile}.descriptor")), &descriptor).unwrap();
                        }
                    }
                }
            }
        }
    }
    let mono = fixture::program(MONO);
    for (direct, expected) in [
        (false, "ba6289c358f3e11a2f5ac6d19aff11555b72bdb24539f58e81c40b43758363c8"),
        (true, "902ae38b00f58ad4598ef5a283401af163f87a546370f868af9a9933e465c999"),
    ] {
        assert!(emit_native_planar_completion(&mono, direct).is_err());
        assert_eq!(sha256(&emit_native_completion_ring_delay_effect(&mono, direct).unwrap().object), expected);
        let base = fixture::planar(3, 2, true);
        let large = fixture::program(&base.replace("history: f32[7]", "history: f32[96000]"));
        assert_eq!(emit_native_planar_completion(&large, direct).unwrap().stack_bytes,
                   emit_native_planar_completion(&fixture::program(&base), direct).unwrap().stack_bytes);
    }
    fs::write(out.join("coverage.tsv"), coverage).unwrap();
}
