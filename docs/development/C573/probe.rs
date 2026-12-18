use musicalqcompiler::{emit_native_planar_table_ring_completion, module, native_public,
    public::{Layout, Storage}, table_audit};
use musicalqlang::table_resource::sha256;
use std::{fmt::Write, fs, path::Path};

#[allow(dead_code)]
mod qualified {
    include!("combined-probe.rs");

    pub fn text(inputs: usize, outputs: usize) -> String { fixture::text(inputs, outputs) }
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let mut matrix = String::new();
    for inputs in 0..=8 {
        for outputs in 1..=8 {
            if inputs <= 1 && outputs == 1 { continue; }
            let source = qualified::text(inputs, outputs);
            let program = musicalqlang::compile(&source, None).unwrap();
            let (plan, layout) = Layout::for_native_planar_table_ring_completion(&program).unwrap();
            let (llvm, peer) = Layout::for_planar_table_ring_completion(&program).unwrap();
            assert_eq!(layout.storage, Storage::Legacy);
            assert_eq!(layout.fingerprint, peer.fingerprint);
            assert_eq!((layout.state_bytes, layout.header_words(), layout.parameter_offset,
                        layout.completion_offset(&plan)), (116, 5, 32, Some(100)));
            let descriptor = module::descriptor(&plan).unwrap();
            assert_eq!(descriptor, module::descriptor(&llvm).unwrap());
            layout.verify_program(&program, &plan).unwrap();
            assert!(Layout::for_native_planar_table_completion(&program).is_err());
            assert!(native_public::encode(&plan, &layout).is_err() && native_public::encode_with_events(&plan, &layout).is_err());
            for events in [false, true] {
                let object = emit_native_planar_table_ring_completion(&program, events).unwrap();
                let proof = table_audit::audit_public_planar_completion_table_ring_object(&plan, &layout, events, &object.object).unwrap();
                assert_eq!(proof.sites.len(), if events { 8 } else { 4 });
                assert_eq!(proof.events.is_some(), events);
                assert!(object.stack_bytes < 4096 && object.stack_bytes % 16 == 8);
                assert!(table_audit::audit_public_planar_completion_table_object(&plan, &layout, events, &object.object).is_err());
                writeln!(matrix, "{inputs}\t{outputs}\t{}\t{}\t{}\t{}\t{}", u8::from(events), layout.fingerprint,
                    object.stack_bytes, proof.sites.len(), sha256(&object.object)).unwrap();
                if matches!((inputs, outputs), (0, 2) | (3, 2) | (8, 8)) {
                    let mode = if events { "events" } else { "ordinary" };
                    let directory = out.join(format!("{inputs}x{outputs}-tables-rings-{mode}"));
                    fs::create_dir(&directory).unwrap();
                    fs::write(directory.join("public-planar-completion-table-rings.obj"), &object.object).unwrap();
                    fs::write(directory.join("body.bin"), &object.bytes).unwrap();
                    fs::write(directory.join("body.s"), &object.assembly).unwrap();
                    fs::write(directory.join("fixture.aud"), &source).unwrap();
                    fs::write(directory.join("fixture.descriptor"), &descriptor).unwrap();
                    if (inputs, outputs) == (3, 2) {
                        let read = object.functions.iter().find(|function| function.name == "aud_completion_read_v1").unwrap();
                        let start = proof.text_file_offset as usize + read.start as usize;
                        let end = proof.text_file_offset as usize + read.end as usize;
                        let check = [0x83, 0xb9, 16, 0, 0, 0, 116, 0x0f, 0x85];
                        let site = start + object.object[start..end].windows(check.len()).position(|bytes| bytes == check)
                            .expect("exact-size completion read check");
                        for (name, offset, replacement) in [("wrong-size", 6, 112), ("inverted-size", 8, 0x84)] {
                            let mut altered = object.object.clone();
                            altered[site + offset] = replacement;
                            let error = table_audit::audit_public_planar_completion_table_ring_object(&plan, &layout, events, &altered)
                                .unwrap_err();
                            fs::write(directory.join(format!("{name}.obj")), altered).unwrap();
                            fs::write(directory.join(format!("{name}.stderr")), error.to_string()).unwrap();
                        }
                    }
                }
            }
        }
    }
    fs::write(out.join("coverage.tsv"), matrix).unwrap();
}
