//! Builds and independently decodes the ordinary and direct-event stereo entries.
use super::super::{encode_body, encode_stereo_tables, encode_stereo_tables_with_events, Body};
use crate::{plan::MAX_CHANNELS, public::{self, Layout}, table_audit::audit_prepared_stereo_event_object};
use musicalqlang::table_resource::sha256;
use std::{env, fs, path::PathBuf};
use std::fmt::Write as _;

const ORIGINAL: &str = include_str!("../../docs/development/C227/stereo_frame.aud");
const ALTERNATE: &str = include_str!("../../docs/development/C231/alternate.aud");

fn word(bytes: &[u8], at: usize) -> usize { u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize }

#[test]
fn stereo_event_coff_preserves_ordinary_text_and_refuses_changed_event_bytes() {
    let out = env::var_os("C234_OUT").map(PathBuf::from);
    if let Some(out) = &out {
        assert!(out.is_absolute());
        fs::create_dir(out).unwrap();
    }
    for (name, source, ordinary_sha, frame) in [
        ("original", ORIGINAL, "2df6bec77c54133f10209d2c53426d554dcf78017ad624b24717d074529f198a", 200),
        ("alternate", ALTERNATE, "673fff06ce27a1b451fb904b84822c254383f3c8ae15f1a4e688149e79bf134d", 216),
    ] {
        let program = musicalqlang::compile(source, None).unwrap();
        let plan = public::lower(&program).unwrap();
        let layout = Layout::new(&program, &plan).unwrap();
        let ordinary = encode_stereo_tables(&plan, &layout).unwrap();
        let artifact = encode_body(&plan, &layout, true, Body::Tables, true).unwrap();
        assert_eq!(sha256(&ordinary.object), ordinary_sha);
        assert_eq!(artifact.functions.iter().map(|entry| entry.name).collect::<Vec<_>>(), public::CHANNEL_EVENT_EXPORTS);
        assert_eq!(artifact.functions[5].stack_bytes, frame);
        assert_eq!(artifact.functions[7].stack_bytes, frame + 32);
        assert_eq!(artifact.stack_bytes, frame + 32);
        let facts = audit_prepared_stereo_event_object(&plan, &layout, &artifact.object).unwrap();
        let event = facts.events.as_ref().unwrap();
        assert_eq!(event.query_offset as usize, ordinary.bytes.len());
        assert_eq!(artifact.bytes[..ordinary.bytes.len()], ordinary.bytes);
        assert_eq!(facts.sites.iter().map(|site| (site.entry, site.resource)).collect::<Vec<_>>(),
            [("aud_process_channels", 0), ("aud_process_channels", 1),
             ("aud_process_channels_events", 0), ("aud_process_channels_events", 1)]);
        let root = out.as_ref().map(|out| out.join(name));
        if let Some(root) = &root {
            fs::create_dir(root).unwrap();
            fs::write(root.join("stereo-public.obj"), &artifact.object).unwrap();
            fs::write(root.join("stereo-public.s"), &artifact.assembly).unwrap();
            fs::write(root.join("stereo-public-text.bin"), &artifact.bytes).unwrap();
            fs::write(root.join("ordinary-text.bin"), &ordinary.bytes).unwrap();
            fs::write(root.join("facts.txt"), format!("{facts:#?}\n")).unwrap();
        }
        if name != "alternate" { continue; }

        let text = facts.text_file_offset as usize;
        let start = event.process_offset as usize;
        let find = |needle: &[u8]| start + artifact.bytes[start..].windows(needle.len()).position(|bytes| bytes == needle).unwrap();
        let xdata = word(&artifact.object, 120);
        let relocations = word(&artifact.object, 44);
        let mut left_stage = vec![0x89, 0x81];
        let left = plan.mode_offset() + 4;
        left_stage.extend_from_slice(&left.to_le_bytes());
        assert_eq!(left >> 8, (left + 4) >> 8);
        let directives = [
            ("changed-count-source", text + find(&[0x44, 0x8b, 0x94, 0x24, 40, 1, 0, 0]) + 4, 8, "instruction mismatch"),
            ("zero-event-target", text + find(&[0x41, 0x83, 0xfa, 0, 0x0f, 0x84]) + 6, 1, "stereo zero-event preflight branch"),
            ("reversed-order-check", text + find(&[0x3b, 0x84, 0x24, 120, 0, 0, 0, 0x0f, 0x82]) + 8, 1, "instruction mismatch"),
            ("duplicated-output-check", text + find(&[0x48, 0x3b, 0x84, 0x24, 56, 0, 0, 0]) + 4, 8, "instruction mismatch"),
            ("changed-value-field", text + find(&[0x45, 0x8b, 0x91, 8, 0, 0, 0]) + 3, 12, "instruction mismatch"),
            ("swapped-input-stage", text + find(&left_stage) + 2, (left ^ (left + 4)) as u8, "instruction mismatch"),
            ("changed-frame-loop", text + find(&[0x3b, 0x84, 0x24, 24, 0, 0, 0, 0x0f, 0x82]) + 9, 1, "stereo event frame loop edge"),
            ("changed-event-relocation", relocations + 2 * 10 + 4, 1, "public table relocation site or resource"),
            ("changed-event-frame", xdata + 14, 1, "public table large unwind"),
        ];
        for (label, offset, mask, expected) in directives {
            let mut changed = artifact.object.clone();
            changed[offset] ^= mask;
            if let Some(root) = &root { fs::write(root.join(format!("{label}.obj")), &changed).unwrap(); }
            let error = audit_prepared_stereo_event_object(&plan, &layout, &changed).unwrap_err();
            assert!(error.contains(expected), "{label}: {error}");
            println!("{label}: {error}");
        }
    }
}

fn channel_source(inputs: usize, outputs: usize) -> String {
    let mut source = String::from("table curve: f32[3] = [-0.0, 0.625, -0.25];\nprocessor ChannelMatrix {\n");
    for index in 0..inputs { writeln!(source, "    input x{index}: sample;").unwrap(); }
    for index in 0..outputs { writeln!(source, "    output y{index}: sample;").unwrap(); }
    source.push_str("    state index: i32 = -1;\n    param amount: f32 = 0.5;\n    process {\n");
    let mut sum = String::from("0.0");
    for index in 0..inputs { write!(sum, " + x{index} * 0.125").unwrap(); }
    writeln!(source, "        let shared = ({sum}) * amount;").unwrap();
    for index in 0..outputs {
        writeln!(source, "        y{index} = shared + table_read_wrap(curve, index + {index});").unwrap();
    }
    source.push_str("        index <- index + 1;\n    }\n}\n");
    source
}

#[test]
fn every_planar_channel_shape_has_exact_ordinary_and_event_objects() {
    let root = env::var_os("C480_OUT").map(PathBuf::from);
    if let Some(root) = &root { fs::create_dir(root).unwrap(); }
    let mut inventory = String::from("inputs,outputs,ordinary_stack,event_stack,ordinary_sha256,event_sha256\n");
    let mut tested = 0;
    for inputs in 0..=MAX_CHANNELS {
        for outputs in 1..=MAX_CHANNELS {
            if inputs <= 1 && outputs == 1 { continue; }
            let source = channel_source(inputs, outputs);
            let program = musicalqlang::compile(&source, None).unwrap();
            let (plan, layout) = public::prepare_native_table_layout(&program).unwrap();
            let channels = plan.channels.as_ref().unwrap();
            assert_eq!((channels.inputs as usize, channels.outputs.len()), (inputs, outputs));

            let ordinary = encode_stereo_tables(&plan, &layout).unwrap();
            let events = encode_stereo_tables_with_events(&plan, &layout).unwrap();
            let facts = crate::table_audit::audit_public_stereo_object(&program, &plan, &layout, &ordinary.object).unwrap();
            let event_facts = audit_prepared_stereo_event_object(&plan, &layout, &events.object).unwrap();
            assert_eq!(facts.sites.len(), outputs);
            assert_eq!(event_facts.sites.len(), 2 * outputs);
            assert_eq!(event_facts.events.unwrap().query_offset as usize, ordinary.bytes.len());
            assert_eq!(events.bytes[..ordinary.bytes.len()], ordinary.bytes);
            assert_eq!(events.stack_bytes, ordinary.stack_bytes + 32);
            assert!(events.stack_bytes < 4096);

            if let Some(root) = &root {
                let out = root.join(format!("{inputs}-{outputs}"));
                fs::create_dir(&out).unwrap();
                fs::write(out.join("matrix.aud"), source).unwrap();
                fs::write(out.join("ordinary.obj"), &ordinary.object).unwrap();
                fs::write(out.join("events.obj"), &events.object).unwrap();
                writeln!(inventory, "{inputs},{outputs},{},{},{},{}", ordinary.stack_bytes, events.stack_bytes,
                    sha256(&ordinary.object), sha256(&events.object)).unwrap();
            }
            tested += 1;
        }
    }
    assert_eq!(tested, 70);
    if let Some(root) = root { fs::write(root.join("inventory.csv"), inventory).unwrap(); }
    println!("70 planar shapes and 140 independently decoded COFF objects");
}
