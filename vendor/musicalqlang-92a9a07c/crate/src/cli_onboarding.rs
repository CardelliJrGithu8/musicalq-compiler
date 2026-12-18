use musicalqlang::backend::{
    check_version, json_string, LLVM_VERSION, TARGET, TARGET_CPU, TARGET_FEATURES,
};
use std::{env, ffi::OsString};

pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

struct ToolCheck {
    name: &'static str,
    result: Result<(), String>,
}

const BACKEND: &str = "language-llvm";
const PACKAGE_VERSION: &str = env!("CARGO_PKG_VERSION");
const CAPABILITIES_SCHEMA: &str = "musicalqlang.capabilities/1";

struct JsonReport {
    command: &'static str,
    source_argument: bool,
    options: &'static [&'static str],
    schema: &'static str,
    failure_only: bool,
}

impl JsonReport {
    fn encode(&self) -> String {
        let options = self
            .options
            .iter()
            .map(|option| json_string(option))
            .collect::<Vec<_>>()
            .join(",");
        let (stream, when) = if self.failure_only {
            ("stderr", "failure")
        } else {
            ("stdout", "result")
        };
        format!(
            "{{\"command\":{},\"source_argument\":{},\"options\":[{options}],\"schema\":{},\"stream\":\"{stream}\",\"when\":\"{when}\"}}",
            json_string(self.command), self.source_argument, json_string(self.schema),
        )
    }
}

pub fn requested(args: &[OsString]) -> bool {
    args.first().is_some_and(|command| {
        command == "--version" || command == "doctor" || command == "capabilities"
    })
}

fn native_host_supported() -> bool {
    cfg!(all(target_os = "windows", target_arch = "x86_64"))
}

fn identity() -> String {
    let executable = env::current_exe()
        .ok()
        .map(|path| json_string(&path.to_string_lossy()))
        .unwrap_or_else(|| "null".into());
    format!(
        "\"compiler\":\"MusicalQLang\",\"package_version\":{},\"backend\":{},\"target\":{},\"target_cpu\":{},\"target_features\":{},\"required_llvm_version\":{},\"executable\":{executable},\"host_os\":{},\"host_arch\":{},\"native_host_supported\":{}",
        json_string(PACKAGE_VERSION),
        json_string(BACKEND),
        json_string(TARGET),
        json_string(TARGET_CPU),
        json_string(TARGET_FEATURES),
        json_string(LLVM_VERSION),
        json_string(env::consts::OS),
        json_string(env::consts::ARCH),
        native_host_supported(),
    )
}

fn unverified() -> &'static str {
    "\"native_build_verified\":false,\"native_execution_verified\":false,\"device_or_daw_verified\":false"
}

fn capabilities(args: &[OsString]) -> Output {
    let valid = args.len() == 2 && args[1] == "--json";
    if !valid && !args.iter().any(|arg| arg == "--json") {
        return Output {
            stdout: String::new(),
            stderr: "usage: audioc capabilities --json\n".into(),
            exit_code: 1,
        };
    }
    let (status, reports, diagnostics) = if valid {
        let mut reports = Vec::new();
        for (command, schema) in [
            ("--version", "musicalqlang.version/1"),
            ("doctor", "musicalqlang.doctor/1"),
            ("capabilities", CAPABILITIES_SCHEMA),
        ] {
            reports.push(JsonReport {
                command,
                source_argument: false,
                options: &["--json"],
                schema,
                failure_only: false,
            });
        }
        for (command, options, schema) in [
            ("check", &["--format", "json"][..], "musicalqlang.check/1"),
            (
                "definition",
                &["--source-root", "DIR", "--offset", "RAW_BYTE", "--format", "json"][..],
                musicalqlang::agent_check::DEFINITION_SCHEMA,
            ),
            (
                "references",
                &["--source-root", "DIR", "--offset", "RAW_BYTE", "--format", "json"][..],
                musicalqlang::agent_check::REFERENCES_SCHEMA,
            ),
            (
                "references",
                &["--source-root", "DIR", "--offset", "RAW_BYTE", "--format", "json", "--entry", "ENTRY.aud"][..],
                musicalqlang::agent_check::REFERENCES_SCHEMA,
            ),
            (
                "rename-preview",
                &["--source-root", "DIR", "--offset", "RAW_BYTE", "--new-name", "NAME", "--format", "json"][..],
                musicalqlang::agent_check::RENAME_PREVIEW_SCHEMA,
            ),
            (
                "rename-preview",
                &["--source-root", "DIR", "--offset", "RAW_BYTE", "--new-name", "NAME", "--format", "json", "--entry", "ENTRY.aud"][..],
                musicalqlang::agent_check::RENAME_PREVIEW_SCHEMA,
            ),
            (
                "interface",
                &["--format", "json", "--interface-version", "1"][..],
                "musicalqlang.interface/1",
            ),
            (
                "interface",
                &["--format", "json", "--interface-version", "2"][..],
                "musicalqlang.interface/2",
            ),
            (
                "interface",
                &["--format", "json", "--interface-version", "3"][..],
                "musicalqlang.interface/3",
            ),
            (
                "format",
                &["--check", "--format", "json"][..],
                "musicalqlang.format/1",
            ),
            (
                "format",
                &["--preview", "--format", "json"][..],
                "musicalqlang.format/1",
            ),
        ] {
            reports.push(JsonReport {
                command,
                source_argument: true,
                options,
                schema,
                failure_only: false,
            });
        }
        for command in ["build", "render"] {
            reports.push(JsonReport {
                command,
                source_argument: true,
                options: &["--diagnostics", "json"],
                schema: "musicalqlang.execution-diagnostics/1",
                failure_only: true,
            });
        }
        (
            "ok",
            reports
                .iter()
                .map(JsonReport::encode)
                .collect::<Vec<_>>()
                .join(","),
            String::new(),
        )
    } else {
        (
            "error",
            String::new(),
            json_string("usage: audioc capabilities --json"),
        )
    };
    Output {
        stdout: format!(
            "{{\"schema\":\"{CAPABILITIES_SCHEMA}\",\"status\":\"{status}\",{},\"reports\":[{reports}],\"diagnostics\":[{diagnostics}],{},\"truncated\":false}}\n",
            identity(), unverified(),
        ),
        stderr: String::new(),
        exit_code: i32::from(!valid),
    }
}

fn invalid(args: &[OsString], json: bool, message: &str) -> Output {
    let schema = if args.first().is_some_and(|command| command == "--version") {
        "musicalqlang.version/1"
    } else {
        "musicalqlang.doctor/1"
    };
    let usage = "usage: audioc --version [--json] | audioc doctor [--json]";
    if json {
        Output {
            stdout: format!(
                "{{\"schema\":{},\"status\":\"error\",{},\"checks\":[],\"diagnostics\":[{}],{},\"truncated\":false}}\n",
                json_string(schema),
                identity(),
                json_string(&format!("{message}; {usage}")),
                unverified(),
            ),
            stderr: String::new(),
            exit_code: 1,
        }
    } else {
        Output {
            stdout: String::new(),
            stderr: format!("{message}\n{usage}\n"),
            exit_code: 1,
        }
    }
}

fn version(json: bool) -> Output {
    let stdout = if json {
        format!(
            "{{\"schema\":\"musicalqlang.version/1\",\"status\":\"ok\",{},{},\"truncated\":false}}\n",
            identity(),
            unverified(),
        )
    } else {
        format!(
            "MusicalQLang {PACKAGE_VERSION}\nBackend: {BACKEND}\nNative target: {TARGET}\nNative tools: LLVM {LLVM_VERSION} (clang and lld-link)\n"
        )
    };
    Output {
        stdout,
        stderr: String::new(),
        exit_code: 0,
    }
}

fn doctor(json: bool) -> Output {
    let checks = [
        ToolCheck {
            name: "clang",
            result: check_version("clang", "clang version"),
        },
        ToolCheck {
            name: "lld-link",
            result: check_version("lld-link", "LLD"),
        },
    ];
    let supported = native_host_supported();
    let ready = supported && checks.iter().all(|check| check.result.is_ok());
    let remedy = format!(
        "Make official LLVM {LLVM_VERSION} clang and lld-link available on PATH, then run audioc doctor again. Source check and inspect do not require LLVM."
    );
    let host_error = "Native compilation currently requires Windows x64; source check and inspect remain available.";
    let stdout = if json {
        let tools = checks
            .iter()
            .map(|check| {
                let (status, diagnostic) = match &check.result {
                    Ok(()) => ("ok", "null".into()),
                    Err(error) => ("error", json_string(error)),
                };
                format!(
                    "{{\"tool\":{},\"required_version\":{},\"status\":{},\"diagnostic\":{diagnostic}}}",
                    json_string(check.name),
                    json_string(LLVM_VERSION),
                    json_string(status),
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let mut diagnostics = Vec::new();
        if !supported {
            diagnostics.push(json_string(host_error));
        }
        if checks.iter().any(|check| check.result.is_err()) {
            diagnostics.push(json_string(&remedy));
        }
        format!(
            "{{\"schema\":\"musicalqlang.doctor/1\",\"status\":{}, {},\"checks\":[{tools}],\"diagnostics\":[{}],\"source_checking_requires_llvm\":false,\"rust_toolchain_required\":false,\"msvc_toolchain_required\":false,{},\"truncated\":false}}\n",
            json_string(if ready { "ok" } else { "error" }),
            identity(),
            diagnostics.join(","),
            unverified(),
        )
    } else {
        let mut report = format!(
            "MusicalQLang {PACKAGE_VERSION} dependency check\nBackend: {BACKEND}\nNative target: {TARGET}\n"
        );
        for check in &checks {
            match &check.result {
                Ok(()) => report.push_str(&format!(
                    "{}: LLVM {LLVM_VERSION} version accepted\n",
                    check.name
                )),
                Err(error) => report.push_str(&format!("{}: {error}\n", check.name)),
            }
        }
        if !supported {
            report.push_str(&format!("{host_error}\n"));
        }
        if checks.iter().any(|check| check.result.is_err()) {
            report.push_str(&format!("{remedy}\n"));
        }
        report.push_str("Prebuilt audioc does not require Rust or MSVC tools for this native pipeline.\nThis command checks dependencies only; it does not compile or execute audio, test a device, or validate a DAW plug-in.\n");
        report
    };
    Output {
        stdout,
        stderr: String::new(),
        exit_code: i32::from(!ready),
    }
}

pub fn execute(args: &[OsString]) -> Output {
    if args
        .first()
        .is_some_and(|command| command == "capabilities")
    {
        return capabilities(args);
    }
    let json = args.iter().any(|argument| argument == "--json");
    if args.len() > 2 || args.get(1).is_some_and(|argument| argument != "--json") {
        return invalid(args, json, "unsupported CLI discovery arguments");
    }
    if args.first().is_some_and(|command| command == "--version") {
        version(json)
    } else {
        doctor(json)
    }
}
