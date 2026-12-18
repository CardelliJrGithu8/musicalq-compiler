use musicalqlang::{
    agent_check::ExecutionDiagnostics,
    backend::{
        check_artifact_name, remove_stale_artifacts, Backend, Llvm, LlvmPerFrame,
        SampleBankBackend, ScratchBackend, ARTIFACT_SUFFIXES, CLI_SUFFIXES, EVENT_CAPACITY,
    },
    bench::{bench_names, bench_report, Comparison, Options},
    host::{write_wav, write_wav_channels, Event, Module},
    ir::{Program, MAX_CHANNELS},
    rate_profile::NativeRateProfile,
    source_modules::{load_module, FilesystemProvider},
};
use std::{
    env, fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

mod cli_onboarding;

#[path = "../tools/preset_store.rs"]
#[allow(dead_code)]
mod preset_store;

#[path = "../tools/automation_store.rs"]
#[allow(dead_code)]
mod automation_store;

#[path = "../tools/build_receipt.rs"]
#[allow(dead_code)]
mod build_receipt;

#[global_allocator]
static ALLOCATOR: musicalqlang::accounting::TrackingAllocator =
    musicalqlang::accounting::TrackingAllocator;

const LOCK_TIMEOUT: Duration = Duration::from_secs(120);

fn lock(path: &Path, quiet: bool) -> Result<fs::File, String> {
    let start = Instant::now();
    let mut announced = false;
    loop {
        let mut options = fs::OpenOptions::new();
        options.read(true).write(true).create(true);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
        match options.open(path) {
            Ok(file) => return Ok(file),
            Err(e) if e.raw_os_error() == Some(32) => {
                if start.elapsed() >= LOCK_TIMEOUT {
                    return Err(format!(
                        "gave up after {} s waiting for {}: another audioc build, render or bench writing the same artifacts in this --dir still holds it",
                        LOCK_TIMEOUT.as_secs(),
                        path.display()
                    ));
                }
                if !announced && !quiet {
                    eprintln!(
                        "waiting for {}: another audioc build, render or bench writing the same artifacts in this --dir is running",
                        path.display()
                    );
                    announced = true;
                }
                thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("cannot open lock {}: {e}", path.display())),
        }
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((std::path::absolute(a), std::path::absolute(b)), (Ok(a), Ok(b)) if a.as_os_str().eq_ignore_ascii_case(b.as_os_str()))
        || matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

fn refuse_out_over_build_file(out: &Path, dir: &Path, name: &str, flag: &str) -> Result<(), String> {
    for suffix in ARTIFACT_SUFFIXES
        .iter()
        .chain(&CLI_SUFFIXES)
        .filter(|suffix| **suffix != ".wav")
    {
        let path = dir.join(format!("{name}{suffix}"));
        if same_file(out, &path) {
            return Err(format!(
                "{flag} {} is {}, a file of this build; choose another {flag}",
                out.display(),
                path.display()
            ));
        }
    }
    Ok(())
}

fn render_frames(seconds: f64, sample_rate: u32, block: usize) -> Result<usize, String> {
    if !seconds.is_finite() || seconds <= 0.0 || seconds > 600.0 {
        return Err("duration must be finite and in (0, 600] seconds".into());
    }
    if !(8000..=192000).contains(&sample_rate) || !(1..=4096).contains(&block) {
        return Err("sample rate 8000..192000 and block size 1..4096 required".into());
    }
    let frames = (seconds * sample_rate as f64).round() as usize;
    if frames == 0 {
        return Err(format!(
            "{seconds} s at {sample_rate} Hz rounds to zero frames; nothing to render"
        ));
    }
    Ok(frames)
}

fn check_events(
    events: &[(usize, u32, f32)],
    frames: usize,
    parameter_count: usize,
    block: usize,
    capacity: usize,
) -> Result<(), String> {
    for &(frame, index, _) in events {
        if frame >= frames || index as usize >= parameter_count {
            return Err(format!(
                "event at frame {frame} for parameter {index} is outside the render"
            ));
        }
    }
    let mut first = 0;
    while first < events.len() {
        let start = events[first].0 / block * block;
        let last = events[first..]
            .iter()
            .take_while(|e| e.0 < start + block)
            .count();
        if last > capacity {
            return Err(format!(
                "{last} events in the block at frame {start} exceed the capacity {capacity}"
            ));
        }
        first += last;
    }
    Ok(())
}

fn resolve_parameter(program: &Program, selector: &str) -> Result<u32, String> {
    let prefix = format!("{}.", program.name);
    if let Ok(index) = selector.parse::<u32>() {
        if (index as usize) < program.params.len() {
            return Ok(index);
        }
    } else if let Some(index) = program
        .params
        .iter()
        .position(|slot| slot.name == selector)
        .or_else(|| {
            program
                .params
                .iter()
                .position(|slot| slot.name.strip_prefix(&prefix) == Some(selector))
        })
    {
        return Ok(index as u32);
    }
    let available = program
        .params
        .iter()
        .enumerate()
        .map(|(index, slot)| format!("{index}={}", slot.name))
        .collect::<Vec<_>>()
        .join(", ");
    let available = if available.is_empty() {
        "(none)"
    } else {
        &available
    };
    let problem = if selector.parse::<u32>().is_ok() {
        format!("invalid parameter index {selector}")
    } else {
        format!("unknown parameter '{selector}'")
    };
    Err(format!("{problem}; available parameters: {available}"))
}

fn execute(args: &[String], mut diagnostics: Option<&mut ExecutionDiagnostics>) -> Result<(), String> {
    if args.is_empty() || args[0] == "--help" {
        println!("MusicalQLang native compiler\naudioc check|inspect|build|render|bench SOURCE.aud [--source-root ROOT] [--processor NAME] [--no-audio-opt|--disable-pass dce] [--llvm-opt 0|3] [--lowering hoisted|per-frame] [--dir DIR]\ninspect: --ir or --llvm\nbuild: --emit obj|dll [--require-events]\nrender: --seconds N --sample-rate N --block N [--out PATH, default DIR/NAME.wav] [--preset PRESET.audpreset] [--automation FILE.audautomation] [--param KEY=VALUE] [--event FRAME:KEY=VALUE] [--require-events]\nKEY: numeric index, full parameter name or entry-relative name\nbench: --reference gain|leaky [--rounds N] [--seed N] [--compare dce|lowering|dlls] [--baseline-dll PATH --candidate-dll PATH (with --compare dlls)]\nNative backend: LLVM 22.1.8, Windows x64 only");
        return Ok(());
    }
    if args.len() < 2 {
        return Err("expected command and source path".into());
    }
    let command = &args[0];
    if !["check", "inspect", "build", "render", "bench"].contains(&command.as_str()) {
        return Err(format!("unsupported command '{command}'"));
    }
    let source_path = Path::new(&args[1]);
    if let Some(report) = diagnostics.as_deref_mut() { report.phase("source"); }
    let size = fs::metadata(source_path)
        .map_err(|e| {
            let message = format!("{}: {e}", source_path.display());
            if let Some(report) = diagnostics.as_deref_mut() { report.error("io", &message); }
            message
        })?
        .len();
    if size > 1_000_000 {
        return Err(format!(
            "{}: error: source exceeds 1 MB bound ({size} bytes, not read)",
            source_path.display()
        ));
    }
    if let Some(report) = diagnostics.as_deref_mut() { report.phase("arguments"); }
    let mut processor = None;
    let mut source_root: Option<&Path> = None;
    let mut opt = true;
    let mut llvm_opt = 3;
    let mut dir = PathBuf::from("artifacts");
    let mut emit = "obj";
    let mut llvm = false;
    let mut seconds = 3.0f64;
    let mut sample_rate = 48000u32;
    let mut block = 256usize;
    let mut out: Option<PathBuf> = None;
    let mut preset: Option<PathBuf> = None;
    let mut automation: Option<PathBuf> = None;
    let mut params: Vec<(String, f32)> = Vec::new();
    let mut events: Vec<(usize, String, f32)> = Vec::new();
    let mut reference = None;
    let mut rounds = 9usize;
    let mut per_frame = false;
    let mut compare_lowering = false;
    let mut compare_dlls = false;
    let mut seed = 1u64;
    let mut baseline_dll: Option<PathBuf> = None;
    let mut candidate_dll: Option<PathBuf> = None;
    let mut require_events = false;
    let mut receipt_path = None;
    let mut rate_profile = None;
    let mut explicit_ir = false;
    let mut diagnostic_flag_seen = false;
    let mut i = 2;
    while i < args.len() {
        let flag = args[i].as_str();
        let allowed = match flag {
            "--processor" | "--source-root" | "--no-audio-opt" | "--disable-pass" => true,
            "--lowering" => matches!(command.as_str(), "inspect" | "build" | "render"),
            "--require-events" => matches!(command.as_str(), "build" | "render"),
            "--sample-rate-profile" => matches!(command.as_str(), "build" | "inspect"),
            "--llvm-opt" | "--dir" => matches!(command.as_str(), "build" | "render" | "bench"),
            "--ir" | "--llvm" => command == "inspect",
            "--emit" | "--build-receipt" => command == "build",
            "--diagnostics" => diagnostics.is_some(),
            "--seconds" | "--sample-rate" | "--block" | "--out" | "--param" | "--event"
            | "--preset" | "--automation" => command == "render",
            "--reference" | "--rounds" | "--compare" | "--seed" | "--baseline-dll"
            | "--candidate-dll" => command == "bench",
            _ => false,
        };
        if !allowed {
            return Err(format!("unsupported flag '{flag}' for {command}"));
        }
        if flag == "--no-audio-opt" {
            opt = false;
            i += 1;
            continue;
        }
        if flag == "--require-events" {
            require_events = true;
            i += 1;
            continue;
        }
        if flag == "--ir" {
            explicit_ir = true;
            i += 1;
            continue;
        }
        if flag == "--llvm" {
            llvm = true;
            i += 1;
            continue;
        }
        let value = args
            .get(i + 1)
            .ok_or_else(|| format!("missing value for {flag}"))?;
        match flag {
            "--diagnostics" if !diagnostic_flag_seen && value == "json" => diagnostic_flag_seen = true,
            "--diagnostics" => return Err("--diagnostics requires exactly one json value".into()),
            "--processor" => processor = Some(value.as_str()),
            "--source-root" if source_root.is_none() => source_root = Some(Path::new(value)),
            "--source-root" => return Err("--source-root may appear only once".into()),
            "--sample-rate-profile" if rate_profile.is_none() => {
                rate_profile = Some(NativeRateProfile::from_id(value).ok_or("sample-rate profile must be native-v1 or vst3-wide-v1")?);
            }
            "--sample-rate-profile" => return Err("--sample-rate-profile may appear only once".into()),
            "--disable-pass" if value == "dce" => opt = false,
            "--disable-pass" => return Err(format!("unknown pass '{value}'")),
            "--llvm-opt" => {
                llvm_opt = value.parse().map_err(|_| "invalid LLVM opt")?;
                if llvm_opt != 0 && llvm_opt != 3 {
                    return Err("LLVM opt must be 0 or 3".into());
                }
            }
            "--dir" => dir = value.into(),
            "--emit" => emit = value,
            "--build-receipt" if receipt_path.is_none() => receipt_path = Some(Path::new(value)),
            "--build-receipt" => return Err("--build-receipt may appear only once".into()),
            "--seconds" => seconds = value.parse().map_err(|_| "invalid duration")?,
            "--sample-rate" => sample_rate = value.parse().map_err(|_| "invalid sample rate")?,
            "--block" => block = value.parse().map_err(|_| "invalid block size")?,
            "--out" => out = Some(value.into()),
            "--preset" if preset.is_none() => preset = Some(value.into()),
            "--preset" => return Err("--preset may appear only once".into()),
            "--automation" if automation.is_none() => automation = Some(value.into()),
            "--automation" => return Err("--automation may appear only once".into()),
            "--reference" => reference = Some(value.as_str()),
            "--rounds" => rounds = value.parse().map_err(|_| "invalid round count")?,
            "--lowering" if value == "hoisted" => per_frame = false,
            "--lowering" if value == "per-frame" => per_frame = true,
            "--lowering" => return Err(format!("unknown lowering '{value}'")),
            "--compare" if value == "dce" => (compare_lowering, compare_dlls) = (false, false),
            "--compare" if value == "lowering" => (compare_lowering, compare_dlls) = (true, false),
            "--compare" if value == "dlls" => (compare_lowering, compare_dlls) = (false, true),
            "--seed" => seed = value.parse().map_err(|_| "invalid seed")?,
            "--baseline-dll" => baseline_dll = Some(value.into()),
            "--candidate-dll" => candidate_dll = Some(value.into()),
            "--compare" => return Err(format!("unknown comparison '{value}'")),
            "--event" => {
                let (frame, assignment) = value
                    .split_once(':')
                    .ok_or("event requires FRAME:KEY=VALUE")?;
                let (index, v) = assignment
                    .split_once('=')
                    .ok_or("event requires FRAME:KEY=VALUE")?;
                events.push((
                    frame.parse::<usize>().map_err(|_| "invalid event frame")?,
                    index.to_owned(),
                    v.parse::<f32>().map_err(|_| "invalid event value")?,
                ));
            }
            "--param" => {
                let (index, v) = value
                    .split_once('=')
                    .ok_or("parameter requires KEY=VALUE")?;
                params.push((
                    index.to_owned(),
                    v.parse::<f32>().map_err(|_| "invalid parameter value")?,
                ));
            }
            _ => return Err(format!("invalid flag '{flag}'")),
        }
        i += 2;
    }
    if rate_profile.is_some() && command == "inspect" && (!llvm || explicit_ir) {
        return Err("--sample-rate-profile requires inspect --llvm without --ir, or build".into());
    }
    let selected_profile = rate_profile.unwrap_or_default();
    let aud_source = source_path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("aud"));
    if receipt_path.is_some() && (emit != "dll" || !aud_source) {
        return Err("--build-receipt requires build --emit dll with an ordinary .aud module".into());
    }
    if let Some(report) = diagnostics.as_deref_mut() {
        report.select(processor, source_root);
        report.phase("source");
    }
    let (baseline, source_files, source_graph) = if aud_source {
        let root = source_root.unwrap_or_else(|| {
            source_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
        });
        let provider = FilesystemProvider::new(root).map_err(|error| {
            if let Some(report) = diagnostics.as_deref_mut() { report.provider_error(&error); }
            error.to_string()
        })?;
        if let Some(report) = diagnostics.as_deref_mut() { report.module_root(&provider); }
        let request = provider
            .entry_request(source_path)
            .map_err(|error| {
                if let Some(report) = diagnostics.as_deref_mut() { report.provider_error(&error); }
                error.to_string()
            })?;
        let bundle = match diagnostics.as_deref_mut() {
            Some(report) => report.load_module(&provider, &request)?,
            None => load_module(&provider, &request).map_err(|error| error.diagnostic())?,
        };
        let compilation = bundle.compile(processor).map_err(|error| {
            if let Some(report) = diagnostics.as_deref_mut() {
                report.module_error(&error, &request);
                error.message
            } else {
                error.diagnostic()
            }
        })?;
        if let Some(report) = diagnostics.as_deref_mut() {
            report.module_source(&compilation.dependencies.root_id, compilation.source_map.clone());
        }
        let canonical_root = root.canonicalize().map_err(|e| e.to_string())?;
        let files = compilation
            .dependencies
            .units
            .iter()
            .map(|u| {
                canonical_root
                    .join(&u.id)
                    .canonicalize()
                    .map_err(|e| e.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        (compilation.program, files, Some(compilation.dependencies.raw_graph_sha256))
    } else {
        if source_root.is_some() {
            return Err("--source-root requires a .aud entry".into());
        }
        let size = fs::metadata(source_path)
            .map_err(|e| format!("{}: {e}", source_path.display()))?
            .len();
        if size > 1_000_000 {
            return Err(format!(
                "{}: error: source exceeds 1 MB bound ({size} bytes, not read)",
                source_path.display()
            ));
        }
        let source = match diagnostics.as_deref_mut() {
            Some(report) => report.read_source(source_path)?,
            None => fs::read_to_string(source_path).map_err(|error| format!("{}: {error}", source_path.display()))?,
        };
        let program = musicalqlang::compile(&source, processor)
            .map_err(|error| {
                if let Some(report) = diagnostics.as_deref_mut() {
                    report.source_error(&error);
                    error.message
                } else {
                    error.diagnostic(&source_path.display().to_string(), &source)
                }
            })?;
        (
            program,
            vec![source_path.canonicalize().map_err(|e| e.to_string())?],
            None,
        )
    };
    let mut program = baseline.clone();
    let removed = if opt {
        program.eliminate_dead().map_err(|error| {
            if let Some(report) = diagnostics.as_deref_mut() { report.source_error(&error); }
            error.to_string()
        })?
    } else {
        0
    };
    if let Some(report) = diagnostics.as_deref_mut() { report.phase("setup"); }
    let sample_backend = SampleBankBackend { hoisted: !per_frame };
    let scratch_backend = ScratchBackend { hoisted: !per_frame };
    let resource_backend: Option<(&dyn Backend, &str)> = if program.sample_bank.is_some() {
        Some((&sample_backend, "sample-bank events"))
    } else if !program.scratch.is_empty() {
        Some((&scratch_backend, "owned scratch with events"))
    } else {
        None
    };
    if resource_backend.is_some() && selected_profile != NativeRateProfile::NativeV1 {
        return Err("source resources require the native-v1 sample-rate profile".into());
    }
    let mut preset_params = preset
        .as_ref()
        .map(|path| preset_store::Preset::load(path)?.resolve(&program))
        .transpose()?
        .unwrap_or_default();
    let params = params
        .into_iter()
        .map(|(selector, value)| resolve_parameter(&program, &selector).map(|index| (index, value)))
        .collect::<Result<Vec<_>, _>>()?;
    preset_params.extend(params);
    let params = preset_params;
    let cli_events = events
        .into_iter()
        .map(|(frame, selector, value)| {
            resolve_parameter(&program, &selector).map(|index| (frame, index, value))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut events = automation
        .as_ref()
        .map(|path| automation_store::Timeline::load(path)?.resolve(&program))
        .transpose()?
        .unwrap_or_default();
    events.extend(cli_events);
    match command.as_str() {
        "check" => println!(
            "checked {}: processor {}, {} operations, {} state bytes",
            source_path.display(),
            program.name,
            program.nodes.len(),
            program.state_bytes()
        ),
        "inspect" => print!(
            "{}",
            match (llvm, resource_backend, per_frame) {
                (true, Some((backend, _)), _) => backend.lower(&program)?,
                (true, None, true) => LlvmPerFrame.with_rate_profile(selected_profile).lower(&program)?,
                (true, None, false) => Llvm.with_rate_profile(selected_profile).lower(&program)?,
                (false, _, _) => program.dump(),
            }
        ),
        "build" | "render" => {
            if emit != "obj" && emit != "dll" {
                return Err("emit supports obj or dll".into());
            }
            let name = source_path
                .file_stem()
                .and_then(|v| v.to_str())
                .ok_or("source filename needs UTF-8")?;
            let render = command == "render";
            if render && resource_backend.is_some() {
                return Err("render requires an ordinary Program; source resources need the admitted resource host".into());
            }
            let frames = if render {
                render_frames(seconds, sample_rate, block)?
            } else {
                0
            };
            if render {
                for &(index, _) in &params {
                    if index as usize >= program.params.len() {
                        return Err(format!("invalid parameter index {index}"));
                    }
                }
                events.sort_by_key(|e| e.0);
                check_events(
                    &events,
                    frames,
                    program.params.len(),
                    block,
                    EVENT_CAPACITY as usize,
                )?;
            }
            let out = out.unwrap_or_else(|| dir.join(format!("{name}.wav")));
            let produced = (|| -> Result<(), String> {
                check_artifact_name(name)?;
                if let Some(path) = receipt_path {
                    if resource_backend.is_some() || program.completion.is_some() || program.host_time.bits() != 0 {
                        return Err("--build-receipt requires an ordinary .aud module".into());
                    }
                    if path.extension().and_then(|value| value.to_str()) != Some("json")
                        || path.file_name().and_then(|value| value.to_str()).is_none_or(|value| value.contains(':'))
                    {
                        return Err("build receipt requires a .json filename without colon".into());
                    }
                }
                let source_file = fs::canonicalize(source_path)
                    .map_err(|e| format!("{}: {e}", source_path.display()))?;
                let written = ARTIFACT_SUFFIXES
                    .iter()
                    .chain(&CLI_SUFFIXES)
                    .map(|suffix| dir.join(format!("{name}{suffix}")))
                    .chain(render.then(|| out.clone()));
                for path in written {
                    if automation
                        .as_ref()
                        .map(|input| preset_store::same_file_identity(input, &path))
                        .transpose()?
                        .unwrap_or(false)
                    {
                        return Err(format!(
                            "{} would overwrite automation input {}; choose another --dir or --out",
                            command,
                            path.display()
                        ));
                    }
                    if preset
                        .as_ref()
                        .map(|input| preset_store::same_file_identity(input, &path))
                        .transpose()?
                        .unwrap_or(false)
                    {
                        return Err(format!(
                            "{} would overwrite preset input {}; choose another --dir or --out",
                            command,
                            path.display()
                        ));
                    }
                    if fs::canonicalize(&path)
                        .is_ok_and(|p| p == source_file || source_files.contains(&p))
                    {
                        return Err(format!(
                            "{} would overwrite its own source {}; choose another --dir, --out or source name",
                            command,
                            path.display()
                        ));
                    }
                }
                if render {
                    refuse_out_over_build_file(&out, &dir, name, "--out")?;
                }
                if let Some((backend, _)) = resource_backend {
                    backend.lower(&program)?;
                } else {
                    musicalqlang::backend::admit_native(&program)?;
                }
                if selected_profile == NativeRateProfile::Vst3WideV1 {
                    musicalqlang::backend::module_identity_for_rate_profile(&program, selected_profile)?;
                }
                if program.completion.is_some() {
                    let backend = if per_frame {
                        LlvmPerFrame.with_rate_profile(selected_profile)
                    } else {
                        Llvm.with_rate_profile(selected_profile)
                    };
                    backend.lower(&program)?;
                }
                if let Some(report) = diagnostics.as_deref_mut() { report.phase("build"); }
                fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let _lock = lock(&dir.join(format!("{name}.lock")), diagnostics.is_some())?;
                let receipt_output = if let Some(path) = receipt_path {
                    let parent = path.parent().filter(|parent| !parent.as_os_str().is_empty()).unwrap_or(Path::new("."));
                    let parent = parent.canonicalize().map_err(|error| format!("build receipt parent {}: {error}", parent.display()))?;
                    if !parent.is_dir() {
                        return Err("build receipt parent must be a directory".into());
                    }
                    let path = parent.join(path.file_name().ok_or("build receipt needs a filename")?);
                    let build_dir = dir.canonicalize().map_err(|error| error.to_string())?;
                    refuse_out_over_build_file(&path, &build_dir, name, "--build-receipt")?;
                    match fs::symlink_metadata(&path) {
                        Ok(_) => return Err("build receipt already exists; choose a fresh path".into()),
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => (),
                        Err(error) => return Err(error.to_string()),
                    }
                    Some(path)
                } else {
                    None
                };
                remove_stale_artifacts(&dir, name)?;
                fs::write(dir.join(format!("{name}.before.air")), baseline.dump())
                    .map_err(|e| e.to_string())?;
                fs::write(dir.join(format!("{name}.after.air")), program.dump())
                    .map_err(|e| e.to_string())?;
                let link = render || emit == "dll";
                let artifacts = if let Some((backend, _)) = resource_backend {
                    backend.build(&program, &dir, name, llvm_opt, link)?
                } else if per_frame {
                    LlvmPerFrame.with_rate_profile(selected_profile).build_requiring(
                        &program,
                        &dir,
                        name,
                        llvm_opt,
                        link,
                        require_events,
                    )?
                } else {
                    Llvm.with_rate_profile(selected_profile).build_requiring(&program, &dir, name, llvm_opt, link, require_events)?
                };
                if let Some(path) = receipt_output.as_deref() {
                    let dll = artifacts.library.as_deref().ok_or("build receipt requires a linked DLL")?;
                    let compiler = env::current_exe().map_err(|error| error.to_string())?;
                    let receipt = build_receipt::BuildReceipt {
                        source_graph_sha256: source_graph.ok_or("build receipt requires a source graph")?,
                        program_sha256: build_receipt::program_sha256(&program),
                        dll_sha256: build_receipt::file_sha256(dll)?,
                        compiler_sha256: build_receipt::file_sha256(&compiler)?,
                        profile: selected_profile,
                        event_extension: artifacts.event_extension,
                        lowering: artifacts.lowering.to_owned(),
                        llvm_opt,
                        dce: opt,
                    };
                    let digest = receipt.write_new(path)?;
                    println!("build receipt {} SHA-256 {digest}", receipt_path.unwrap_or(path).display());
                }
                println!(
                    "emitted {} (DCE removed {removed} operations)",
                    artifacts.object.display()
                );
                if let Some(dll) = &artifacts.library {
                    println!("linked {}", dll.display());
                }
                if let Some((_, family)) = resource_backend {
                    println!("lowering {} with {family}", artifacts.lowering);
                } else if artifacts.event_extension {
                    println!("lowering {} with event extension", artifacts.lowering);
                } else {
                    let reason = artifacts
                        .fallback
                        .last()
                        .map(String::as_str)
                        .unwrap_or("no reason recorded");
                    println!(
                        "lowering {} without event extension ({reason})",
                        artifacts.lowering
                    );
                    if diagnostics.is_none() {
                        eprintln!("warning: {name} was built without aud_query_events and aud_process_events because the event export exceeds the stack budget; pass --require-events to refuse instead");
                    }
                }
                for reason in &artifacts.fallback {
                    println!("fallback: {reason}");
                }
                if render {
                    if let Some(report) = diagnostics.as_deref_mut() { report.phase("render"); }
                    let module = unsafe { Module::load(artifacts.library.as_ref().unwrap())? };
                    let mut instance = module.instance(sample_rate as f32, block as u32)?;
                    instance.check_identity(&program, artifacts.library.as_ref().unwrap())?;
                    for (index, value) in params {
                        if instance.set_param(index, value) != 0 {
                            return Err(format!("invalid parameter index {index}"));
                        }
                    }
                    let emulated = module.event_requirements().is_none();
                    let capacity = module
                        .event_requirements()
                        .map_or(EVENT_CAPACITY as usize, |e| e.capacity as usize);
                    check_events(
                        &events,
                        frames,
                        module.requirements().parameter_count as usize,
                        block,
                        capacity,
                    )?;
                    if emulated && !events.is_empty() {
                        println!(
                            "events emulated by block splitting (module has no event extension)"
                        );
                    }
                    let (ins, outs) = instance.channels();
                    if !program.mono() {
                        let mut channels = vec![vec![0.0f32; frames]; outs];
                        let silence = vec![0.0f32; block];
                        let mut pending = Vec::with_capacity(capacity);
                        let mut next_event = 0;
                        musicalqlang::accounting::begin();
                        let mut status = 0;
                        let mut start = 0;
                        while start < frames {
                            let end = (start + block).min(frames);
                            pending.clear();
                            while next_event < events.len() && events[next_event].0 < end {
                                let (frame, index, value) = events[next_event];
                                pending.push(Event { offset: (frame - start) as u32, index, value });
                                next_event += 1;
                            }
                            let inputs: [&[f32]; MAX_CHANNELS] = [&silence[..end - start]; MAX_CHANNELS];
                            let mut views: [&mut [f32]; MAX_CHANNELS] = Default::default();
                            for (view, channel) in views.iter_mut().zip(channels.iter_mut()) {
                                *view = &mut channel[start..end];
                            }
                            status = if pending.is_empty() {
                                instance.process_channels(&inputs[..ins], &mut views[..outs])
                            } else if emulated {
                                instance.process_channels_events_by_splitting(&inputs[..ins], &mut views[..outs], &pending)
                            } else {
                                instance.process_channels_events(&inputs[..ins], &mut views[..outs], &pending)
                            };
                            if status != 0 {
                                break;
                            }
                            start = end;
                        }
                        let (allocations, frees) = musicalqlang::accounting::end();
                        if status != 0 {
                            return Err(format!("native process status {status}"));
                        }
                        if channels.iter().flatten().any(|v| !v.is_finite()) {
                            return Err("native render produced nonfinite samples; no WAV written".into());
                        }
                        let interleaved: Vec<f32> = (0..frames).flat_map(|n| channels.iter().map(move |c| c[n])).collect();
                        refuse_out_over_build_file(&out, &dir, name, "--out")?;
                        write_wav_channels(&out, &interleaved, outs as u16, sample_rate)?;
                        println!("executed native DLL: wrote {} ({} frames, {} Hz, float32 {} channels: {}, {} sample-accurate events); processing Rust allocations={allocations}, frees={frees}", out.display(), frames, sample_rate, outs, program.outputs.iter().map(|o| o.name.as_str()).collect::<Vec<_>>().join(", "), events.len());
                        return Ok(());
                    }
                    let mut samples = vec![0.0; frames];
                    let input = vec![0.0; block];
                    let mut pending = Vec::with_capacity(capacity);
                    let mut next_event = 0;
                    musicalqlang::accounting::begin();
                    let mut status = 0;
                    for (chunk, output) in samples.chunks_mut(block).enumerate() {
                        let start = chunk * block;
                        let end = start + output.len();
                        pending.clear();
                        while next_event < events.len() && events[next_event].0 < end {
                            let (frame, index, value) = events[next_event];
                            pending.push(Event {
                                offset: (frame - start) as u32,
                                index,
                                value,
                            });
                            next_event += 1;
                        }
                        status = if pending.is_empty() {
                            instance.process(Some(&input[..output.len()]), output)
                        } else if emulated {
                            instance.process_events_by_splitting(
                                Some(&input[..output.len()]),
                                output,
                                &pending,
                            )
                        } else {
                            instance.process_events(Some(&input[..output.len()]), output, &pending)
                        };
                        if status != 0 {
                            break;
                        }
                    }
                    let (allocations, frees) = musicalqlang::accounting::end();
                    if status != 0 {
                        return Err(format!("native process status {status}"));
                    }
                    if samples.iter().any(|v| !v.is_finite()) {
                        return Err(
                            "native render produced nonfinite samples; no WAV written".into()
                        );
                    }
                    refuse_out_over_build_file(&out, &dir, name, "--out")?;
                    write_wav(&out, &samples, sample_rate)?;
                    println!("executed native DLL: wrote {} ({} frames, {} Hz, float32 mono, {} sample-accurate events); processing Rust allocations={allocations}, frees={frees}", out.display(), samples.len(), sample_rate, events.len());
                }
                Ok(())
            })();
            if render {
                produced.map_err(|e| {
                    format!("{e}\nrender failed: {} was not updated", out.display())
                })?;
            } else {
                produced?;
            }
        }
        "bench" => {
            if llvm_opt != 3 || !opt {
                return Err("bench fixes LLVM O3 and compares audio DCE off/on".into());
            }
            let comparison = match (compare_lowering, compare_dlls, baseline_dll, candidate_dll) {
                (_, true, Some(baseline), Some(candidate)) => Comparison::Dlls {
                    baseline,
                    candidate,
                },
                (_, true, _, _) => {
                    return Err("--compare dlls needs --baseline-dll and --candidate-dll".into())
                }
                (_, false, Some(_), _) | (_, false, _, Some(_)) => {
                    return Err("--baseline-dll and --candidate-dll need --compare dlls".into())
                }
                (true, false, None, None) => Comparison::Lowering,
                (false, false, None, None) => Comparison::Dce,
            };
            let source_file = fs::canonicalize(source_path)
                .map_err(|e| format!("{}: {e}", source_path.display()))?;
            let shared = format!("bench_{}", baseline.name);
            let names = bench_names(&baseline.name, &comparison);
            let written = names
                .iter()
                .flat_map(|name| {
                    ARTIFACT_SUFFIXES
                        .iter()
                        .chain(&[".lock"])
                        .map(move |suffix| format!("{name}{suffix}"))
                })
                .chain(
                    [".before.air", ".after.air", ".lock"]
                        .iter()
                        .map(|suffix| format!("{shared}{suffix}")),
                )
                .chain([bench_report(&baseline.name, &comparison)]);
            for file in written {
                let path = dir.join(file);
                if fs::canonicalize(&path)
                    .is_ok_and(|p| p == source_file || source_files.contains(&p))
                {
                    return Err(format!(
                        "bench would overwrite its own source {}; choose another --dir or source name",
                        path.display()
                    ));
                }
            }
            musicalqlang::bench::admit(&baseline)?;
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let mut held: Vec<&String> = names.iter().chain([&shared]).collect();
            held.sort_by_key(|name| name.to_ascii_lowercase());
            let _locks = held
                .into_iter()
                .map(|name| lock(&dir.join(format!("{name}.lock")), false))
                .collect::<Result<Vec<_>, _>>()?;
            musicalqlang::bench::benchmark(
                &baseline,
                &dir,
                &Options {
                    reference,
                    rounds,
                    comparison,
                    seed,
                },
            )?;
        }
        _ => unreachable!(),
    }
    Ok(())
}

fn execution_diagnostics_requested(args: &[std::ffi::OsString]) -> bool {
    if !args.first().is_some_and(|command| command == "build" || command == "render") {
        return false;
    }
    let mut index = 2;
    while let Some(flag) = args.get(index) {
        if flag == "--diagnostics" && args.get(index + 1).is_some_and(|value| value == "json") {
            return true;
        }
        index += if flag == "--no-audio-opt" || flag == "--require-events" { 1 } else { 2 };
    }
    false
}

fn main() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if cli_onboarding::requested(&args) {
        use std::io::Write;
        let output = cli_onboarding::execute(&args);
        if let Err(error) = std::io::stdout().lock().write_all(output.stdout.as_bytes()) {
            eprintln!("cannot write CLI discovery report: {error}");
            std::process::exit(1);
        }
        if let Err(error) = std::io::stderr().lock().write_all(output.stderr.as_bytes()) {
            eprintln!("cannot write CLI discovery error: {error}");
            std::process::exit(1);
        }
        std::process::exit(output.exit_code);
    }
    if musicalqlang::agent_format::requested(&args) {
        use std::io::Write;
        let output = musicalqlang::agent_format::format(&args);
        if let Err(error) = std::io::stdout().lock().write_all(output.json.as_bytes()) {
            eprintln!("cannot write JSON formatter report: {error}");
            std::process::exit(1);
        }
        std::process::exit(output.exit_code);
    }
    if execution_diagnostics_requested(&args) {
        use std::io::Write;
        let mut report = ExecutionDiagnostics::new(args[0].to_str().unwrap(), args.get(1).and_then(|value| value.to_str()));
        let result = match args.iter().map(|value| value.to_str().map(str::to_owned)).collect::<Option<Vec<_>>>() {
            Some(args) => execute(&args, Some(&mut report)),
            None => Err("arguments must be valid Unicode".into()),
        };
        if let Err(error) = result {
            let json = report.finish(&error);
            if let Err(transport) = std::io::stderr().lock().write_all(json.as_bytes()) {
                eprintln!("cannot write execution diagnostic: {transport}");
            }
            std::process::exit(1);
        }
        return;
    }
    if args.first().is_some_and(|command| command == "definition" || command == "references" || command == "rename-preview") || musicalqlang::agent_check::requested(&args) {
        use std::io::Write;
        let output = match args.first().and_then(|command| command.to_str()) {
            Some("definition") => musicalqlang::agent_check::definition(&args),
            Some("references") => musicalqlang::agent_check::references(&args),
            Some("rename-preview") => musicalqlang::agent_check::rename_preview(&args),
            Some("interface") => musicalqlang::agent_check::interface(&args),
            _ => musicalqlang::agent_check::check(&args),
        };
        if let Err(error) = std::io::stdout().lock().write_all(output.json.as_bytes()) {
            eprintln!("cannot write JSON diagnostic: {error}");
            std::process::exit(1);
        }
        std::process::exit(output.exit_code);
    }
    let args: Vec<String> = env::args().skip(1).collect();
    if let Err(e) = execute(&args, None) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
