use musicalqcompiler::{artifact::Backend, public::{self, Storage}};
use musicalqlang::host::{Event, Module};
use std::path::{Path, PathBuf};

#[path = "support/c151_matrix.rs"]
mod c151_matrix;

const MONO: &str = "processor Mono { input x: sample; param gain: f32 = 0.5; state held: f32 = 0.0; output y: sample; process { y = x * gain + held; held <- x * 0.25; } }";
const CHANNELS: &str = "processor Wide { input x: sample; param gain: f32 = 0.5; state held: f32 = 0.0; output y: sample; output z: sample; process { y = x * gain + held; z = x - held; held <- x * 0.25; } }";
const SENTINEL: u32 = 0x7fc0_1510;

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C151"))
        .join("event-emission").join(name)
}

fn bits(values: &[f32]) -> Vec<u32> { values.iter().map(|value| value.to_bits()).collect() }

unsafe fn process(module: &Module, channels: bool, state: *mut u32, input: *const f32,
    output: *mut f32, second: *mut f32, frames: u32, events: *const Event, count: u32) -> i32 {
    let exports = module.exports();
    if channels {
        let inputs = [input];
        let outputs = [output, second];
        exports.process_channels_events.unwrap()(state, inputs.as_ptr(), outputs.as_ptr(), frames, events, count)
    } else {
        exports.process_events.unwrap()(state, input, output, frames, events, count)
    }
}

#[test]
fn complete_public_emission_matches_the_frozen_pre_refactor_matrix() {
    let expected: std::collections::BTreeMap<&str, &str> = include_str!("fixtures/c151/emission-goldens.tsv")
        .lines().map(|line| line.split_once('\t').unwrap()).collect();
    assert_eq!(expected.len(), 100);
    let actual = c151_matrix::complete_irs().unwrap();
    assert_eq!(actual.len(), expected.len());
    let mut seen = std::collections::BTreeSet::new();
    for (name, ir) in actual {
        let filename = format!("{name}.ll");
        assert!(seen.insert(filename.clone()));
        assert_eq!(musicalqlang::table_resource::sha256(ir.as_bytes()), *expected.get(filename.as_str()).unwrap(), "{filename}");
    }
    assert_eq!(seen.iter().map(String::as_str).collect::<Vec<_>>(), expected.keys().copied().collect::<Vec<_>>());
}

#[test]
fn mono_and_channel_event_exports_preserve_segments_atomicity_and_alias_precedence() {
    for (name, source, channels) in [("mono", MONO, false), ("channels", CHANNELS, true)] {
        let program = musicalqlang::compile(source, None).unwrap();
        let image = public::build_with_options(&program, Backend::Llvm, &directory(name), 3, true, Storage::Ssa).unwrap();
        assert_eq!((image.layout.header_words(), image.layout.parameter_offset, image.layout.state_bytes), (4, 20, 24), "{name}");
        let module = unsafe { Module::load(&image.dll).unwrap() };
        assert_eq!((module.requirements().input_count, module.requirements().output_count,
            module.requirements().parameter_count), (1, if channels { 2 } else { 1 }, 1), "{name}");
        let exports = unsafe { module.exports() };
        assert_eq!(exports.process_channels_events.is_some(), channels, "{name}");
        assert_eq!(exports.process_events.is_some(), !channels, "{name}");
        let query = exports.query_events.unwrap();
        let mut query_words = [0xa5a5_a5a5u32; 7];
        assert_eq!(unsafe { query(query_words.as_mut_ptr().cast(), 28) }, 0, "{name}");
        assert_eq!(query_words, [1, 20, 12, 4, 4096, 0xa5a5_a5a5, 0xa5a5_a5a5], "{name}");

        let mut instance = module.instance(48000.0, 16).unwrap();
        let pointer = instance.raw_state();
        let prepared = vec![public::MAGIC, 16, 48000.0f32.to_bits(), image.layout.fingerprint, 0, 0.5f32.to_bits()];
        assert_eq!(instance.state_bits(), &prepared[..], "{name}: prepared state");
        let input = [1.0f32, 2.0, 3.0, 4.0];
        let mut output = [f32::from_bits(SENTINEL); 4];
        let mut second = [f32::from_bits(SENTINEL); 4];
        let events = [Event { offset: 0, index: 0, value: 0.25 }, Event { offset: 0, index: 0, value: 1.0 },
            Event { offset: 3, index: 0, value: 0.5 }];
        assert_eq!(unsafe { process(&module, channels, pointer, input.as_ptr(), output.as_mut_ptr(), second.as_mut_ptr(),
            4, events.as_ptr(), events.len() as u32) }, 0, "{name}: duplicate first-frame and last-frame events");
        assert_eq!(bits(&output), bits(&[1.0, 2.25, 3.5, 2.75]), "{name}: source-derived primary samples");
        if channels {
            assert_eq!(bits(&second), bits(&[1.0, 1.75, 2.5, 3.25]), "{name}: source-derived second output");
        } else {
            assert_eq!(bits(&second), vec![SENTINEL; 4], "{name}: unused output remains untouched");
        }
        let mut completed = prepared.clone();
        completed[4] = 1.0f32.to_bits();
        assert_eq!(instance.state_bits(), &completed[..], "{name}: every state and parameter word after valid segments");

        output.fill(f32::from_bits(SENTINEL));
        second.fill(f32::from_bits(SENTINEL));
        let late_invalid = [Event { offset: 0, index: 0, value: 2.0 }, Event { offset: 3, index: 1, value: 9.0 }];
        assert_eq!(unsafe { process(&module, channels, pointer, input.as_ptr(), output.as_mut_ptr(), second.as_mut_ptr(),
            4, late_invalid.as_ptr(), 2) }, 4, "{name}: the complete list is validated before the first event applies");
        assert_eq!(instance.state_bits(), &completed[..], "{name}: late-invalid list leaves all state unchanged");
        assert_eq!(bits(&output), vec![SENTINEL; 4], "{name}: late-invalid primary output");
        assert_eq!(bits(&second), vec![SENTINEL; 4], "{name}: late-invalid second output");

        let mut carrier = [0u32, 0, 0.25f32.to_bits(), SENTINEL];
        let frozen_carrier = carrier;
        let overlapping_events = carrier.as_ptr().cast::<Event>();
        assert_eq!(unsafe { process(&module, channels, pointer, std::ptr::null(), carrier.as_mut_ptr().cast(),
            second.as_mut_ptr(), 4, overlapping_events, 1) }, if channels { 3 } else { 4 },
            "{name}: mono checks event/output overlap before input placement; channels check input placement first");
        assert_eq!(instance.state_bits(), &completed[..], "{name}: simultaneous faults leave all state unchanged");
        assert_eq!(carrier, frozen_carrier, "{name}: simultaneous faults leave the shared event/output backing unchanged");
        assert_eq!(bits(&second), vec![SENTINEL; 4], "{name}: simultaneous faults leave the second output unchanged");

        assert_eq!(unsafe { process(&module, channels, pointer, input.as_ptr(), carrier.as_mut_ptr().cast(),
            second.as_mut_ptr(), 4, overlapping_events, 1) }, 4, "{name}: event/output overlap with valid input");
        assert_eq!(instance.state_bits(), &completed[..], "{name}: overlap leaves all state unchanged");
        assert_eq!(carrier, frozen_carrier, "{name}: overlap leaves the shared event/output backing unchanged");
        assert_eq!(bits(&second), vec![SENTINEL; 4], "{name}: overlap leaves the second output unchanged");

        let disjoint = [Event { offset: 0, index: 0, value: 0.25 }];
        assert_eq!(unsafe { process(&module, channels, pointer, std::ptr::null(), output.as_mut_ptr(), second.as_mut_ptr(),
            4, disjoint.as_ptr(), 1) }, 3, "{name}: a disjoint event list exposes the invalid input");
        assert_eq!(instance.state_bits(), &completed[..], "{name}: invalid input leaves all state unchanged");
        assert_eq!(bits(&output), vec![SENTINEL; 4], "{name}: invalid input leaves the primary output unchanged");
        assert_eq!(bits(&second), vec![SENTINEL; 4], "{name}: invalid input leaves the second output unchanged");

        assert_eq!(unsafe { process(&module, channels, pointer, std::ptr::null(), output.as_mut_ptr(), second.as_mut_ptr(),
            0, std::ptr::null(), 0) }, 0, "{name}: zero frames with no events need no input");
        assert_eq!(unsafe { process(&module, channels, pointer, std::ptr::null(), output.as_mut_ptr(), second.as_mut_ptr(),
            0, disjoint.as_ptr(), 1) }, 4, "{name}: zero frames refuse an event");
        assert_eq!(instance.state_bits(), &completed[..], "{name}: zero-frame calls leave all state unchanged");
        assert_eq!(bits(&output), vec![SENTINEL; 4], "{name}: zero-frame calls leave the primary output unchanged");
        assert_eq!(bits(&second), vec![SENTINEL; 4], "{name}: zero-frame calls leave the second output unchanged");
    }
}
