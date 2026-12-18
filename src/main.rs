use musicalqcompiler::{artifact::{self, Backend}, diagnostics::{self, Diagnostic}, host::{self, ExecutionMode}};
use std::{fs::{File, OpenOptions}, io::Read, path::{Path, PathBuf}};
use musicalqcompiler::public::Storage;
use musicalqcompiler::llvm::{IntervalDivisions, Literals, Options};

enum CliError {
    Legacy(String),
    Structured(Diagnostic),
    Processing(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DecisionReport {
    Inspection,
    Emitted,
    CallbackFp,
    StaticChoices,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AnalysisReport { Dependencies, CompletionEvents, LegacyEvents, MonoTableRingEvents, GeneratorTableRingEvents }

const MAX_RENDER_IMAGE_BYTES: usize = 64 * 1024 * 1024;

struct RenderImageReference {
    bytes: Vec<u8>,
    file: File,
}

struct RenderInput {
    samples: Vec<f32>,
    source: String,
    input_file: File,
    source_file: File,
}

fn protected_file(path: &Path) -> Result<File, String> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    { use std::os::windows::fs::OpenOptionsExt; options.share_mode(1); }
    let file = options.open(path).map_err(|e| format!("{}: cannot protect render input: {e}", path.display()))?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err(format!("{}: render input must be a regular file", path.display()));
    }
    Ok(file)
}

#[cfg(windows)]
fn file_identity(file: &File) -> Result<(u64, [u8; 16]), String> {
    use std::{ffi::c_void, os::windows::io::AsRawHandle};
    #[repr(C)]
    struct FileIdInfo { volume: u64, id: [u8; 16] }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandleEx(file: *mut c_void, class: i32, info: *mut c_void, size: u32) -> i32;
    }
    let mut info = FileIdInfo { volume: 0, id: [0; 16] };
    let success = unsafe { GetFileInformationByHandleEx(file.as_raw_handle(), 18,
        (&mut info as *mut FileIdInfo).cast(), std::mem::size_of::<FileIdInfo>() as u32) };
    if success == 0 { return Err(format!("cannot identify render input/output: {}", std::io::Error::last_os_error())); }
    Ok((info.volume, info.id))
}

#[cfg(not(windows))]
fn file_identity(_file: &File) -> Result<(u64, [u8; 16]), String> {
    Err("WAV rendering requires Windows file-identity protection".into())
}

fn refuse_output_aliases(out: &Path, stem: &str, protected: &[(u64, [u8; 16])], description: &str) -> Result<(), String> {
    let entries = match std::fs::read_dir(out) {
        Ok(entries) => Some(entries),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: cannot inspect render outputs: {e}", out.display())),
    };
    if let Some(entries) = entries {
        let prefix = format!("{stem}.");
        let lock = format!(".{stem}.build-lock");
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.starts_with(&prefix) || name == lock {
                let output_path = entry.path();
                let output = File::open(&output_path).map_err(|e| format!("{}: cannot inspect render output: {e}", output_path.display()))?;
                if protected.contains(&file_identity(&output)?) {
                    return Err(format!("render output {} aliases {description}; choose a different --out", output_path.display()));
                }
            }
        }
    }
    Ok(())
}

fn render_image_bytes(file: &File, backend: Backend) -> Result<Vec<u8>, String> {
    let kind = backend.name();
    let length = usize::try_from(file.metadata().map_err(|e| e.to_string())?.len())
        .map_err(|_| format!("{kind} image is too large"))?;
    if length == 0 || length > MAX_RENDER_IMAGE_BYTES {
        return Err(format!("expected and built {kind} images must be nonempty and at most 64 MiB"));
    }
    let mut data = Vec::new();
    data.try_reserve_exact(length).map_err(|_| format!("cannot allocate {kind} image comparison"))?;
    file.take((MAX_RENDER_IMAGE_BYTES + 1) as u64).read_to_end(&mut data).map_err(|e| e.to_string())?;
    if data.len() != length { return Err(format!("{kind} image size changed while reading")); }
    Ok(data)
}

fn render_image_reference(path: &Path, out: &Path, backend: Backend) -> Result<RenderImageReference, String> {
    let file = protected_file(path)?;
    let bytes = render_image_bytes(&file, backend)?;
    refuse_output_aliases(out, backend.name(), &[file_identity(&file)?], &format!("the expected {} image", backend.name()))?;
    Ok(RenderImageReference { bytes, file })
}

fn expected_image_route(backend: Backend) -> String {
    let kind = backend.name();
    format!("--expect-{kind}-image requires render --backend {kind} --abi internal")
}

fn expected_image_backend(flag: &str) -> Option<Backend> {
    match flag {
        "--expect-llvm-image" => Some(Backend::Llvm),
        "--expect-native-image" => Some(Backend::Native),
        "--expect-native-allocated-image" => Some(Backend::NativeAllocated),
        _ => None,
    }
}

fn read_source(mut input: impl Read, path: &Path, structured: bool) -> Result<String, CliError> {
    let io_error = |error: std::io::Error| format!("{}: {error}", path.display());
    if !structured {
        let mut source = String::new();
        input.read_to_string(&mut source).map_err(io_error)?;
        return Ok(source);
    }
    let mut raw = Vec::new();
    input.read_to_end(&mut raw).map_err(io_error)?;
    String::from_utf8(raw).map_err(|error| {
        let invalid = error.utf8_error();
        let start = invalid.valid_up_to();
        let end = invalid.error_len().map_or(error.as_bytes().len(), |length| start + length);
        Diagnostic {
            code: "MQC-F0003",
            severity: "error",
            phase: "frontend",
            source_path: path.to_string_lossy().into_owned(),
            message: "invalid UTF-8 source".into(),
            primary: Some(musicalqlang::Span { start, end }),
            related: Vec::new(),
        }.into()
    })
}

fn render_input(
    path: &Path, source_path: &Path, out: &Path, backend: Backend, structured: bool,
) -> Result<RenderInput, CliError> {
    let file = protected_file(path)?;
    let length = usize::try_from(file.metadata().map_err(|e| e.to_string())?.len()).map_err(|_| "WAV file is too large")?;
    if length > musicalqcompiler::wav::MAX_FILE_BYTES { return Err("WAV file exceeds the 16 MiB limit".into()); }
    let mut data = Vec::new();
    data.try_reserve_exact(length).map_err(|_| "cannot allocate WAV input")?;
    (&file).take((musicalqcompiler::wav::MAX_FILE_BYTES + 1) as u64).read_to_end(&mut data)
        .map_err(|e| format!("{}: cannot read WAV: {e}", path.display()))?;
    if data.len() != length { return Err("WAV size changed while reading".into()); }
    let samples = musicalqcompiler::wav::decode_mono_48k(&data).map_err(|e| format!("{}: {e}", path.display()))?;
    let source_file = protected_file(source_path)?;
    let source = read_source(&source_file, source_path, structured)?;
    let protected = [file_identity(&file)?, file_identity(&source_file)?];
    refuse_output_aliases(out, backend.name(), &protected, "the WAV or source input")?;
    Ok(RenderInput { samples, source, input_file: file, source_file })
}

impl From<String> for CliError {
    fn from(value: String) -> Self { Self::Legacy(value) }
}

impl From<&str> for CliError {
    fn from(value: &str) -> Self { Self::Legacy(value.into()) }
}

impl From<Diagnostic> for CliError {
    fn from(value: Diagnostic) -> Self { Self::Structured(value) }
}

fn main() {
    if let Err(error) = execute() {
        match error {
            CliError::Legacy(message) => eprintln!("error: {message}"),
            CliError::Structured(diagnostic) => eprintln!("{}", diagnostics::check_json(Some(&diagnostic))),
            CliError::Processing(report) => eprintln!("{report}"),
        }
        std::process::exit(1);
    }
}

fn execute() -> std::result::Result<(), CliError> {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "help".into());
    if command == "numerical-policy" {
        if args.next().is_some() { return Err("numerical-policy accepts no source or options".into()); }
        println!("{}", musicalqcompiler::numerics::policy().json());
        return Ok(());
    }
    if command == "help" || command == "--help" {
        if let Some(flag) = args.find(|arg| arg == "--input-wav" || expected_image_backend(arg).is_some()) {
            let message = expected_image_backend(&flag).map_or_else(
                || "--input-wav requires render".to_owned(), expected_image_route,
            );
            return Err(message.into());
        }
        println!("MusicalQCompiler 0.1\naudioc check|inspect|analyze|build|render SOURCE.aud [--backend llvm|native|native-allocated] [--abi internal|public] [--public-events on|off] [--public-storage legacy|compact|ssa] [--out DIR] [--processor NAME] [--llvm-opt 0|3] [--seconds N] [--kernel block|tick]\nDefault internal ABI: mq_query_v1/mq_process_v1; tick comparison mq_tick_v1. Build with --abi public emits six aud v1 exports for the public host's explicit event splitter; add --public-events on for the optional direct event/in-place pair. Compact public storage requires --backend native; SSA public storage requires --backend llvm. Both preserve the public instance layout. Public render and native-allocated are unsupported. native-allocated is an experimental internal scalar allocation candidate; native retains scratch materialization. Unsupported features fail explicitly.");
        println!("--llvm-literals legacy|interned: explicit internal LLVM build/render block policy, or public LLVM build with --public-storage ssa. Tick and default literals are unchanged.");
        println!("--llvm-tick-noimplicitfloat on|off: opt-in internal LLVM build/render restriction on implicit floating-point/SIMD generation in mq_tick_v1. Explicit FP remains; default off. This is a build-time experiment, not a callback speed guarantee.");
        println!("--public-llvm-recompute-pointers on|off: opt-in public LLVM SSA build policy that recomputes state copy-out addresses to shorten private pointer lifetimes. Default off; actual machine stack/helper gates still apply.");
        println!("--public-llvm-callback-fp on|off: opt-in callback-scoped MXCSR experiment for two-input/two-output LLVM O3 SSA table event builds. Default off. Use the default LLVM options and a direct build.");
        println!("audioc inspect SOURCE.aud --decision-report callback-fp: report textual LLVM IR emission or a typed refusal for the fixed LLVM O3 SSA stereo event experiment.");
        println!("--pack-output-lanes on|off: require packed four-channel float arithmetic in a public LLVM lanes SSA build without events. Default off.");
        println!("--specialize-choices on|off: fold literal I32 and Boolean choices for ordinary mono internal Native or LLVM inspect, build and render. Default off.");
        println!("audioc inspect SOURCE.aud --decision-report static-choices: preview literal folds with typed replacement bits and raw source locations.");
        println!("inspect --decision-report inspection|emitted --decision-locations raw: include v2 raw source locations for interval divisions and operands.");
        println!("--llvm-interval-divisions legacy|first-frame: explicit internal LLVM block build/render policy for direct Parameter/SampleRate divisions. All volatile reads remain per frame; no cross-call cache. Default legacy; no callback-speed guarantee.");
        println!("analyze SOURCE.aud [--processor NAME]: the default dependency report describes JSON data dependencies and source lowering effects. All state/input stays sample-dependent. Event-interval stability does not grant scheduling permission; dependency analysis emits or evaluates no code.");
        println!("--diagnostics human|json: compiler input errors for check, inspect, analyze, build and render. JSON input failures write a diagnostic envelope to stderr. On success, check writes an empty envelope and other commands write their usual output.");
        println!("--analysis dependencies|processing|processing-legacy-events: choose the analyze report. Dependencies is the default. Processing inspects LLVM completion events. Processing-legacy-events inspects the public mono Legacy LLVM event route. Both examine emitted LLVM text in memory. --analysis-frames N and --analysis-events N select the bounded request (default 4096 each).");
        println!("--analysis processing-mono-table-ring-events inspects the explicit LLVM mono completion event route with immutable tables and delay histories.");
        println!("--analysis processing-generator-table-ring-events inspects the input-free counterpart.");
        println!("--llvm-lanes-avx2 on|off: opt in to guarded AVX2 with SSE2 fallback on the internal llvm-lanes build and render paths. Default off.");
        println!("--backend llvm-lanes (Claude's CL01-CL06, ported in CL08): an opt-in block path. Isomorphic voices run in SSE2 lanes, state stays resident per segment, segment-invariant work is hoisted, vectors at rest and control blocks off their frames are skipped, and on the internal ABI an inline stack probe is added where a kernel's frame passes one page. With --abi public it needs --public-storage ssa and is the body of the SSA module, retried with lighter options when its frame passes the public bound. Its output equals llvm's, with arithmetic NaNs compared by class. The lane plan and any probe or fallback are written beside the DLL as lanes.txt. CL13: multichannel programs and ring delays are taken, on the internal ABI and as the body of a public multichannel module; a delay tap stays scalar, and the voices around it still pack.");
        println!("--delays ring|fixed selects internal delay lowering. The default ring mode keeps the fixed Plan for admitted delays and can lower other delay shapes to rings. Internal --backend native build and render support written mono rings with i32 and f32 tap distances. See CL12 and CL14 for public delay storage.");
        println!("--abi public with a multichannel program (CL11): --backend llvm --public-storage ssa builds the language's six-export multichannel module, with aud_process_channels in place of aud_process and the two channel counts in aud_query. --backend llvm-lanes builds the same module with the lanes kernel as its body (CL13). --backend native --public-storage legacy supports table-free planar modules, including ring delays, using the same exports. The explicit Native table route is described below. CL12: a multichannel program's delays are rings inside the module's own state, in the language's layout (a fifth header word with the exact state size, then state, parameters, one write index per delay, the histories); --delays does not apply to it. A one-channel program's public delays: see CL14.");
        println!("--abi public with a one-channel program that has delays (CL14): a program the fixed lowering admits (literal i32 tap distances, delays within the state bound) builds as before, on every route it had, with its delays as shifting state words and every byte unchanged. A program the fixed lowering refuses (a delay longer than the state bound, a computed or f32 tap distance) builds with --backend llvm or llvm-lanes and --public-storage ssa: its delays are rings inside the module's own state, in the language's layout and with the language's identity word, as in CL12, with aud_process and, under --public-events on, the event pair. Legacy and compact storage and native are refused for it by name.");
        println!("--abi public --public-events on with a multichannel program (CL15): the module also exports aud_query_events and aud_process_channels_events, the language's multichannel event pair. The checks run in the language's order: state, frame count, the event list, zero frames, the pointer arrays and channels, and last the event list against every output channel. Events at a frame are applied in list order before that frame is computed.");
        println!("Tables (CL16): the internal LLVM route supports table_read, table_read_wrap, table_lerp_wrap and table_cycle. The compiler checks read-only table storage in the object and linked image. See the allocated Native, lanes and public table routes below.");
        println!("Tables on lanes and in plug-in modules (CL19): a program with tables also builds with --backend llvm-lanes, where a voice that reads a table packs into vectors (only the table words are fetched one lane at a time), and as a public module with --public-storage ssa and --backend llvm or llvm-lanes, with or without --public-events, for one channel or several. Each table is a read-only constant of the module, checked as above. A table is not state: the module's state is the same as without its tables.");
        println!("Public Native tables: build SOURCE.aud --abi public --backend native --public-native-tables on uses Legacy storage and six exports for mono or planar modules with up to eight inputs and one to eight outputs. Both support signed clamp, signed wrap, wrapped interpolation and phase cycles. Planar modules can use these tables with ring delays. Add --public-events on for the direct parameter-event pair. The emitted COFF, linked read-only resources and unwind records are audited before acceptance.");
        println!("Program size (CL17): source-node and lowered-value limits are each 65,536. Fixed-delay expansion must also fit the lowered-value and state budgets; backend frame/probe and other admission limits remain separate. Large LLVM cases may need --llvm-literals interned or --backend llvm-lanes and still undergo the existing admission checks.");
        println!("Delays inside voices (CL21): a voice processor, or a child node of one, may declare delays, one set per voice, as the language allows; a voice with a rest clause may not, as in the language. Such a program lowers every delay it has to a ring, also one the fixed lowering would admit, so --delays fixed refuses it (\"delay state is unsupported\"). It renders and builds with --backend llvm (block and tick kernels) and llvm-lanes on the internal ABI, and as a public module with --public-storage ssa on either body, with or without --public-events on, mono or multichannel; the module's state holds each voice's write index and history in the language's own layout, and the language's host accepts its identity. On llvm-lanes a voice that owns a delay stays scalar, since each voice's ring is its own memory; the program's other voice groups still pack. Native supports table-free planar voice rings on the internal and public Legacy routes. NativeAllocated supports internal table-free mono voice rings.");
        println!("--cache DIR (CL26): an opt-in store of built modules for build and render. A module is kept under DIR in a folder named by the SHA-256 of its key, which holds every input that can change its files: the Plan's descriptor and text (and for --abi public the Program and its layout), the backend and every build option, the LLVM opt level, the SHA-256 of this audioc executable, the language pin, the path, SHA-256 and version of clang, lld-link, llvm-objdump and llvm-readobj, the target and the CPU features the module needs, the numerical policy and the ABI. A later build with the same key is served from DIR only when the stored key, the digest of every stored file, this CPU's features and the build's own image checks all hold again; any other entry is moved aside under DIR and the module is rebuilt. Reports that name the output folder (commands, disassembly, headers, optimized LLVM text, lane plan) are served with that folder rewritten to --out. On Windows, the SHA-256 and version of each tool are remembered by canonical path, volume and file ID, size and filesystem times including change time. Tools are hashed again when this information is unavailable or MUSICALQ_CACHE_TOOL_MEMO=off is set. DIR must be a plain folder: a junction or link is an error. A clang configuration file (*.cfg) beside the tools makes every build bypass the cache, since what it includes cannot be keyed. A last line says hit, miss or bypassed. Without --cache nothing changes.");
        println!("--source-root DIR: resolve the source's imports inside DIR. Without it, a source that imports other modules is resolved inside its own directory, as the language's CLI does; a source without imports compiles exactly as before. Imports never reach outside the root.");
        println!("audioc numerical-policy: report the versioned Windows x64 scalar numerical contract as JSON; accepts no source or options. This description does not probe or qualify the current host or an artifact.");
        println!("render --input-wav PATH: process the complete mono 48000 Hz PCM16 or float32 WAV (at most 60 seconds/16 MiB). Input is validated before building; --seconds cannot also be specified. Without input, rendering retains its zero-input duration behavior.");
        println!("render --backend native --expect-native-image PATH: require the built internal DLL to exactly match a protected reference (nonempty, at most 64 MiB) before loading. This byte fence does not independently authenticate or admit the reference.");
        println!("render --backend llvm --expect-llvm-image PATH: require an exact protected reference before loading the built internal LLVM DLL, including a cache hit.");
        println!("Internal build and render with --backend native-allocated support mono and planar processors with immutable tables, ring delays, or both. Use --cache DIR or a fresh --out directory for table builds.");
        println!("Internal build and render with --backend native support table-free planar processors, including ring delays, through the existing block ABI. Planar render writes an interleaved float WAV and uses silent inputs.");
        println!("Internal mono and planar build and render with --backend native --native-scratch-tables on use the audited scratch table factory. Both direct builds and --cache DIR support this explicit option.");
        println!("render --backend native-allocated --expect-native-allocated-image PATH: require an exact protected reference before loading the built internal DLL.");
        return Ok(());
    }
    if !["check", "inspect", "analyze", "build", "render"].contains(&command.as_str()) { return Err(format!("unknown command '{command}'").into()); }
    let source_path = PathBuf::from(args.next().ok_or("source path required")?);
    let mut backend = Backend::Llvm;
    let mut out = PathBuf::from("artifacts/compiler");
    let mut processor = None;
    let mut opt = 3;
    let mut seconds = 1.0f32;
    let mut seconds_explicit = false;
    let mut input_wav = None;
    let mut expected_image = None;
    let mut execution_mode = ExecutionMode::Block;
    let mut public_abi = false;
    let mut public_events = false;
    let mut public_native_tables = false;
    let mut native_scratch_tables = false;
    let mut public_storage = Storage::Legacy;
    let mut llvm_literals = Literals::Legacy;
    let mut tick_noimplicitfloat = false;
    let mut interval_divisions = IntervalDivisions::Legacy;
    let mut recompute_copy_pointers = false;
    let mut callback_fp = false;
    let mut pack_output_lanes = false;
    let mut guarded_avx2 = false;
    let mut specialize_choices = false;
    let mut diagnostics_json = None;
    let mut analysis_report = None;
    let mut analysis_frames = None;
    let mut analysis_events = None;
    let mut decision_report = None;
    let mut raw_decision_locations = false;
    let mut explicit_build_route = false;
    let mut source_root: Option<PathBuf> = None;
    let mut delays = musicalqcompiler::plan::DelayPolicy::Ring;
    let mut cache_root: Option<PathBuf> = None;
    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("missing value for '{flag}'"))?;
        if let Some(kind) = expected_image_backend(&flag) {
            if let Some((previous, _)) = &expected_image {
                if *previous == kind {
                    return Err(format!("{flag} may be specified only once").into());
                }
                if kind == Backend::NativeAllocated || *previous == Backend::NativeAllocated {
                    return Err("expected image options are mutually exclusive".into());
                }
                return Err("--expect-native-image and --expect-llvm-image are mutually exclusive".into());
            }
            expected_image = Some((kind, PathBuf::from(value)));
            continue;
        }
        explicit_build_route |= matches!(flag.as_str(),
            "--backend" | "--llvm-opt" | "--kernel" | "--delays" | "--abi" | "--public-events"
            | "--public-native-tables" | "--native-scratch-tables" | "--public-storage" | "--llvm-literals" | "--llvm-interval-divisions"
            | "--llvm-tick-noimplicitfloat" | "--public-llvm-recompute-pointers" | "--public-llvm-callback-fp"
            | "--pack-output-lanes" | "--llvm-lanes-avx2");
        match flag.as_str() {
            "--backend" => backend = Backend::parse(&value)?,
            "--out" => out = PathBuf::from(value),
            "--processor" => processor = Some(value),
            "--delays" => delays = match value.as_str() {
                "ring" => musicalqcompiler::plan::DelayPolicy::Ring,
                "fixed" => musicalqcompiler::plan::DelayPolicy::Fixed,
                _ => return Err("delays must be ring or fixed".into()),
            },
            "--source-root" => {
                if source_root.replace(PathBuf::from(value)).is_some() {
                    return Err("--source-root may be specified only once".into());
                }
            }
            "--llvm-opt" => opt = value.parse().map_err(|_| "invalid LLVM optimization")?,
            "--seconds" => { seconds = value.parse().map_err(|_| "invalid seconds")?; seconds_explicit = true; }
            "--input-wav" => input_wav = Some(PathBuf::from(value)),
            "--kernel" => execution_mode = match value.as_str() { "block" => ExecutionMode::Block, "tick" => ExecutionMode::Tick, _ => return Err("kernel must be block or tick".into()) },
            "--abi" => public_abi = match value.as_str() { "internal" => false, "public" => true, _ => return Err("ABI must be internal or public".into()) },
            "--public-events" => public_events = match value.as_str() { "on" => true, "off" => false, _ => return Err("public-events must be on or off".into()) },
            "--public-native-tables" => public_native_tables = match value.as_str() {
                "on" => true, "off" => false, _ => return Err("public-native-tables must be on or off".into()),
            },
            "--native-scratch-tables" => native_scratch_tables = match value.as_str() {
                "on" => true, "off" => false, _ => return Err("native-scratch-tables must be on or off".into()),
            },
            "--pack-output-lanes" => pack_output_lanes = match value.as_str() {
                "on" => true, "off" => false, _ => return Err("pack-output-lanes must be on or off".into()),
            },
            "--llvm-lanes-avx2" => guarded_avx2 = match value.as_str() {
                "on" => true, "off" => false, _ => return Err("llvm-lanes-avx2 must be on or off".into()),
            },
            "--specialize-choices" => specialize_choices = match value.as_str() {
                "on" => true,
                "off" => false,
                _ => return Err("specialize-choices must be on or off".into()),
            },
            "--public-storage" => public_storage = match value.as_str() { "legacy" => Storage::Legacy, "compact" => Storage::Compact, "ssa" => Storage::Ssa, _ => return Err("public-storage must be legacy, compact or ssa".into()) },
            "--llvm-literals" => llvm_literals = match value.as_str() { "legacy" => Literals::Legacy, "interned" => Literals::Interned, _ => return Err("llvm-literals must be legacy or interned".into()) },
            "--llvm-interval-divisions" => interval_divisions = match value.as_str() { "legacy" => IntervalDivisions::Legacy, "first-frame" => IntervalDivisions::FirstFrame, _ => return Err("llvm-interval-divisions must be legacy or first-frame".into()) },
            "--llvm-tick-noimplicitfloat" => tick_noimplicitfloat = match value.as_str() { "on" => true, "off" => false, _ => return Err("llvm-tick-noimplicitfloat must be on or off".into()) },
            "--public-llvm-recompute-pointers" => recompute_copy_pointers = match value.as_str() { "on" => true, "off" => false, _ => return Err("public-llvm-recompute-pointers must be on or off".into()) },
            "--public-llvm-callback-fp" => callback_fp = match value.as_str() { "on" => true, "off" => false, _ => return Err("public-llvm-callback-fp must be on or off".into()) },
            "--diagnostics" => diagnostics_json = Some(match value.as_str() { "human" => false, "json" => true, _ => return Err("diagnostics must be human or json".into()) }),
            "--analysis" => analysis_report = Some(match value.as_str() {
                "dependencies" => AnalysisReport::Dependencies,
                "processing" => AnalysisReport::CompletionEvents,
                "processing-legacy-events" => AnalysisReport::LegacyEvents,
                "processing-mono-table-ring-events" => AnalysisReport::MonoTableRingEvents,
                "processing-generator-table-ring-events" => AnalysisReport::GeneratorTableRingEvents,
                _ => return Err("analysis must be dependencies, processing, processing-legacy-events, processing-mono-table-ring-events or processing-generator-table-ring-events".into()),
            }),
            "--analysis-frames" => analysis_frames = Some(value.parse::<u32>().map_err(|_| "invalid analysis frames")?),
            "--analysis-events" => analysis_events = Some(value.parse::<u32>().map_err(|_| "invalid analysis events")?),
            "--decision-report" => decision_report = Some(match value.as_str() {
                "inspection" => DecisionReport::Inspection,
                "emitted" => DecisionReport::Emitted,
                "callback-fp" => DecisionReport::CallbackFp,
                "static-choices" => DecisionReport::StaticChoices,
                _ => return Err("decision-report must be inspection, emitted, callback-fp or static-choices".into()),
            }),
            "--decision-locations" => {
                if value != "raw" {
                    return Err("--decision-locations must be raw".into());
                }
                if raw_decision_locations {
                    return Err("--decision-locations raw may be specified only once".into());
                }
                raw_decision_locations = true;
            }
            "--cache" => {
                if cache_root.replace(PathBuf::from(value)).is_some() {
                    return Err("--cache may be specified only once".into());
                }
            }
            _ => return Err(format!("unknown flag '{flag}'").into()),
        }
    }
    if cache_root.is_some() && !["build", "render"].contains(&command.as_str()) { return Err("--cache requires build or render".into()); }
    if specialize_choices && (public_abi || !matches!(backend, Backend::Native | Backend::Llvm)
        || !matches!(command.as_str(), "inspect" | "build" | "render") || decision_report.is_some())
    {
        return Err("--specialize-choices on requires internal Native or LLVM inspect, build or render without a decision report".into());
    }
    if input_wav.is_some() && command != "render" { return Err("--input-wav requires render".into()); }
    if input_wav.is_some() && seconds_explicit { return Err("--input-wav cannot be combined with --seconds".into()); }
    if let Some((kind, _)) = &expected_image {
        if command != "render" || backend != *kind || public_abi {
            return Err(expected_image_route(*kind).into());
        }
    }
    if opt != 0 && opt != 3 { return Err("LLVM optimization must be 0 or 3".into()); }
    if decision_report.is_some() && command != "inspect" { return Err("--decision-report requires inspect".into()); }
    if raw_decision_locations && !matches!(decision_report, Some(DecisionReport::Inspection | DecisionReport::Emitted)) {
        return Err("--decision-locations raw requires --decision-report inspection or emitted".into());
    }
    if decision_report == Some(DecisionReport::StaticChoices)
        && (public_abi || !matches!(backend, Backend::Native | Backend::Llvm) || interval_divisions != IntervalDivisions::Legacy)
    {
        return Err("--decision-report static-choices requires ordinary internal Native or LLVM inspection".into());
    }
    if decision_report == Some(DecisionReport::Emitted) && (public_abi || backend != Backend::Llvm || execution_mode != ExecutionMode::Block) {
        return Err("--decision-report emitted requires internal llvm block; no fallback".into());
    }
    if decision_report == Some(DecisionReport::CallbackFp) && explicit_build_route {
        return Err("--decision-report callback-fp selects a fixed route; omit explicit build route options".into());
    }
    if (analysis_report.is_some() || analysis_frames.is_some() || analysis_events.is_some()) && command != "analyze" {
        return Err("--analysis, --analysis-frames and --analysis-events require analyze".into());
    }
    if matches!(analysis_report, Some(AnalysisReport::GeneratorTableRingEvents)) && explicit_build_route {
        return Err("processing-generator-table-ring-events selects the LLVM generator event body; omit build route options".into());
    }
    if (analysis_frames.is_some() || analysis_events.is_some())
        && !matches!(analysis_report, Some(AnalysisReport::CompletionEvents | AnalysisReport::LegacyEvents
            | AnalysisReport::MonoTableRingEvents | AnalysisReport::GeneratorTableRingEvents))
    {
        return Err("--analysis-frames and --analysis-events require a processing analysis report".into());
    }
    if interval_divisions == IntervalDivisions::FirstFrame && decision_report.is_none() && (public_abi || backend != Backend::Llvm
        || !["build", "render"].contains(&command.as_str()) || (command == "render" && execution_mode == ExecutionMode::Tick)) {
        return Err("--llvm-interval-divisions first-frame requires internal llvm block build/render; no fallback".into());
    }
    if guarded_avx2 {
        let Backend::LlvmLanes(options) = backend else {
            return Err("--llvm-lanes-avx2 on requires --backend llvm-lanes".into());
        };
        if public_abi || !matches!(command.as_str(), "build" | "render") {
            return Err("--llvm-lanes-avx2 on requires an internal llvm-lanes build or render".into());
        }
        backend = Backend::LlvmLanes(musicalqcompiler::lanes::Options {
            wide: true, guarded_avx2: true, ..options
        });
    }
    let lanes = matches!(backend, Backend::LlvmLanes(_));
    if pack_output_lanes {
        let Backend::LlvmLanes(mut options) = backend else {
            return Err("--pack-output-lanes on requires --backend llvm-lanes".into());
        };
        if command != "build" || !public_abi || public_storage != Storage::Ssa || public_events {
            return Err("--pack-output-lanes on requires build --abi public --public-storage ssa --public-events off".into());
        }
        options.pack_outputs = true;
        backend = Backend::LlvmLanes(options);
    }
    if recompute_copy_pointers && (!public_abi || command != "build" || !(backend == Backend::Llvm || lanes) || public_storage != Storage::Ssa) {
        return Err("--public-llvm-recompute-pointers on requires public llvm build with SSA storage; no fallback".into());
    }
    if callback_fp && (command != "build" || !public_abi || backend != Backend::Llvm || opt != 3 || !public_events
        || public_storage != Storage::Ssa || llvm_literals != Literals::Legacy || recompute_copy_pointers
        || cache_root.is_some() || decision_report.is_some())
    {
        return Err("--public-llvm-callback-fp on requires an uncached public LLVM O3 SSA event build with default LLVM options".into());
    }
    if tick_noimplicitfloat && (public_abi || backend != Backend::Llvm || !["build", "render"].contains(&command.as_str())) {
        return Err("--llvm-tick-noimplicitfloat on requires internal llvm build/render; no fallback".into());
    }
    if !seconds.is_finite() || !(0.001..=60.0).contains(&seconds) { return Err("seconds must be finite in 0.001..60".into()); }
    if public_events && (!public_abi || command != "build") { return Err("--public-events on requires build --abi public".into()); }
    if public_native_tables && (command != "build" || !public_abi || backend != Backend::Native || public_storage != Storage::Legacy) {
        return Err("--public-native-tables on requires build --abi public --backend native --public-storage legacy".into());
    }
    if native_scratch_tables && (public_abi || backend != Backend::Native || !matches!(command.as_str(), "build" | "render")) {
        return Err("--native-scratch-tables on requires internal build or render with --backend native".into());
    }
    if public_storage != Storage::Legacy && (!public_abi || command != "build") { return Err("nonlegacy public storage requires build --abi public".into()); }
    if public_storage == Storage::Compact && backend != Backend::Native { return Err("compact public storage requires native; no backend fallback".into()); }
    if public_storage == Storage::Ssa && !(backend == Backend::Llvm || lanes) { return Err("SSA public storage requires llvm or llvm-lanes; no backend fallback".into()); }
    if public_abi && lanes && public_storage != Storage::Ssa { return Err("public llvm-lanes requires --public-storage ssa; no backend fallback".into()); }
    if lanes && !["build", "render"].contains(&command.as_str()) && decision_report.is_some() { return Err("--decision-report does not describe llvm-lanes".into()); }
    if llvm_literals == Literals::Interned && (backend != Backend::Llvm ||
        if public_abi { command != "build" || public_storage != Storage::Ssa }
        else { !["build", "render"].contains(&command.as_str()) }) {
        return Err("--llvm-literals interned requires internal llvm build/render or public llvm build with SSA storage; no fallback".into());
    }
    let structured = diagnostics_json == Some(true);
    let image_reference = expected_image.as_ref()
        .map(|(kind, path)| render_image_reference(path, &out, *kind)).transpose()?;
    let render_input = input_wav.as_ref().map(|path| render_input(path, &source_path, &out, backend, structured)).transpose()?;
    let source = match &render_input {
        Some(input) => input.source.clone(),
        None if !structured => std::fs::read_to_string(&source_path).map_err(|e| format!("{}: {e}", source_path.display()))?,
        None => {
            let input = File::open(&source_path).map_err(|e| format!("{}: {e}", source_path.display()))?;
            read_source(input, &source_path, true)?
        }
    };
    let compile_program = || -> Result<_, CliError> {
        if structured {
            Ok(musicalqcompiler::compile_program_diagnostic_file(&source, processor.as_deref(), &source_path, source_root.as_deref())?)
        } else {
            Ok(musicalqcompiler::compile_program_file(&source, processor.as_deref(), &source_path, source_root.as_deref())?)
        }
    };
    let compile_plan = || -> Result<_, CliError> {
        if structured {
            Ok(musicalqcompiler::compile_diagnostic_file(&source, processor.as_deref(), &source_path, source_root.as_deref(), delays)?)
        } else {
            Ok(musicalqcompiler::compile_file(&source, processor.as_deref(), &source_path, source_root.as_deref(), delays)?)
        }
    };
    if decision_report == Some(DecisionReport::CallbackFp) {
        let program = compile_program()?;
        let report = musicalqcompiler::public::inspect_callback_fp(&program);
        println!("{}", report.json(Some(&source_path.to_string_lossy())));
        return Ok(());
    }
    if decision_report == Some(DecisionReport::StaticChoices) {
        let report = musicalqcompiler::specialize::inspect_static_choices_file(
            &source, processor.as_deref(), &source_path, source_root.as_deref(), delays,
        ).map_err(|error| if structured { CliError::Structured(error) } else { CliError::Legacy(error.to_string()) })?;
        println!("{report}");
        return Ok(());
    }
    if let Some(kind) = decision_report {
        use musicalqcompiler::decisions::{self, Route, SourceReportError, SourceReportMode};
        let route = match backend {
            Backend::Native => Route::Native,
            Backend::NativeAllocated => Route::NativeAllocated,
            Backend::Llvm if public_abi => Route::PublicLlvm,
            Backend::Llvm if execution_mode == ExecutionMode::Tick => Route::InternalLlvmTick,
            Backend::Llvm => Route::InternalLlvmBlock,
            Backend::LlvmLanes(_) => return Err("--decision-report does not describe llvm-lanes".into()),
        };
        let options = Options { literals: llvm_literals, tick_noimplicitfloat };
        if raw_decision_locations {
            let mode = match kind {
                DecisionReport::Emitted => SourceReportMode::Emit(options),
                _ => SourceReportMode::Inspect(route),
            };
            let json = decisions::interval_division_report_file(
                &source, processor.as_deref(), &source_path, source_root.as_deref(), delays, interval_divisions, mode,
            ).map_err(|error| match error {
                SourceReportError::Source(error) if structured => CliError::Structured(error),
                SourceReportError::Source(error) => CliError::Legacy(error.to_string()),
                SourceReportError::Report(error) => CliError::Legacy(error),
            })?;
            println!("{json}");
            return Ok(());
        }
        let plan = compile_plan()?;
        let report = if kind == DecisionReport::Emitted {
            musicalqcompiler::llvm::emit_with_interval_divisions_report(&plan, options, interval_divisions)?.into_parts().1
        } else { decisions::inspect_interval_divisions(&plan, interval_divisions, route)? };
        println!("{}", report.json(Some(&source_path.to_string_lossy())));
        return Ok(());
    }
    if public_abi {
        if command != "build" { return Err("--abi public currently requires build; processing uses the public host's explicit event splitter".into()); }
        use musicalqcompiler::public::{self, BuildMode, BuildSelection};
        // CL06: public llvm-lanes goes through its lighter-options ladder; every public gate still applies.
        // Table-bearing Programs use explicit factories for Native Legacy or LLVM SSA.
        let wrapper = public::LlvmOptions { literals: llvm_literals, recompute_copy_pointers };
        let program = if structured {
            let mode = if callback_fp { BuildMode::CallbackFp }
                else if public_native_tables { BuildMode::NativeTables }
                else { BuildMode::Standard };
            let selection = BuildSelection { backend, opt, events: public_events, storage: public_storage,
                options: wrapper, mode };
            public::check_build_file(&source, processor.as_deref(), &source_path, source_root.as_deref(), selection)?
        } else {
            compile_program()?
        };
        if let Some(root) = &cache_root {
            use musicalqcompiler::cache::{Cache, Factory, Request};
            let cache = Cache::current(root)?;
            let factory = if public_native_tables { Factory::NativeTables } else { Factory::for_program(&program) };
            let outcome = cache.build(&Request::Public { program: &program, backend, opt, events: public_events, storage: public_storage,
                options: wrapper, factory }, &out)?;
            std::fs::write(outcome.dll.with_extension("source.aud"), &source).map_err(|e| e.to_string())?;
            if lanes { println!("built {} via {} public aud v1 ({} exports; lane plan and any fallback: {})", outcome.dll.display(), backend.name(), if public_events { "eight" } else { "six" }, outcome.dll.with_extension("lanes.txt").display()); }
            else { println!("built {} via {} public aud v1 ({} exports; no fallback)", outcome.dll.display(), backend.name(), if public_events { "eight" } else { "six" }); }
            println!("{}", outcome.summary());
            return Ok(());
        }
        let built = if callback_fp {
            musicalqcompiler::public::build_stereo_table_events_with_callback_fp(&program, &out)?
        } else if public_native_tables {
            if public_events { musicalqcompiler::public::build_native_tables_with_events(&program, &out, opt)? }
            else { musicalqcompiler::public::build_native_tables(&program, &out, opt)? }
        } else if !program.tables.is_empty() {
            if public_storage != Storage::Ssa { return Err("a public module with tables is built by --backend llvm or llvm-lanes with --public-storage ssa; no fallback".into()); }
            match backend {
                Backend::LlvmLanes(options) => musicalqcompiler::llvm_lanes::build_public_tables(&program, options, &out, opt, public_events, wrapper)?,
                _ => musicalqcompiler::public::build_tables(&program, backend, &out, opt, public_events, wrapper)?,
            }
        }
            else if let Backend::LlvmLanes(options) = backend { musicalqcompiler::llvm_lanes::build_public(&program, options, &out, opt, public_events, musicalqcompiler::public::LlvmOptions { literals: llvm_literals, recompute_copy_pointers })? }
            else if recompute_copy_pointers { musicalqcompiler::public::build_with_llvm_options(&program, backend, &out, opt, public_events, public_storage, musicalqcompiler::public::LlvmOptions { literals: llvm_literals, recompute_copy_pointers })? }
            else if llvm_literals == Literals::Interned { musicalqcompiler::public::build_with_literals(&program, backend, &out, opt, public_events, public_storage, llvm_literals)? }
            else if public_storage != Storage::Legacy { musicalqcompiler::public::build_with_options(&program, backend, &out, opt, public_events, public_storage)? }
            else if public_events { musicalqcompiler::public::build_with_events(&program, backend, &out, opt)? }
            else { musicalqcompiler::public::build(&program, backend, &out, opt)? };
        std::fs::write(built.dll.with_extension("source.aud"), &source).map_err(|e| e.to_string())?;
        if lanes { println!("built {} via {} public aud v1 ({} exports; lane plan and any fallback: {})", built.dll.display(), backend.name(), if public_events { "eight" } else { "six" }, built.dll.with_extension("lanes.txt").display()); }
        else { println!("built {} via {} public aud v1 ({} exports; no fallback)", built.dll.display(), backend.name(), if public_events { "eight" } else { "six" }); }
        return Ok(());
    }
    if let Some(kind @ (AnalysisReport::CompletionEvents | AnalysisReport::LegacyEvents
        | AnalysisReport::MonoTableRingEvents | AnalysisReport::GeneratorTableRingEvents)) = analysis_report {
        use musicalqcompiler::processing;
        let mut request = processing::ProcessingRequest::default();
        if let Some(frames) = analysis_frames { request.frames = frames; }
        if let Some(events) = analysis_events { request.events = events; }
        let analysis = if structured {
            let analyze = match kind {
                AnalysisReport::CompletionEvents => processing::analyze_llvm_completion_events_file,
                AnalysisReport::LegacyEvents => processing::analyze_llvm_legacy_events_file,
                AnalysisReport::MonoTableRingEvents => processing::analyze_llvm_mono_table_ring_events_file,
                AnalysisReport::GeneratorTableRingEvents => processing::analyze_llvm_generator_table_ring_events_file,
                AnalysisReport::Dependencies => unreachable!(),
            };
            analyze(&source, processor.as_deref(), &source_path, source_root.as_deref(), request)?
        } else {
            let program = compile_program()?;
            let analyze = match kind {
                AnalysisReport::CompletionEvents => processing::analyze_llvm_completion_events,
                AnalysisReport::LegacyEvents => processing::analyze_llvm_legacy_events,
                AnalysisReport::MonoTableRingEvents => processing::analyze_llvm_mono_table_ring_events,
                AnalysisReport::GeneratorTableRingEvents => processing::analyze_llvm_generator_table_ring_events,
                AnalysisReport::Dependencies => unreachable!(),
            };
            analyze(&program, request, &source_path.to_string_lossy())
                .map_err(|diagnostic| CliError::Legacy(diagnostic.to_string()))?
        };
        let report = analysis.json();
        if analysis.admitted() { println!("{report}"); return Ok(()); }
        return Err(CliError::Processing(report));
    }
    let mut plan = compile_plan()?;
    if specialize_choices {
        plan = musicalqcompiler::specialize::fold_ordinary_static_choices(&plan)?.plan;
    }
    if command == "analyze" { print!("{}", musicalqcompiler::invariants::analyze(&plan)?.json()); return Ok(()); }
    if command == "inspect" { print!("{}", plan.dump()); return Ok(()); }
    if command == "check" {
        if diagnostics_json == Some(true) {
            println!("{}", diagnostics::check_json(None));
        } else {
            println!("verified {}: {} scalar values, {} states", plan.name, plan.values.len(), plan.state_initial.len());
        }
        return Ok(());
    }
    // llvm-lanes goes through `build`, whose recorded option ladder (inline probe, then lighter options) is part of
    // the backend; the LLVM-only options were refused for it above, so its literals and tick are the backend's own.
    let allocated_tables = backend == Backend::NativeAllocated && !plan.tables.is_empty();
    let native_ring = if backend == Backend::Native {
        artifact::native_ring_stem(&plan)
    } else { None };
    let allocated_plain = backend == Backend::NativeAllocated && plan.tables.is_empty()
        && (plan.channels.is_some() || !plan.delays.is_empty()
            || plan.values.iter().any(|value| value.instruction.newer_operator()));
    let protected_stem = native_scratch_tables.then_some(artifact::NATIVE_SCRATCH_TABLE_STEM).or(native_ring)
        .or((backend == Backend::Native && plan.channels.is_some()).then_some(backend.name()))
        .or(allocated_plain.then_some(backend.name()))
        .or((allocated_tables && (cache_root.is_some() || plan.channels.is_some())).then_some(artifact::NATIVE_ALLOCATED_TABLE_STEM));
    let _source_hold = if let Some(stem) = protected_stem {
        if let Some(reference) = &image_reference {
            let description = format!("the expected {} image", backend.name());
            refuse_output_aliases(&out, stem, &[file_identity(&reference.file)?], &description)?;
        }
        if let Some(input) = &render_input {
            let protected = [file_identity(&input.input_file)?, file_identity(&input.source_file)?];
            refuse_output_aliases(&out, stem, &protected, "the WAV or source input")?;
            None
        } else {
            let file = protected_file(&source_path)?;
            refuse_output_aliases(&out, stem, &[file_identity(&file)?], "the source input")?;
            Some(file)
        }
    } else { None };
    use musicalqcompiler::cache::{self, Cache, Factory, Request};
    let request = Request::Internal {
        plan: &plan, delays, backend, opt, options: Options { literals: llvm_literals, tick_noimplicitfloat },
        divisions: interval_divisions,
        factory: if native_scratch_tables { Factory::Tables } else { Factory::for_plan(&plan, backend) },
    };
    let mut cache_summary = None;
    let artifact = if let Some(root) = &cache_root {
        let cache = Cache::current(root)?;
        let outcome = cache.build(&request, &out)?;
        cache_summary = Some(outcome.summary());
        artifact::Artifact { dll: outcome.dll, object: outcome.object, plan: plan.clone(), backend }
    }
    else if native_scratch_tables {
        let (dll, object) = cache::dispatch(&request, &out)?;
        artifact::Artifact { dll, object, plan: plan.clone(), backend }
    }
    else if let (Backend::LlvmLanes(lane_options), false) = (backend, plan.tables.is_empty()) { artifact::build_lanes_tables(&plan, lane_options, &out, opt)? }
        else if lanes { artifact::build(&plan, backend, &out, opt)? }
        else if allocated_tables { artifact::build_allocated_table_native(&plan, &out)? }
        else if native_ring.is_some() { artifact::build_native_ring(&plan, &out)? }
        else if backend == Backend::Llvm && !plan.tables.is_empty() { artifact::build_llvm_tables(&plan, &out, opt, Options { literals: llvm_literals, tick_noimplicitfloat }, interval_divisions)? }
        else { artifact::build_with_interval_divisions(&plan, backend, &out, opt, Options { literals: llvm_literals, tick_noimplicitfloat }, interval_divisions)? };
    std::fs::write(artifact.dll.with_extension("source.aud"), &source).map_err(|e| e.to_string())?;
    if lanes { println!("built {} via {} (lane plan and any probe or fallback: {})", artifact.dll.display(), backend.name(), artifact.dll.with_extension("lanes.txt").display()); }
    else { println!("built {} via {} (no fallback)", artifact.dll.display(), backend.name()); }
    if let Some(summary) = &cache_summary { println!("{summary}"); }
    if command == "render" {
        let _built_image_file = if let Some(reference) = &image_reference {
            let file = protected_file(&artifact.dll)?;
            let actual = render_image_bytes(&file, backend)?;
            if actual.as_slice() != reference.bytes.as_slice() {
                let kind = backend.name();
                return Err(format!("built {kind} image does not match --expect-{kind}-image; refusing to load").into());
            }
            Some(file)
        } else { None };
        let mut instance = unsafe { host::Instance::load(&artifact.dll, &plan, 48000.0)? };
        if let Some(channels) = &plan.channels {
            // CL10: a multichannel program renders through its channel kernel to an interleaved float WAV, one
            // channel per output in declaration order. Its inputs are silent: --input-wav carries one channel.
            if render_input.is_some() { return Err("--input-wav carries one channel; a multichannel program renders with silent inputs".into()); }
            if execution_mode == ExecutionMode::Tick { return Err("a multichannel module has no tick kernel; render it with --kernel block".into()); }
            let frames = (seconds * 48000.0) as usize;
            let silence = vec![0.0f32; 4096];
            let mut rendered = vec![vec![0.0f32; frames]; channels.outputs.len()];
            let mut at = 0;
            while at < frames {
                let count = (frames - at).min(4096);
                let inputs: Vec<&[f32]> = (0..channels.inputs).map(|_| &silence[..count]).collect();
                let mut outputs: Vec<&mut [f32]> = rendered.iter_mut().map(|channel| &mut channel[at..at + count]).collect();
                instance.process_channels(&inputs, &mut outputs).map_err(|e| e.to_string())?;
                at += count;
            }
            let wav = artifact.dll.with_extension("wav");
            host::write_wav_channels(&wav, &rendered, 48000)?;
            println!("executed Windows x64 native kernel: {} frames x {} channels -> {}", frames, rendered.len(), wav.display());
            return Ok(());
        }
        instance.set_execution_mode(execution_mode);
        let frames = render_input.as_ref().map_or_else(|| (seconds * 48000.0) as usize, |input| input.samples.len());
        let mut samples = vec![0.0; frames];
        if let Some(input) = &render_input {
            for (input_chunk, output_chunk) in input.samples.chunks(4096).zip(samples.chunks_mut(4096)) {
                instance.process(input_chunk, output_chunk).map_err(|e| e.to_string())?;
            }
        } else {
            let input = vec![0.0; 4096];
            for chunk in samples.chunks_mut(4096) { instance.process(&input[..chunk.len()], chunk).map_err(|e| e.to_string())?; }
        }
        let wav = artifact.dll.with_extension("wav");
        host::write_wav(&wav, &samples, 48000)?;
        println!("executed Windows x64 native kernel: {} frames -> {}", frames, wav.display());
    }
    Ok(())
}
