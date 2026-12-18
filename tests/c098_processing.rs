use musicalqcompiler::{emit_llvm_completion_legacy_events, module, plan::Plan, processing::{self, ProcessingRequest, Status}, public::{self, Layout}};
use musicalqlang::ir::Program;
use std::{fs, path::{Path, PathBuf}, process::Command};

const SOURCES: [(&str, &str); 4] = [
    ("incoming", include_str!("../docs/development/C035/fixtures/incoming.aud")),
    ("computed", include_str!("../docs/development/C035/fixtures/computed.aud")),
    ("latched", include_str!("../docs/development/C035/fixtures/latched.aud")),
    ("dyadic", include_str!("../docs/development/C053/fixtures/dyadic.aud")),
];

fn program(source: &str) -> Program { musicalqlang::compile(source, None).unwrap() }

#[test]
fn actual_program_emission_and_resource_facts_are_preserved() {
    for (name, source) in SOURCES {
        let p = program(source);
        let expected_plan = Plan::lower(&p).unwrap();
        let expected_layout = Layout::new(&p, &expected_plan).unwrap();
        let analysis = processing::analyze_llvm_completion_events(&p, ProcessingRequest::default(), name).unwrap();
        assert_eq!(analysis.status(), Status::Permitted, "{name}: {}", analysis.json());
        assert!(analysis.admitted());
        assert_eq!(analysis.module_ir(), emit_llvm_completion_legacy_events(&p).unwrap());
        let expected_descriptor = module::descriptor(&expected_plan).unwrap();
        assert_eq!(analysis.descriptor(), expected_descriptor.as_slice());
        assert_eq!(module::descriptor(analysis.plan()).unwrap(), module::descriptor(&expected_plan).unwrap());
        assert_eq!(analysis.layout().state_bytes, expected_layout.state_bytes);
        assert_eq!(analysis.layout().frame_bytes, expected_layout.frame_bytes);
        assert_eq!(analysis.request().frames, 4096);
        assert_eq!(analysis.request().events, 4096);
        assert_eq!(analysis.fixed_ir_allocation_bytes(), expected_layout.context_words(&expected_plan) * 4 + 24);
        assert_eq!(public::event_frame_bytes(analysis.plan(), analysis.layout()).unwrap(), public::event_frame_bytes(&expected_plan, &expected_layout).unwrap());
        assert!(analysis.call_edges().iter().any(|edge| edge.caller == "aud_process_events" && edge.callee == "mq_public_body_v1"));
        assert!(analysis.effects().iter().any(|effect| effect.function == "mq_public_body_v1"));
        assert!(analysis.effects().iter().any(|effect| effect.function == "mq_public_body_v1" && effect.detail.contains("asm sideeffect \"stmxcsr $0\"")));
        assert!(analysis.diagnostics().is_empty());
        if name == "dyadic" {
            assert!(analysis.call_edges().iter().any(|edge| edge.caller == "mq_public_body_v1" && edge.callee.starts_with("llvm.experimental.constrained.")));
        } else {
            assert!(!analysis.call_edges().iter().any(|edge| edge.callee.starts_with("llvm.experimental.constrained.")));
            assert!(!analysis.effects().iter().any(|effect| effect.kind == "constrained-fp"));
        }
        println!("C098_PROCESSING_{}={}", name.to_uppercase(), analysis.json());
    }
}

#[test]
fn request_bounds_are_profile_violations() {
    let p = program(SOURCES[1].1);
    for request in [ProcessingRequest { frames: 0, events: 0 }, ProcessingRequest { frames: 1, events: 1 }, ProcessingRequest { frames: 4096, events: 4096 }] {
        let analysis = processing::analyze_llvm_completion_events(&p, request, "request.aud").unwrap();
        assert_eq!(analysis.status(), Status::Permitted, "{}", analysis.json());
        assert!(analysis.admitted());
    }
    for request in [ProcessingRequest { frames: 4097, events: 0 }, ProcessingRequest { frames: 1, events: 4097 }, ProcessingRequest { frames: 0, events: 1 }] {
        let analysis = processing::analyze_llvm_completion_events(&p, request, "request.aud").unwrap();
        assert_eq!(analysis.status(), Status::Violation, "{}", analysis.json());
        assert!(!analysis.admitted());
        assert!(analysis.diagnostics().iter().any(|d| d.code == "MQC-P0001"));
        assert_eq!(analysis.module_ir(), emit_llvm_completion_legacy_events(&p).unwrap());
        println!("C098_REQUEST_REJECTION={}", analysis.json());
    }
}

#[test]
fn source_setup_and_existing_frame_admission_are_honest() {
    let none = program(include_str!("../examples/cooperation_effect.aud"));
    let error = match processing::analyze_llvm_completion_events(&none, ProcessingRequest::default(), "none.aud") {
        Err(error) => error, Ok(value) => panic!("unexpected setup admission: {}", value.json()),
    };
    assert_eq!(error.code, "MQC-P0000");
    assert!(error.message.contains("completion"));
    assert_eq!(error.source_path, "none.aud");
    assert!(error.primary.is_none());
    let mut over = program(SOURCES[1].1);
    over.nodes.resize(1100, over.nodes[over.outputs[0].node].clone());
    over.verify().unwrap();
    let existing = emit_llvm_completion_legacy_events(&over).unwrap_err();
    assert!(existing.contains("frame") && existing.contains("4096"));
    let error = match processing::analyze_llvm_completion_events(&over, ProcessingRequest::default(), "over.aud") {
        Err(error) => error, Ok(value) => panic!("unexpected frame admission: {}", value.json()),
    };
    assert_eq!(error.code, "MQC-P0000");
    assert_eq!(error.message, existing);
    assert_eq!(error.source_path, "over.aud");
    assert!(error.primary.is_none());
}

#[test]
fn c361_processing_setup_diagnostics_retain_raw_source_locations() {
    let root = std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C361/review-01/local"))
        .join("processing-diagnostics");
    let dependency = root.join("lib/child.aud");
    fs::create_dir_all(dependency.parent().unwrap()).unwrap();
    let raw_child = "\u{feff}// café λ\r\nexport processor Child { input x: sample;\r\n    delay history: sample[8]; output y: sample;\r\n    process { y = tap(history, 1.0); history <- x; }\r\n}\r\n";
    fs::write(&dependency, raw_child).unwrap();
    let rooted = root.join("entry.aud");
    let raw_entry = "import \"lib/child.aud\" as Lib;\r\nprocessor Root { input x: sample; node child: Lib.Child; output y: sample; process { y = child(x); } }\r\n";
    fs::write(&rooted, raw_entry).unwrap();
    let standalone = root.join("standalone.aud");
    let raw_standalone = raw_child.trim_start_matches('\u{feff}').replace("export processor", "processor");
    fs::write(&standalone, &raw_standalone).unwrap();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let quiet = manifest.join("examples/cooperation_effect.aud");
    let completion = manifest.join("docs/development/C035/fixtures/computed.aud");
    let legacy = manifest.join("docs/development/C123/fixtures/public_child_delay_01.aud");

    let invoke = |label: &str, source: &Path, profile: &str, extra: &[&str], json: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_audioc"));
        command.arg("analyze").arg(source).args(["--analysis", profile]).args(extra);
        if json { command.args(["--diagnostics", "json"]); }
        let output = command.output().unwrap();
        fs::write(root.join(format!("{label}.stdout")), &output.stdout).unwrap();
        fs::write(root.join(format!("{label}.stderr")), &output.stderr).unwrap();
        output
    };
    for profile in ["processing", "processing-legacy-events"] {
        let analyze = if profile == "processing" { processing::analyze_llvm_completion_events_file }
            else { processing::analyze_llvm_legacy_events_file };
        for (kind, source, contents, origin, origin_text) in [
            ("rooted", &rooted, raw_entry, &dependency, raw_child),
            ("standalone", &standalone, raw_standalone.as_str(), &standalone, raw_standalone.as_str()),
        ] {
            let error = analyze(contents, None, source, None, ProcessingRequest::default()).unwrap_err();
            let tap = origin_text.find("tap(").unwrap();
            let history = origin_text.find("history:").unwrap();
            assert_eq!(error.code, "MQC-L0001");
            assert_eq!(error.source_path, origin.to_string_lossy());
            assert_eq!(error.primary, Some(musicalqlang::Span { start: tap, end: tap + 3 }));
            assert_eq!(error.related.len(), 1);
            assert_eq!(error.related[0].span, musicalqlang::Span { start: history, end: history + 7 });
            let label = format!("{profile}-{kind}");
            let json = invoke(&format!("{label}-json"), source, profile, &[], true);
            assert_eq!(json.status.code(), Some(1));
            assert!(json.stdout.is_empty());
            assert_eq!(String::from_utf8(json.stderr).unwrap().trim_end(),
                       musicalqcompiler::diagnostics::check_json(Some(&error)));
            let human = invoke(&format!("{label}-human"), source, profile, &[], false);
            assert_eq!(human.status.code(), Some(1));
            assert!(human.stdout.is_empty());
            assert_eq!(String::from_utf8(human.stderr).unwrap().trim_end(), format!("error: {error}"));
        }
    }

    let setup = invoke("setup-json", &quiet, "processing", &[], true);
    let human = invoke("setup-human", &quiet, "processing", &[], false);
    assert_eq!(setup.status.code(), Some(1));
    assert_eq!(human.status.code(), Some(1));
    let body = String::from_utf8(setup.stderr).unwrap();
    assert!(body.contains("\"code\":\"MQC-P0000\"") && body.contains("\"phase\":\"processing\"")
            && body.contains("\"primary\":null"));
    assert!(String::from_utf8(human.stderr).unwrap().starts_with("error: "));
    for (profile, source, select) in [
        ("processing", &completion, &[][..]),
        ("processing-legacy-events", &legacy, &["--processor", "Parent"][..]),
    ] {
        for (label, bound, status) in [
            ("accepted", &[][..], 0),
            ("violation", &["--analysis-frames", "4097"][..], 1),
        ] {
            let args = [select, bound].concat();
            let json = invoke(&format!("{profile}-{label}-json"), source, profile, &args, true);
            let human = invoke(&format!("{profile}-{label}-human"), source, profile, &args, false);
            assert_eq!(json.status.code(), Some(status));
            assert_eq!(human.status.code(), Some(status));
            assert_eq!(json.stdout, human.stdout);
            assert_eq!(json.stderr, human.stderr);
            let report = if status == 0 { json.stdout } else { json.stderr };
            assert!(String::from_utf8(report).unwrap().contains("\"schema\":\"musicalqcompiler.processing\""));
        }
    }
}
