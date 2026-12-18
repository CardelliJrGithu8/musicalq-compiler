use musicalqcompiler::{
    emit_native_planar_table_completion, module, native_public,
    public::{Layout, Storage}, table_audit,
};
use musicalqlang::table_resource::sha256;
use std::{fmt::Write, fs, path::Path};

#[allow(dead_code)]
mod fixture {
    include!("reference-probe.rs");

    pub fn program(inputs: usize, outputs: usize) -> (String, musicalqlang::ir::Program) {
        let text = source(inputs, outputs);
        let program = compile(&text);
        (text, program)
    }
}

const PROCESS: &str = "aud_process_channels";
const EVENTS: &str = "aud_process_channels_events";

fn main() {
    let mut arguments = std::env::args_os().skip(1);
    let output = arguments.next().expect("output directory");
    assert!(arguments.next().is_none());
    let output = Path::new(&output);
    let mut coverage = String::new();
    for inputs in 0..=8 {
        for outputs in 1..=8 {
            if inputs <= 1 && outputs == 1 {
                continue;
            }
            let (source, program) = fixture::program(inputs, outputs);
            let (plan, layout) = Layout::for_native_planar_table_completion(&program).unwrap();
            let (llvm_plan, llvm) = Layout::for_planar_table_completion(&program).unwrap();
            assert_eq!(layout.storage, Storage::Legacy);
            assert_eq!(layout.fingerprint, llvm.fingerprint);
            assert_eq!(layout.completion_offset(&plan), Some(40));
            assert_eq!(layout.state_bytes, 56);
            let descriptor = module::descriptor(&plan).unwrap();
            assert_eq!(descriptor, module::descriptor(&llvm_plan).unwrap());
            layout.verify_program(&program, &plan).unwrap();
            assert!(native_public::encode(&plan, &layout).is_err());
            assert!(native_public::encode_with_events(&plan, &layout).is_err());

            for events in [false, true] {
                let object = emit_native_planar_table_completion(&program, events).unwrap();
                let facts = table_audit::audit_public_planar_completion_table_object(
                    &plan, &layout, events, &object.object,
                ).unwrap();
                let mut exports = vec!["aud_query", "aud_prepare", "aud_reset", "aud_release",
                                       "aud_set_param", PROCESS];
                if events {
                    exports.extend(["aud_query_events", EVENTS]);
                }
                exports.extend(["aud_completion_info_v1", "aud_completion_read_v1"]);
                assert_eq!(object.functions.iter().map(|function| function.name).collect::<Vec<_>>(), exports);
                assert!(object.stack_bytes < 4096 && object.stack_bytes % 16 == 8);
                assert_eq!(facts.events.is_some(), events);
                assert_eq!(facts.sites.iter().filter(|site| site.entry == PROCESS).count(), 4);
                assert_eq!(facts.sites.iter().filter(|site| site.entry == EVENTS).count(), 4 * usize::from(events));
                writeln!(coverage, "{inputs}\t{outputs}\t{}\t{}\t{}\t{}\t{}",
                         u8::from(events), layout.fingerprint, object.stack_bytes, facts.sites.len(),
                         sha256(&object.object)).unwrap();

                if matches!((inputs, outputs), (0, 2) | (3, 2) | (8, 8)) {
                    let mode = if events { "events" } else { "ordinary" };
                    let directory = output.join(format!("{inputs}x{outputs}-tables-{mode}"));
                    fs::create_dir(&directory).unwrap();
                    fs::write(directory.join("public-planar-completion-tables.obj"), &object.object).unwrap();
                    fs::write(directory.join("body.bin"), &object.bytes).unwrap();
                    fs::write(directory.join("body.s"), &object.assembly).unwrap();
                    fs::write(directory.join("fixture.aud"), &source).unwrap();
                    fs::write(directory.join("fixture.descriptor"), &descriptor).unwrap();
                }
            }
        }
    }
    fs::write(output.join("coverage.tsv"), coverage).unwrap();
}
