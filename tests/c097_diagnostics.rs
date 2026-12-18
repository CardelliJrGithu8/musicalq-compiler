use musicalqcompiler::{compile, compile_diagnostic, diagnostics::{self, Diagnostic, Related}, plan::Plan};
use musicalqlang::{ir::Op, Span};
use std::{fs, path::{Path, PathBuf}, process::Command};

const VALID: &str = "processor Valid { output y: sample; process { y = 0.0; } }";
const FRONTEND_ERROR: &str = "processor Broken { output y: sample; process { y = missing; } }";
const DELAY: &str = "processor Unsupported { input x: f32; delay history: f32[8]; output y: f32; process { y = tap(history, 1.0); history <- x; } }";
const WRITE_ONLY: &str = "processor WriteOnly { input x: f32; delay history: f32[1025]; output y: f32; process { y = x; history <- x; } }";
const DELAY_MESSAGE: &str = "unsupported compiler feature: delay lowering; no backend fallback";

#[test]
fn c362_public_build_admission_diagnostics_use_actual_factory_checks() {
    let root = std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C362/review-01/local"))
        .join("public-admission");
    fs::create_dir_all(root.join("lib")).unwrap();
    let imported = "\u{feff}// café λ\r\nexport processor Child { input x: sample;\r\n    delay history: sample[8]; output y: sample;\r\n    process { y = tap(history, 1.0); history <- x; }\r\n}\r\n";
    let dependency = root.join("lib/child.aud");
    fs::write(&dependency, imported).unwrap();
    let root_source = root.join("entry.aud");
    fs::write(&root_source, "import \"lib/child.aud\" as Lib;\nprocessor Root { input x: sample; node child: Lib.Child; output y: sample; process { y = child(x); } }\n").unwrap();
    let tap = root.join("standalone.aud");
    fs::write(&tap, DELAY).unwrap();
    let channels = root.join("channels.aud");
    fs::write(&channels, "processor Stereo { input l: sample; input r: sample; output a: sample; output b: sample; process { a = l; b = r; } }").unwrap();
    let tables = root.join("tables.aud");
    fs::write(&tables, "table wave: f32[2] = [1.0, 0.5]; processor Table { output y: sample; process { y = table_read(wave, 0); } }").unwrap();
    let gain = root.join("valid.aud");
    fs::write(&gain, VALID).unwrap();

    let run = |label: &str, source: &Path, backend: &str, options: &[&str], json: bool, cache: Option<&Path>, tools: Option<&Path>| {
        let out = root.join(format!("{label}-out"));
        let mut command = Command::new(env!("CARGO_BIN_EXE_audioc"));
        command.arg("build").arg(source).args(["--abi", "public", "--backend", backend, "--out"]).arg(&out)
            .args(options);
        if json { command.args(["--diagnostics", "json"]); }
        if let Some(cache) = cache { command.arg("--cache").arg(cache); }
        if let Some(tools) = tools { command.env("MUSICALQ_LLVM_BIN", tools); }
        let output = command.output().unwrap();
        fs::write(root.join(format!("{label}.stdout")), &output.stdout).unwrap();
        fs::write(root.join(format!("{label}.stderr")), &output.stderr).unwrap();
        (out, output)
    };
    let cases = [
        ("imported-llvm", &root_source, &dependency, imported, "llvm", "MQC-B0001", true),
        ("imported-native", &root_source, &dependency, imported, "native", "MQC-B0003", true),
        ("standalone-llvm", &tap, &tap, DELAY, "llvm", "MQC-B0001", true),
        ("standalone-native", &tap, &tap, DELAY, "native", "MQC-B0003", true),
        ("channels-llvm", &channels, &channels, "", "llvm", "MQC-B0002", false),
        ("channels-native-compact", &channels, &channels, "", "native", "MQC-B0004", false),
        ("tables-legacy", &tables, &tables, "", "llvm", "MQC-B0005", false),
    ];
    for (label, source, origin, raw, backend, code, located) in cases {
        let options: &[&str] = if label == "channels-native-compact" { &["--public-storage", "compact"] } else { &[] };
        let byte_range = |span: Option<Span>| span.map(|span| format!("{{\"start\":{},\"end\":{}}}", span.start, span.end))
            .unwrap_or_else(|| "null".to_owned());
        for cached in [false, true] {
            let prefix = format!("{label}-{}", if cached { "cached" } else { "direct" });
            let cache = root.join(format!("{prefix}-cache"));
            let (out, diagnostic) = run(&prefix, source, backend, options, true, cached.then_some(cache.as_path()), None);
            assert_eq!(diagnostic.status.code(), Some(1), "{prefix}");
            assert!(diagnostic.stdout.is_empty());
            assert!(!out.exists() && !cache.exists(), "{prefix}: admission touched outputs");
            let report = String::from_utf8(diagnostic.stderr).unwrap();
            assert!(report.contains("\"phase\":\"public-admission\"") && report.contains(&format!("\"code\":\"{code}\"")), "{report}");
            let path = origin.to_string_lossy().replace('\\', "\\\\");
            assert!(report.contains(&format!("\"source_path\":\"{path}\"")), "{report}");
            let expected_primary = located.then(|| {
                let start = raw.find("tap(").unwrap();
                Span { start, end: start + 3 }
            });
            assert!(report.contains(&format!("\"primary\":{}", byte_range(expected_primary))), "{report}");
            if located {
                let start = raw.find("history:").unwrap();
                assert!(report.contains(&format!("\"span\":{}", byte_range(Some(Span { start, end: start + 7 })))), "{report}");
            }
        }
        let (_, human) = run(&format!("{label}-human"), source, backend, options, false, None, None);
        assert_eq!(human.status.code(), Some(1));
        let message = String::from_utf8(human.stderr).unwrap();
        assert!(message.starts_with("error: ") && !message.contains("musicalqcompiler.diagnostics"), "{message}");
    }
    let (out, opt) = run("generic-opt", &gain, "llvm", &["--llvm-opt", "2"], true, None, None);
    assert_eq!(opt.status.code(), Some(1));
    assert!(!out.exists());
    assert_eq!(String::from_utf8(opt.stderr).unwrap().trim_end(), "error: LLVM optimization must be 0 or 3");
    let completion = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/development/C035/fixtures/computed.aud");
    let (out, unsupported) = run("generic-completion", &completion, "llvm", &[], true, None, None);
    assert_eq!(unsupported.status.code(), Some(1));
    assert!(!out.exists());
    let report = String::from_utf8(unsupported.stderr).unwrap();
    assert!(report.contains("\"code\":\"MQC-B0000\"") && report.contains("\"primary\":null"));

    let cache = root.join("valid-cache");
    let flags = ["--public-storage", "ssa"];
    let mut original = None;
    for (label, json, selected_cache) in [
        ("ring-human", false, None), ("ring-json", true, None),
        ("ring-cache-cold", true, Some(cache.as_path())), ("ring-cache-warm", true, Some(cache.as_path())),
    ] {
        let (out, built) = run(label, &root_source, "llvm", &flags, json, selected_cache, None);
        assert!(built.status.success(), "{label}: {}", String::from_utf8_lossy(&built.stderr));
        let image = fs::read(out.join("public-llvm.dll")).unwrap();
        let comparison: &Vec<u8> = original.get_or_insert_with(|| image.clone());
        assert_eq!(comparison, &image, "{label}");
        if label.ends_with("-warm") {
            assert!(String::from_utf8(built.stdout).unwrap().contains("cache: hit;"));
        }
    }

    let absent_tools = root.join("empty-tools");
    fs::create_dir(&absent_tools).unwrap();
    let (out, tool_error) = run("after-admission", &gain, "native", &[], true, None, Some(&absent_tools));
    assert_eq!(tool_error.status.code(), Some(1));
    assert!(String::from_utf8(tool_error.stderr).unwrap().starts_with("error: "));
    assert!(out.join("public-native.build-state.json").is_file());
}

fn frontend_error(source: &str, entry: Option<&str>, path: &str) -> Diagnostic {
    let original = musicalqlang::compile(source, entry).unwrap_err();
    let legacy = compile(source, entry).unwrap_err();
    let diagnostic = compile_diagnostic(source, entry, path).unwrap_err();
    assert_eq!(legacy, original.diagnostic("source", source));
    assert_eq!(diagnostic.code, "MQC-F0001");
    assert_eq!(diagnostic.severity, "error");
    assert_eq!(diagnostic.phase, "frontend");
    assert_eq!(diagnostic.source_path, path);
    assert_eq!(diagnostic.message, original.message);
    assert_eq!(diagnostic.primary, Some(original.span));
    assert!(diagnostic.related.is_empty());
    diagnostic
}

#[test]
fn legacy_and_frontend_diagnostics_agree() {
    let legacy = compile(VALID, None).unwrap();
    let structured = compile_diagnostic(VALID, None, "valid.aud").unwrap();
    assert_eq!(legacy.name, "Valid");
    assert_eq!(structured.dump(), legacy.dump());
    assert_eq!(compile_diagnostic(VALID, Some("Valid"), "selected.aud").unwrap().dump(), legacy.dump());
    frontend_error("processor Broken { output y: sample; process { y = ; } }", None, "syntax.aud");
    frontend_error(VALID, Some("Absent"), "entry.aud");
    let diagnostic = frontend_error(FRONTEND_ERROR, None, "C:\\sources\\quoted\"é.aud");
    let start = FRONTEND_ERROR.find("missing").unwrap();
    assert_eq!(diagnostic.primary, Some(Span { start, end: start + "missing".len() }));
    println!("C097_JSON_FRONTEND={}", diagnostics::check_json(Some(&diagnostic)));
}

#[test]
fn delay_diagnostics_select_use_and_declaration() {
    for (source, tapped) in [(DELAY, true), (WRITE_ONLY, false)] {
        let program = musicalqlang::compile(source, None).unwrap();
        let diagnostic = compile_diagnostic(source, None, "delay.aud").unwrap_err();
        let expected = if tapped {
            let node = program.nodes.iter().find(|node| matches!(node.op, Op::Tap(..))).unwrap();
            let start = source.find("tap(").unwrap();
            assert_eq!(node.span, Span { start, end: start + 3 });
            node.span
        } else {
            assert!(!program.nodes.iter().any(|node| matches!(node.op, Op::Tap(..))));
            program.delay_writes[0].span
        };
        assert_eq!(compile(source, None).unwrap_err(), DELAY_MESSAGE);
        assert_eq!(Plan::lower(&program).unwrap_err(), DELAY_MESSAGE);
        assert_eq!(diagnostic.code, "MQC-L0001");
        assert_eq!(diagnostic.severity, "error");
        assert_eq!(diagnostic.phase, "lowering");
        assert_eq!(diagnostic.message, DELAY_MESSAGE);
        assert_eq!(diagnostic.source_path, "delay.aud");
        assert_eq!(diagnostic.primary, Some(expected));
        assert_eq!(diagnostic.related.len(), 1);
        assert_eq!(diagnostic.related[0].span, program.delays[0].span);
        assert_eq!(diagnostic.related[0].message, format!("delay '{}' declared here", program.delays[0].name));
        let declaration = diagnostic.related[0].span;
        assert_eq!(&source[declaration.start..declaration.end], "history");
        if tapped {
            println!("C097_JSON_DELAY={}", diagnostics::check_json(Some(&diagnostic)));
        }
    }
}

#[test]
fn lowering_precedence_and_unavailable_spans_are_preserved() {
    let mut program = musicalqlang::compile(DELAY, None).unwrap();
    program.outputs[0].node = program.nodes.len();
    let diagnostic = Plan::lower_diagnostic(&program, "malformed-ir.aud").unwrap_err();
    assert_eq!(Plan::lower(&program).unwrap_err(), "invalid compiler Program value/output bound");
    assert_eq!(diagnostic.message, "invalid compiler Program value/output bound");
    assert_eq!(diagnostic.code, "MQC-L0000");
    assert_eq!(diagnostic.phase, "lowering");
    assert_eq!(diagnostic.primary, None);
    assert!(diagnostic.related.is_empty());
    println!("C097_JSON_UNLOCATED={}", diagnostics::check_json(Some(&diagnostic)));

    let source = format!("table held: f32[1] = [1.0];\n{DELAY}");
    let mut program = musicalqlang::compile(&source, None).unwrap();
    assert_eq!(program.tables.len(), 1);
    program.tables[0].elements[0] = 0x7f80_0000;
    let diagnostic = Plan::lower_diagnostic(&program, "table-before-delay.aud").unwrap_err();
    assert_eq!(Plan::lower(&program).unwrap_err(), "invalid plan table word: expected finite normal f32 or signed zero");
    assert_eq!(diagnostic.message, "invalid plan table word: expected finite normal f32 or signed zero");
    assert_eq!(diagnostic.code, "MQC-L0000");
    assert_eq!(diagnostic.primary, None);
    assert!(diagnostic.related.is_empty());

    let source = DELAY.replace("history <- x", "history <- missing");
    let diagnostic = frontend_error(&source, None, "frontend-before-delay.aud");
    let start = source.find("missing").unwrap();
    assert_eq!(diagnostic.primary, Some(Span { start, end: start + 7 }));
}

#[test]
fn frontend_spans_use_utf8_bytes_with_lf_crlf_and_tabs() {
    for newline in ["\n", "\r\n"] {
        let source = format!("// café λ{newline}processor Unicode {{{newline}\toutput y: sample;{newline}\tprocess {{ y = missing; }}{newline}}}");
        let diagnostic = frontend_error(&source, None, "é\\span.aud");
        let start = source.find("missing").unwrap();
        assert!(source[..start].chars().count() < start);
        assert_eq!(diagnostic.primary, Some(Span { start, end: start + 7 }));
        let span = diagnostic.primary.unwrap();
        assert_eq!(&source[span.start..span.end], "missing");
    }
}

#[test]
fn json_escapes_and_check_envelopes_are_deterministic() {
    let diagnostic = Diagnostic {
        code: "MQC-F0001",
        severity: "error",
        phase: "frontend",
        source_path: "C:\\root\\\"é\"\tfile.aud".into(),
        message: "line1\nline2\r\t\u{0}\u{08}\u{0c}\"\\🙂".into(),
        primary: Some(Span { start: 5, end: 9 }),
        related: vec![Related { message: "decl\n\t\"é\"\\".into(), span: Span { start: 0, end: 4 } }],
    };
    let expected = r#"{"code":"MQC-F0001","severity":"error","phase":"frontend","source_path":"C:\\root\\\"é\"\tfile.aud","message":"line1\nline2\r\t\u0000\b\f\"\\🙂","primary":{"start":5,"end":9},"related":[{"message":"decl\n\t\"é\"\\","span":{"start":0,"end":4}}]}"#;
    let object = diagnostic.json();
    assert_eq!(object, expected);
    assert_eq!(object, diagnostic.json());
    let envelope = diagnostics::check_json(Some(&diagnostic));
    assert_eq!(envelope, format!("{{\"schema\":\"musicalqcompiler.diagnostics\",\"version\":1,\"ok\":false,\"diagnostics\":[{object}]}}"));
    let success = diagnostics::check_json(None);
    assert_eq!(success, r#"{"schema":"musicalqcompiler.diagnostics","version":1,"ok":true,"diagnostics":[]}"#);
    println!("C097_JSON_ESCAPE={object}");
    println!("C097_JSON_ESCAPE_ENVELOPE={envelope}");
    println!("C097_JSON_SUCCESS={success}");
}
