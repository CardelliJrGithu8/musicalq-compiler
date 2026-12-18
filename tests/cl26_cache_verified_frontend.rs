use musicalqcompiler::{artifact::Backend, cache::{self, Cache, Factory, Hooks, Identity, Key, Request, Status, Tool}, host::{ExecutionMode, Instance},
    lanes, llvm::{self, IntervalDivisions, Literals}, plan::{DelayPolicy, Plan}, public::{LlvmOptions, Storage}};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{collections::HashSet, fs, path::{Path, PathBuf}, process::Command, sync::{Arc, Mutex, OnceLock}};

const GAIN: &str = "processor Gain {\n    input x: sample;\n    param gain: f32 = 0.5;\n    output y: sample;\n    process {\n        y = x * gain;\n    }\n}\n";
const POLY: &str = include_str!("fixtures/lanes/poly.aud");
const WAVES: &str = "table sine: f32[8] = [0.0, 0.707, 1.0, 0.707, 0.0, -0.707, -1.0, -0.707];\ntable saw: f32[4] = [-1.0, -0.5, 0.0, 0.5];\ntable spare: f32[3] = [9.0, 8.0, 7.0];\nprocessor Waves {\n    param pitch: f32 = 220.0;\n    state a: f32 = 0.0;\n    state b: f32 = 0.25;\n    output left: sample;\n    output right: sample;\n    process {\n        left = table_cycle(sine, a) * 0.5;\n        right = table_cycle(saw, b) + table_cycle(sine, b * 2.0);\n        let na = a + pitch / sample_rate;\n        a <- select(na >= 1.0, na - 1.0, na);\n        let nb = b + pitch * 1.5 / sample_rate;\n        b <- select(nb >= 1.0, nb - 1.0, nb);\n    }\n}\n";
const STEREO: &str = "processor Pan {\n    input x: sample;\n    param gain: f32 = 0.5;\n    output left: sample;\n    output right: sample;\n    process {\n        left = x * gain;\n        right = x * (1.0 - gain);\n    }\n}\n";
const LANES: Backend = Backend::LlvmLanes(lanes::Options::ALL);

fn root() -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL26")).join("cl26")
}

fn fresh(name: &str) -> PathBuf {
    let path = root().join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn identity() -> Identity {
    static IDENTITY: OnceLock<Identity> = OnceLock::new();
    IDENTITY.get_or_init(|| Identity::current().unwrap()).clone()
}

fn program(source: &str) -> Program { musicalqlang::compile(source, None).unwrap() }

fn plan(source: &str) -> Plan { Plan::lower_with_delays(&program(source), DelayPolicy::Ring).unwrap() }

fn internal(plan: &Plan, backend: Backend) -> Request<'_> {
    Request::Internal { plan, delays: DelayPolicy::Ring, backend, opt: 3, options: llvm::Options::default(), divisions: IntervalDivisions::Legacy,
        factory: Factory::for_plan(plan, backend) }
}

fn public(program: &Program, backend: Backend, events: bool) -> Request<'_> {
    Request::Public { program, backend, opt: 3, events, storage: Storage::Ssa, options: LlvmOptions::default(), factory: Factory::for_program(program) }
}

fn outputs(dir: &Path, stem: &str) -> Vec<(String, Vec<u8>)> {
    let mut found: Vec<(String, Vec<u8>)> = fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .filter(|name| name.starts_with(&format!("{stem}.")) && !name.ends_with(".build-state.json"))
        .map(|name| { let bytes = fs::read(dir.join(&name)).unwrap(); (name, bytes) }).collect();
    found.sort();
    found
}

fn same_outputs(label: &str, want: &[(String, Vec<u8>)], got: &[(String, Vec<u8>)]) {
    let names = |files: &[(String, Vec<u8>)]| files.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
    assert_eq!(names(want), names(got), "{label}: file lists");
    for ((name, a), (_, b)) in want.iter().zip(got) { assert!(a == b, "{label}: {name} differs"); }
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() { copy_dir(&entry.path(), &to.join(entry.file_name())); }
        else { fs::copy(entry.path(), to.join(entry.file_name())).unwrap(); }
    }
}

fn replace_entry(entry: &Path, with: &Path) {
    let _ = fs::remove_dir_all(entry);
    copy_dir(with, entry);
}

fn redigest(entry: &Path) {
    let mut lines = vec![format!("{}  key.json", sha256(&fs::read(entry.join("key.json")).unwrap()))];
    for folder in ["files", "reports"] {
        let mut names: Vec<String> = fs::read_dir(entry.join(folder)).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        names.sort();
        for name in names { lines.push(format!("{}  {folder}/{name}", sha256(&fs::read(entry.join(folder).join(&name)).unwrap()))); }
    }
    fs::write(entry.join("digests.txt"), lines.join("\n") + "\n").unwrap();
}

fn entries(cache_root: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(cache_root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|name| name.len() == 64 && name.bytes().all(|b| b.is_ascii_hexdigit())).collect();
    names.sort();
    names
}

fn temporaries(cache_root: &Path) -> Vec<String> {
    fs::read_dir(cache_root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).filter(|name| name.starts_with(".tmp-")).collect()
}

#[test]
fn c433_native_scratch_tables_readmit_code_proof_and_resources() {
    use musicalqcompiler::artifact::NATIVE_SCRATCH_TABLE_STEM;

    let source = include_str!("../docs/development/C430/numeric-tables.aud");
    let plan = plan(source);
    let request = Request::Internal { plan: &plan, delays: DelayPolicy::Ring, backend: Backend::Native, opt: 3,
        options: llvm::Options::default(), divisions: IntervalDivisions::Legacy, factory: Factory::Tables };
    let base = root().join("c433-numeric-tables");
    fs::create_dir_all(base.parent().unwrap()).unwrap();
    fs::create_dir(&base).unwrap();
    let admitted = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("artifacts/development-C430/review-01/build-03-data/c430-numeric-tables");
    let cache = Cache::open(&base.join("cache"), identity()).unwrap();
    let stem = NATIVE_SCRATCH_TABLE_STEM;
    let key = cache.key(&request).unwrap();
    assert_eq!(key.stem, stem);
    let entry = cache.entry(&key);
    let matches = |directory: &Path| {
        for suffix in ["dll","obj","bin","plan","descriptor.bin","metadata.json","table-audit.json"] {
            let name = format!("{stem}.{suffix}");
            let archived = fs::read(admitted.join("image").join(&name)).unwrap();
            let expected = if suffix == "metadata.json" {
                let text = String::from_utf8(archived).unwrap();
                let previous = "\"language_revision\": \"a3fe0e663b1cfe65f6a08a13e85e5cdb524f70a8\"";
                assert_eq!(text.matches(previous).count(), 1);
                assert_eq!(musicalqcompiler::LANGUAGE_REVISION, "92a9a07c04f36af034839e90415157a72ad70714");
                let current = format!("\"language_revision\": \"{}\"", musicalqcompiler::LANGUAGE_REVISION);
                text.replace(previous, &current).into_bytes()
            } else {
                archived
            };
            assert_eq!(fs::read(directory.join(&name)).unwrap(), expected, "{name}");
        }
    };
    let direct = base.join("direct");
    musicalqcompiler::artifact::build_table_native(&plan, &direct).unwrap();
    matches(&direct);
    let cold = base.join("cold");
    let outcome = cache.build(&request, &cold).unwrap();
    assert_eq!(outcome.status, Status::Miss("no entry".to_string()));
    matches(&cold);
    let served = base.join("served");
    assert_eq!(cache.build(&request, &served).unwrap().status, Status::Hit);
    matches(&served);
    let archived_map = fs::read(served.join(format!("{stem}.map"))).unwrap();
    let archived_proof = fs::read(served.join(format!("{stem}.table-audit.json"))).unwrap();
    let mut proof = archived_proof.clone();
    proof.extend_from_slice(b"\n");
    let object = fs::read(admitted.join("refused-approximate-root.obj")).unwrap();
    let mut binary = fs::read(admitted.join("image").join(format!("{stem}.bin"))).unwrap();
    binary[0] ^= 1;
    for (suffix, changed, expected) in [
        ("obj", object, "instruction mismatch"),
        ("table-audit.json", proof, "proof differs from the linked admission"),
        ("bin", binary, "text sidecar differs from the admitted object"),
    ] {
        let relative = format!("files/{stem}.{suffix}");
        fs::write(entry.join(&relative), &changed).unwrap();
        redigest(&entry);
        let recovered = cache.build(&request, &served).unwrap();
        let Status::Miss(reason) = recovered.status else { panic!("changed {suffix} did not refuse"); };
        assert!(reason.contains(expected), "{reason}");
        let quarantine = recovered.quarantined.unwrap();
        assert_eq!(fs::read(quarantine.join(&relative)).unwrap(), changed);
        matches(&served);
    }
    let previous = served.join(".musicalq-history").join(stem).join("attempt-000002/previous");
    assert_eq!(fs::read(previous.join(format!("{stem}.map"))).unwrap(), archived_map);
    assert_eq!(fs::read(previous.join(format!("{stem}.table-audit.json"))).unwrap(), archived_proof);
    let warm = base.join("warm");
    assert_eq!(cache.build(&request, &warm).unwrap().status, Status::Hit);
    matches(&warm);
}

#[test]
fn c437_exact_native_routes_refuse_inconsistent_text_sidecars() {
    let root = root().join("c437-native-text");
    fs::create_dir_all(root.parent().unwrap()).unwrap();
    fs::create_dir(&root).unwrap();
    for (label, source, backend) in [
        ("numeric", include_str!("../docs/development/C418/scalar-numeric.aud"), Backend::Native),
        ("ring", include_str!("../docs/development/C427/numeric-rings.aud"), Backend::Native),
        ("allocated", include_str!("../docs/development/C383/cycle.aud"), Backend::NativeAllocated),
    ] {
        let area = root.join(label);
        let plan = plan(source);
        let request = internal(&plan, backend);
        let cache = Cache::open(&area.join("cache"), identity()).unwrap();
        let key = cache.key(&request).unwrap();
        let entry = cache.entry(&key);
        let stem = key.stem;
        let cold = area.join("cold");
        let built = cache.build(&request, &cold).unwrap();
        assert_eq!(built.status, Status::Miss("no entry".into()));
        let text_name = format!("{stem}.bin");
        let text = fs::read(cold.join(&text_name)).unwrap();
        let mut changed = text.clone();
        changed[0] ^= 1;
        let relative = format!("files/{text_name}");
        fs::write(entry.join(&relative), &changed).unwrap();
        redigest(&entry);
        let recovered = area.join("recovered");
        let rebuilt = cache.build(&request, &recovered).unwrap();
        let Status::Miss(reason) = rebuilt.status else { panic!("{label} accepted changed text"); };
        assert!(reason.contains("text sidecar differs from the admitted object"), "{label}: {reason}");
        assert_eq!(fs::read(rebuilt.quarantined.unwrap().join(relative)).unwrap(), changed);
        let warm = area.join("warm");
        assert_eq!(cache.build(&request, &warm).unwrap().status, Status::Hit);
        for part in ["bin", "obj", "dll", "plan", "descriptor.bin", "metadata.json"] {
            let file = format!("{stem}.{part}");
            let expected = fs::read(cold.join(&file)).unwrap();
            assert_eq!(fs::read(recovered.join(&file)).unwrap(), expected);
            assert_eq!(fs::read(warm.join(&file)).unwrap(), expected);
        }
    }
}

fn input(channel: usize, frame: usize) -> f32 { ((frame * 7 + channel * 13) % 101) as f32 / 50.0 - 1.0 }

fn render(dll: &Path, plan: &Plan) -> (Vec<u32>, Vec<u32>) {
    const FRAMES: usize = 6_000;
    let (inputs, outputs, mono) = match &plan.channels {
        Some(channels) => (channels.inputs as usize, channels.outputs.len(), false),
        None => (usize::from(plan.has_input), 1, true),
    };
    let mut instance = unsafe { Instance::load(dll, plan, 48000.0).unwrap() };
    instance.set_execution_mode(ExecutionMode::Block);
    let given: Vec<Vec<f32>> = (0..inputs).map(|channel| (0..FRAMES).map(|at| input(channel, at)).collect()).collect();
    let mut out = vec![vec![f32::from_bits(0x7fc0_1545); FRAMES]; outputs];
    for at in (0..FRAMES).step_by(1000) {
        let mut slices: Vec<&mut [f32]> = out.iter_mut().map(|channel| &mut channel[at..at + 1000]).collect();
        if mono {
            let one: &[f32] = if inputs == 1 { &given[0][at..at + 1000] } else { &[] };
            instance.process(one, slices.remove(0)).unwrap();
        } else {
            let all: Vec<&[f32]> = given.iter().map(|channel| &channel[at..at + 1000]).collect();
            instance.process_channels(&all, &mut slices).unwrap();
        }
    }
    (out.concat().iter().map(|sample| sample.to_bits()).collect(), instance.state().to_vec())
}

#[test]
fn sha256_matches_the_nist_vectors() {
    assert_eq!(sha256(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
    assert_eq!(sha256(&vec![b'a'; 1_000_000]), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
}

fn hit_case(name: &str, request: &Request, render_plan: Option<&Plan>) {
    let base = fresh(&format!("hit-{name}"));
    let cache = Cache::open(&base.join("cache"), identity()).unwrap();
    let stem = request.stem();
    let first = cache.build(request, &base.join("first")).unwrap();
    assert_eq!(first.status, Status::Miss("no entry".into()), "{name}: {}", first.summary());
    assert!(first.stored.starts_with("stored "), "{name}: {}", first.summary());
    let entry = first.entry.clone().unwrap();
    let first_folder = fs::canonicalize(base.join("first")).unwrap().display().to_string();
    for report in fs::read_dir(entry.join("reports")).unwrap() {
        let bytes = fs::read(report.unwrap().path()).unwrap();
        assert!(!bytes.windows(first_folder.len()).any(|w| w == first_folder.as_bytes()), "{name}: a stored report names the build folder");
    }
    let served = base.join("a-second-and-longer-output-folder");
    let hit = cache.build(request, &served).unwrap();
    assert_eq!(hit.status, Status::Hit, "{name}: {}", hit.summary());
    let hit_files = outputs(&served, &stem);
    let kept = base.join("hit-copy");
    fs::create_dir_all(&kept).unwrap();
    fs::copy(served.join(format!("{stem}.dll")), kept.join(format!("{stem}.dll"))).unwrap();
    let (fresh_dll, _) = cache::dispatch(request, &fs::canonicalize(&served).unwrap()).unwrap();
    same_outputs(name, &outputs(&served, &stem), &hit_files);
    if let Some(plan) = render_plan {
        let want = render(&fresh_dll, plan);
        let got = render(&kept.join(format!("{stem}.dll")), plan);
        assert!(want == got, "{name}: the hit's render differs from the fresh build's");
        assert!(name.contains("lanes") && !name.contains("tables") || want.0.iter().any(|bits| *bits != 0), "{name}: the render is silent");
    }
}

#[test]
fn a_hit_equals_a_fresh_build_on_internal_routes() {
    let gain = plan(GAIN);
    let poly = plan(POLY);
    let waves = plan(WAVES);
    hit_case("llvm", &internal(&gain, Backend::Llvm), Some(&gain));
    let interned = Request::Internal { plan: &gain, delays: DelayPolicy::Ring, backend: Backend::Llvm, opt: 0,
        options: llvm::Options { literals: Literals::Interned, tick_noimplicitfloat: true }, divisions: IntervalDivisions::FirstFrame, factory: Factory::Plain };
    hit_case("llvm-interned-o0", &interned, Some(&gain));
    hit_case("native", &internal(&gain, Backend::Native), Some(&gain));
    hit_case("lanes", &internal(&poly, LANES), Some(&poly));
    hit_case("tables", &internal(&waves, Backend::Llvm), Some(&waves));
    hit_case("lanes-tables", &internal(&waves, LANES), Some(&waves));
}

#[test]
fn a_hit_equals_a_fresh_build_on_public_routes() {
    let gain = program(GAIN);
    let poly = program(POLY);
    let waves = program(WAVES);
    hit_case("public-ssa", &public(&gain, Backend::Llvm, false), None);
    hit_case("public-ssa-events", &public(&gain, Backend::Llvm, true), None);
    hit_case("public-legacy-native", &Request::Public { program: &gain, backend: Backend::Native, opt: 3, events: false, storage: Storage::Legacy,
        options: LlvmOptions::default(), factory: Factory::Plain }, None);
    hit_case("public-lanes", &public(&poly, LANES, false), None);
    hit_case("public-tables", &public(&waves, Backend::Llvm, true), None);
}

fn tamper_key(entry: &Path, field: &str) {
    let text = fs::read_to_string(entry.join("key.json")).unwrap();
    let mut fields = cache::parse_fields(&text).unwrap();
    let slot = fields.iter_mut().find(|(name, _)| name == field).unwrap_or_else(|| panic!("no field {field}"));
    slot.1.push('~');
    let lines: Vec<String> = fields.iter().map(|(name, value)| format!("  {}: {}", cache::quote(name), cache::quote(value))).collect();
    fs::write(entry.join("key.json"), format!("{{\n{}\n}}\n", lines.join(",\n"))).unwrap();
}

fn field_names(key: &Key) -> Vec<String> { key.fields().into_iter().map(|(name, _)| name).collect() }

fn tool_names(prefix: &str, tool: Tool) -> Vec<String> {
    let Tool { path, sha256, version } = tool;
    let _ = (path, sha256, version);
    ["path", "sha256", "version"].iter().map(|part| format!("{prefix}.{part}")).collect()
}

fn named_fields(key: Key) -> Vec<String> {
    let Key { schema, abi, factory, backend, lanes, llvm_options, interval_divisions, delays, public_options, llvm_opt, descriptor, plan,
        plan_record, program, layout, channels, compiler, compiler_version, language_revision, clang, lld_link, llvm_objdump, llvm_readobj,
        tool_configs, environment, target, features, numerical_policy, numerical_version, numerical_schema, fp_mode, stem } = key;
    let _ = (schema, abi, factory, backend, lanes, llvm_options, interval_divisions, delays, public_options, llvm_opt, descriptor, plan, plan_record,
        program, layout, channels, compiler, compiler_version, language_revision, tool_configs, environment, target, features, numerical_policy,
        numerical_version, numerical_schema, fp_mode, stem);
    let mut names: Vec<String> = ["schema", "abi", "factory", "backend", "lanes", "llvm_options", "interval_divisions", "delays", "public_options",
        "llvm_opt", "descriptor", "plan", "plan_record", "program", "layout", "channels", "compiler", "compiler_version", "language_revision"]
        .iter().map(|name| name.to_string()).collect();
    for (prefix, tool) in [("clang", clang), ("lld_link", lld_link), ("llvm_objdump", llvm_objdump), ("llvm_readobj", llvm_readobj)] { names.extend(tool_names(prefix, tool)); }
    names.extend(["tool_configs", "environment", "target", "features", "numerical_policy", "numerical_version", "numerical_schema", "fp_mode", "stem"]
        .iter().map(|name| name.to_string()));
    names
}

#[test]
fn every_key_field_is_compared_against_key_json() {
    let base = fresh("fields");
    let gain = plan(GAIN);
    let request = internal(&gain, Backend::Llvm);
    let cache = Cache::open(&base.join("cache"), identity()).unwrap();
    let out = base.join("out");
    assert!(cache.build(&request, &out).unwrap().stored.starts_with("stored "));
    let key = cache.key(&request).unwrap();
    let names = named_fields(key.clone());
    assert_eq!(names, field_names(&key), "the test's field list and the key's");
    let entry = cache.entry(&key);
    let pristine = base.join("pristine");
    copy_dir(&entry, &pristine);
    for name in &names {
        replace_entry(&entry, &pristine);
        tamper_key(&entry, name);
        redigest(&entry);
        let outcome = cache.build(&request, &out).unwrap();
        assert_eq!(outcome.status, Status::Miss(format!("key field {name} differs")), "{}", outcome.summary());
        assert!(outcome.quarantined.as_ref().is_some_and(|path| path.exists()), "{name}: the refused entry was not moved aside");
        assert!(outcome.stored.starts_with("stored "), "{name}: {}", outcome.summary());
    }
    replace_entry(&entry, &pristine);
    let outcome = cache.build(&request, &out).unwrap();
    assert_eq!(outcome.status, Status::Hit, "{}", outcome.summary());
}

fn differing(a: &Key, b: &Key) -> Vec<String> {
    a.fields().into_iter().zip(b.fields()).filter(|(x, y)| x != y).map(|(x, _)| x.0).collect()
}

fn with(id: &Identity, change: impl Fn(&mut Identity)) -> Identity { let mut changed = id.clone(); change(&mut changed); changed }

#[test]
fn every_key_field_follows_its_input() {
    let base = fresh("inputs");
    let gain_plan = plan(GAIN);
    let gain_program = program(GAIN);
    let lower = plan(&GAIN.replace("0.5", "0.25"));
    let spaced = plan(&GAIN.replace("x * gain", "x  *  gain"));
    let renamed = program(&GAIN.replace("gain", "gaim"));
    let stereo = plan(STEREO);
    let poly = plan(POLY);
    let id = identity();
    let root_request = internal(&gain_plan, Backend::Llvm);
    let public_request = public(&gain_program, Backend::Llvm, false);
    let llvm_with = |opt: u8, options: llvm::Options, divisions: IntervalDivisions, delays: DelayPolicy, factory: Factory| Request::Internal {
        plan: &gain_plan, delays, backend: Backend::Llvm, opt, options, divisions, factory };
    let plain = llvm::Options::default();
    let mut cases: Vec<(String, Request, Request, Identity)> = vec![
        ("abi".into(), root_request, public(&gain_program, Backend::Llvm, false), id.clone()),
        ("factory".into(), root_request, llvm_with(3, plain, IntervalDivisions::Legacy, DelayPolicy::Ring, Factory::Tables), id.clone()),
        ("backend".into(), root_request, internal(&gain_plan, Backend::Native), id.clone()),
        ("lanes".into(), internal(&poly, LANES), internal(&poly, Backend::LlvmLanes(lanes::Options { guard_min: 11, ..lanes::Options::ALL })), id.clone()),
        ("llvm_options".into(), root_request, llvm_with(3, llvm::Options { literals: Literals::Interned, tick_noimplicitfloat: false },
            IntervalDivisions::Legacy, DelayPolicy::Ring, Factory::Plain), id.clone()),
        ("interval_divisions".into(), root_request, llvm_with(3, plain, IntervalDivisions::FirstFrame, DelayPolicy::Ring, Factory::Plain), id.clone()),
        ("delays".into(), root_request, llvm_with(3, plain, IntervalDivisions::Legacy, DelayPolicy::Fixed, Factory::Plain), id.clone()),
        ("public_options".into(), public_request, Request::Public { program: &gain_program, backend: Backend::Llvm, opt: 3, events: false, storage: Storage::Ssa,
            options: LlvmOptions { literals: Literals::Interned, recompute_copy_pointers: false }, factory: Factory::Plain }, id.clone()),
        ("llvm_opt".into(), root_request, llvm_with(0, plain, IntervalDivisions::Legacy, DelayPolicy::Ring, Factory::Plain), id.clone()),
        ("descriptor".into(), root_request, internal(&lower, Backend::Llvm), id.clone()),
        ("plan".into(), root_request, internal(&spaced, Backend::Llvm), id.clone()),
        ("plan_record".into(), root_request, internal(&spaced, Backend::Llvm), id.clone()),
        ("program".into(), public_request, public(&renamed, Backend::Llvm, false), id.clone()),
        ("layout".into(), public_request, Request::Public { program: &gain_program, backend: Backend::Llvm, opt: 3, events: false, storage: Storage::Legacy,
            options: LlvmOptions::default(), factory: Factory::Plain }, id.clone()),
        ("channels".into(), root_request, internal(&stereo, Backend::Llvm), id.clone()),
        ("compiler".into(), root_request, root_request, with(&id, |changed| changed.compiler_sha256 = sha256(b"another compiler"))),
        ("compiler_version".into(), root_request, root_request, with(&id, |changed| changed.compiler_version.push('~'))),
        ("language_revision".into(), root_request, root_request, with(&id, |changed| changed.language_revision.push('~'))),
        ("tool_configs".into(), root_request, root_request, with(&id, |changed| changed.tool_configs.push('~'))),
        ("environment".into(), root_request, root_request, with(&id, |changed| changed.environment.push('~'))),
        ("features".into(), internal(&poly, LANES), internal(&poly, Backend::LlvmLanes(lanes::Options::WIDE)), id.clone()),
        ("numerical_policy".into(), root_request, root_request, with(&id, |changed| changed.numerical_policy.push('~'))),
        ("numerical_version".into(), root_request, root_request, with(&id, |changed| changed.numerical_version += 1)),
        ("numerical_schema".into(), root_request, root_request, with(&id, |changed| changed.numerical_schema += 1)),
        ("fp_mode".into(), root_request, root_request, with(&id, |changed| changed.fp_mode ^= 0x40)),
        ("stem".into(), root_request, internal(&gain_plan, Backend::NativeAllocated), id.clone()),
    ];
    for (index, prefix) in ["clang", "lld_link", "llvm_objdump", "llvm_readobj"].iter().enumerate() {
        cases.push((format!("{prefix}.path"), root_request, root_request, with(&id, |changed| changed.tools[index].path.push('~'))));
        cases.push((format!("{prefix}.sha256"), root_request, root_request, with(&id, |changed| changed.tools[index].sha256 = sha256(b"a copied tool"))));
        cases.push((format!("{prefix}.version"), root_request, root_request, with(&id, |changed| changed.tools[index].version.push('~'))));
    }
    let constants = ["schema", "target"];
    let mut covered: Vec<String> = cases.iter().map(|case| case.0.clone()).chain(constants.iter().map(|name| name.to_string())).collect();
    let mut all = field_names(&Key::new(&root_request, &id).unwrap());
    all.sort();
    covered.sort();
    assert_eq!(covered, all, "every key field has an input case or is a constant of this compiler");
    for (index, (name, before, after, changed)) in cases.iter().enumerate() {
        let old = Key::new(before, &id).unwrap();
        let new = Key::new(after, changed).unwrap();
        let fields = differing(&old, &new);
        assert!(fields.contains(name), "{name}: changing its input changed {fields:?}");
        let cache = Cache::open(&base.join(format!("cache-{index}")), id.clone()).unwrap();
        let first = cache.build(before, &base.join(format!("before-{index}"))).unwrap();
        assert!(first.stored.starts_with("stored ") && first.status != Status::Hit, "{name}: {}", first.summary());
        let later = Cache::open(&base.join(format!("cache-{index}")), changed.clone()).unwrap();
        let outcome = later.build(after, &base.join(format!("after-{index}"))).unwrap();
        assert_eq!(outcome.status, Status::Miss("no entry".into()), "{name}: {}", outcome.summary());
        assert!(first.entry.as_ref().unwrap().exists(), "{name}: the first entry was disturbed");
    }
    let plan_only = differing(&Key::new(&root_request, &id).unwrap(), &Key::new(&internal(&spaced, Backend::Llvm), &id).unwrap());
    assert_eq!(plan_only, ["plan", "plan_record"], "a change of source spans alone is not in the descriptor");
    let program_only = differing(&Key::new(&public_request, &id).unwrap(), &Key::new(&public(&renamed, Backend::Llvm, false), &id).unwrap());
    assert!(!program_only.contains(&"descriptor".to_string()) && program_only.contains(&"program".to_string()), "{program_only:?}");
}

fn backends() -> Vec<Backend> {
    let all = vec![Backend::Llvm, Backend::Native, Backend::NativeAllocated, LANES];
    for backend in &all { match backend { Backend::Llvm | Backend::Native | Backend::NativeAllocated | Backend::LlvmLanes(_) => {} } }
    all
}

fn literal_policies() -> Vec<Literals> {
    let all = vec![Literals::Legacy, Literals::Interned];
    for literals in &all { match literals { Literals::Legacy | Literals::Interned => {} } }
    all
}

fn division_policies() -> Vec<IntervalDivisions> {
    let all = vec![IntervalDivisions::Legacy, IntervalDivisions::FirstFrame];
    for divisions in &all { match divisions { IntervalDivisions::Legacy | IntervalDivisions::FirstFrame => {} } }
    all
}

fn delay_policies() -> Vec<DelayPolicy> {
    let all = vec![DelayPolicy::Fixed, DelayPolicy::Ring, DelayPolicy::RingAlways];
    for delays in &all { match delays { DelayPolicy::Fixed | DelayPolicy::Ring | DelayPolicy::RingAlways => {} } }
    all
}

fn storages() -> Vec<Storage> {
    let all = vec![Storage::Legacy, Storage::Compact, Storage::Ssa];
    for storage in &all { match storage { Storage::Legacy | Storage::Compact | Storage::Ssa => {} } }
    all
}

fn factories() -> Vec<Factory> {
    let all = vec![Factory::Plain, Factory::Tables, Factory::NativeTables, Factory::NativeRings];
    for factory in &all { match factory { Factory::Plain | Factory::Tables | Factory::NativeTables | Factory::NativeRings => {} } }
    all
}

fn lane_variants() -> Vec<(&'static str, lanes::Options)> {
    let all = lanes::Options::ALL;
    let lanes::Options { lanes, resident, hoist, skip, wide, probe_depth, blocks, selects, guard_min, pack_outputs, guarded_avx2: _ } = all;
    vec![("all", all), ("lanes", lanes::Options { lanes: !lanes, ..all }), ("resident", lanes::Options { resident: !resident, ..all }),
        ("hoist", lanes::Options { hoist: !hoist, ..all }), ("skip", lanes::Options { skip: !skip, ..all }), ("wide", lanes::Options { wide: !wide, ..all }),
        ("probe_depth", lanes::Options { probe_depth: probe_depth + 8192, ..all }), ("blocks", lanes::Options { blocks: !blocks, ..all }),
        ("selects", lanes::Options { selects: !selects, ..all }), ("guard_min", lanes::Options { guard_min: guard_min + 1, ..all }),
        ("pack_outputs", lanes::Options { pack_outputs: !pack_outputs, ..all })]
}

#[test]
fn every_build_option_reaches_the_key() {
    let id = identity();
    let gain_plan = plan(GAIN);
    let gain_program = program(GAIN);
    let stereo_plan = plan(STEREO);
    let stereo_program = program(STEREO);
    let mut keys: Vec<(String, String)> = Vec::new();
    let llvm::Options { literals: _, tick_noimplicitfloat: _ } = llvm::Options::default();
    let LlvmOptions { literals: _, recompute_copy_pointers: _ } = LlvmOptions::default();
    let mut backends_with_lanes = backends();
    backends_with_lanes.extend(lane_variants().into_iter().skip(1).map(|(_, options)| Backend::LlvmLanes(options)));
    for (shape, plan) in [("mono", &gain_plan), ("stereo", &stereo_plan)] {
        for backend in &backends_with_lanes { for literals in literal_policies() { for tick_noimplicitfloat in [false, true] { for divisions in division_policies() {
            for delays in delay_policies() { for opt in [0u8, 3] { for factory in factories() {
                let request = Request::Internal { plan, delays, backend: *backend, opt, options: llvm::Options { literals, tick_noimplicitfloat }, divisions, factory };
                keys.push((format!("internal {shape} {backend:?} {literals:?} tick={tick_noimplicitfloat} {divisions:?} {delays:?} O{opt} {factory:?}"),
                    Key::new(&request, &id).unwrap().hash()));
            } } }
        } } } }
    }
    for (shape, program, shapes) in [("mono", &gain_program, storages()), ("stereo", &stereo_program, vec![Storage::Ssa])] {
        for backend in &backends_with_lanes { for storage in &shapes { for events in [false, true] { for literals in literal_policies() {
            for recompute_copy_pointers in [false, true] { for opt in [0u8, 3] { for factory in factories() {
                let request = Request::Public { program, backend: *backend, opt, events, storage: *storage, options: LlvmOptions { literals, recompute_copy_pointers }, factory };
                keys.push((format!("public {shape} {backend:?} {storage:?} events={events} {literals:?} recompute={recompute_copy_pointers} O{opt} {factory:?}"),
                    Key::new(&request, &id).unwrap().hash()));
            } } }
        } } } }
    }
    let mut seen: HashSet<&str> = HashSet::new();
    for (label, hash) in &keys { assert!(seen.insert(hash), "{label} shares its key with another option set"); }
    assert!(keys.len() > 4000, "{} option sets", keys.len());
}

fn adversarial(label: &str, cache: &Cache, request: &Request, entry: &Path, pristine: &Path, out: &Path, change: &dyn Fn(&Path), reason: &str, dll: &[u8], stem: &str) {
    replace_entry(entry, pristine);
    change(entry);
    let outcome = cache.build(request, out).unwrap();
    assert_eq!(outcome.status, Status::Miss(reason.to_string()), "{label}: {}", outcome.summary());
    let quarantined = outcome.quarantined.clone().unwrap_or_else(|| panic!("{label}: the refused entry stayed in place"));
    assert!(quarantined.starts_with(cache.root()) && quarantined.exists(), "{label}: {}", quarantined.display());
    assert!(outcome.stored.starts_with("stored "), "{label}: {}", outcome.summary());
    assert!(fs::read(out.join(format!("{stem}.dll"))).unwrap() == dll, "{label}: the rebuilt DLL differs");
    let again = cache.build(request, out).unwrap();
    assert_eq!(again.status, Status::Hit, "{label}: {}", again.summary());
}

#[test]
fn corrupt_stale_and_misplaced_entries_are_refused_and_rebuilt() {
    let base = fresh("adversarial");
    let gain = plan(GAIN);
    let other = plan(&GAIN.replace("0.5", "0.25"));
    let a = internal(&gain, Backend::Llvm);
    let b = internal(&other, Backend::Llvm);
    let a0 = Request::Internal { plan: &gain, delays: DelayPolicy::Ring, backend: Backend::Llvm, opt: 0, options: llvm::Options::default(),
        divisions: IntervalDivisions::Legacy, factory: Factory::Plain };
    let cache = Cache::open(&base.join("cache"), identity()).unwrap();
    let mut pristine = Vec::new();
    for (name, request) in [("a", &a), ("b", &b), ("a0", &a0)] {
        let built = cache.build(request, &base.join(name)).unwrap();
        assert!(built.stored.starts_with("stored "), "{}", built.summary());
        let copy = base.join(format!("pristine-{name}"));
        copy_dir(built.entry.as_ref().unwrap(), &copy);
        pristine.push(copy);
    }
    let (pa, pb, pa0) = (pristine[0].clone(), pristine[1].clone(), pristine[2].clone());
    let entry = cache.entry(&cache.key(&a).unwrap());
    let dll = fs::read(pa.join("files/llvm.dll")).unwrap();
    let edit = |path: PathBuf, change: &dyn Fn(&mut Vec<u8>)| { let mut bytes = fs::read(&path).unwrap(); change(&mut bytes); fs::write(&path, bytes).unwrap(); };
    let cases: Vec<(&str, Box<dyn Fn(&Path)>, &str)> = vec![
        ("a truncated DLL", Box::new(|e: &Path| edit(e.join("files/llvm.dll"), &|bytes| { let half = bytes.len() / 2; bytes.truncate(half); })),
            "the digest of files/llvm.dll differs"),
        ("a flipped byte in the DLL", Box::new(|e: &Path| edit(e.join("files/llvm.dll"), &|bytes| { let at = bytes.len() / 2; bytes[at] ^= 0x10; })),
            "the digest of files/llvm.dll differs"),
        ("edited metadata", Box::new(|e: &Path| edit(e.join("files/llvm.metadata.json"), &|bytes| bytes.insert(2, b' '))),
            "the digest of files/llvm.metadata.json differs"),
        ("an edited key.json", Box::new(|e: &Path| tamper_key(e, "llvm_opt")), "the digest of key.json differs"),
        ("key.json made to match over another program's payload", Box::new(|e: &Path| { replace_entry(e, &pb); fs::copy(pa.join("key.json"), e.join("key.json")).unwrap(); redigest(e); }),
            "the stored descriptor is not the key's"),
        ("key.json made to match over another opt level's payload", Box::new(|e: &Path| { replace_entry(e, &pa0); fs::copy(pa.join("key.json"), e.join("key.json")).unwrap(); redigest(e); }),
            "the stored metadata is not the key's"),
        ("an entry copied in from another key's directory", Box::new(|e: &Path| replace_entry(e, &pb)), "key field descriptor differs"),
        ("a missing payload file", Box::new(|e: &Path| fs::remove_file(e.join("files/llvm.plan")).unwrap()), "files/llvm.plan is missing"),
        ("an unlisted file", Box::new(|e: &Path| fs::write(e.join("files/llvm.extra"), b"x").unwrap()), "files/llvm.extra is not in the digest list"),
        ("a DLL that is not this module's", Box::new(|e: &Path| { fs::copy(pb.join("files/llvm.dll"), e.join("files/llvm.dll")).unwrap(); redigest(e); }),
            "the stored DLL does not hold the module descriptor"),
        ("an object that is not this module's", Box::new(|e: &Path| { fs::copy(pb.join("files/llvm.obj"), e.join("files/llvm.obj")).unwrap(); redigest(e); }),
            "the stored object does not hold the module descriptor"),
        ("a listed file the route does not produce", Box::new(|e: &Path| { fs::write(e.join("files/llvm.exp"), b"x").unwrap(); redigest(e); }),
            "llvm.exp is not a file this route produces"),
        ("a listed native file on the llvm route", Box::new(|e: &Path| { fs::write(e.join("files/llvm.bin"), b"x").unwrap(); redigest(e); }),
            "llvm.bin is not a file this route produces"),
    ];
    for (label, change, reason) in &cases {
        adversarial(label, &cache, &a, &entry, &pa, &base.join("out"), change.as_ref(), reason, &dll, "llvm");
    }
    let gain_program = program(GAIN);
    let public_request = public(&gain_program, Backend::Llvm, false);
    let built = cache.build(&public_request, &base.join("public")).unwrap();
    let public_entry = built.entry.clone().unwrap();
    let public_pristine = base.join("pristine-public");
    copy_dir(&public_entry, &public_pristine);
    let public_dll = fs::read(public_pristine.join("files/public-llvm.dll")).unwrap();
    adversarial("a public image that fails its check", &cache, &public_request, &public_entry, &public_pristine, &base.join("public-out"),
        &|e: &Path| { edit(e.join("files/public-llvm.dll"), &|bytes| bytes[1] = b'X'); redigest(e); }, "public image rejected: DOS signature", &public_dll, "public-llvm");
    let level_program = program(&GAIN.replace("gain", "level"));
    let level = cache.build(&public(&level_program, Backend::Llvm, false), &base.join("public-level")).unwrap();
    assert!(level.stored.starts_with("stored "), "{}", level.summary());
    let other = base.join("pristine-public-level");
    copy_dir(level.entry.as_ref().unwrap(), &other);
    let swap = |names: &'static [&'static str]| { let other = other.clone(); move |e: &Path| {
        for name in names { fs::copy(other.join("files").join(name), e.join("files").join(name)).unwrap(); }
        redigest(e);
    } };
    let public_cases: Vec<(&str, Box<dyn Fn(&Path)>, &str)> = vec![
        ("another program's valid public DLL", Box::new(swap(&["public-llvm.dll"])), "the stored public DLL does not carry this module's layout fingerprint"),
        ("another program's valid public DLL and object", Box::new(swap(&["public-llvm.dll", "public-llvm.obj"])),
            "the stored public DLL does not carry this module's layout fingerprint"),
        ("another program's public object", Box::new(swap(&["public-llvm.obj"])), "the stored public object does not carry this module's layout fingerprint"),
        ("another program's public metadata", Box::new(swap(&["public-llvm.metadata.json"])), "the stored metadata does not record this module's layout"),
        ("a listed public file the route does not produce", Box::new(|e: &Path| { fs::write(e.join("files/public-llvm.exp"), b"x").unwrap(); redigest(e); }),
            "public-llvm.exp is not a file this route produces"),
    ];
    for (label, change, reason) in &public_cases {
        adversarial(label, &cache, &public_request, &public_entry, &public_pristine, &base.join("public-out"), change.as_ref(), reason, &public_dll, "public-llvm");
    }
}

#[test]
fn c356_digest_manifest_bound_preserves_valid_entries_and_rebuilds_oversized_entries() {
    let base = fresh("c356-digest-manifest");
    let output = base.join("output");
    let plan = plan(GAIN);
    let request = internal(&plan, Backend::Llvm);
    let cache = Cache::open(&base.join("cache"), identity()).unwrap();
    let cold = cache.build(&request, &output).unwrap();
    let entry = cold.entry.unwrap();
    let manifest = entry.join("digests.txt");
    let canonical = fs::read_to_string(&manifest).unwrap();
    let expected = outputs(&output, "llvm");

    let crlf = canonical.lines().collect::<Vec<_>>().join("\r\n");
    fs::write(&manifest, &crlf).unwrap();
    let warm = cache.build(&request, &output).unwrap();
    assert_eq!(warm.status, Status::Hit, "CRLF manifest without a final newline");
    same_outputs("compatible manifest", &expected, &outputs(&output, "llvm"));

    let mut oversized = canonical.as_bytes().to_vec();
    oversized.resize(16 * 1024, b' ');
    fs::write(&manifest, &oversized).unwrap();
    let rebuilt = cache.build(&request, &output).unwrap();
    assert_eq!(rebuilt.status, Status::Miss("digests.txt exceeds the schema size bound".into()));
    let quarantined = rebuilt.quarantined.expect("original oversized entry retained");
    assert_eq!(fs::read(quarantined.join("digests.txt")).unwrap(), oversized);
    assert_eq!(fs::read_to_string(&manifest).unwrap(), canonical);
    same_outputs("rebuilt entry", &expected, &outputs(&output, "llvm"));
    assert_eq!(cache.build(&request, &output).unwrap().status, Status::Hit);
}

#[test]
fn c358_plain_native_cache_binds_same_layout_code_in_every_public_mode() {
    let base = fresh("c358-native-binding");
    let gain = program(GAIN);
    let other = program(&GAIN.replace("x * gain", "x + gain"));
    for (label, storage, events) in [
        ("legacy-ordinary", Storage::Legacy, false),
        ("legacy-events", Storage::Legacy, true),
        ("compact-ordinary", Storage::Compact, false),
        ("compact-events", Storage::Compact, true),
    ] {
        let area = base.join(label);
        let cache = Cache::open(&area.join("cache"), identity()).unwrap();
        let for_program = |program| Request::Public {
            program, backend: Backend::Native, opt: 3, events, storage,
            options: LlvmOptions::default(), factory: Factory::Plain,
        };
        let request = for_program(&gain);
        let output = area.join("output");
        let original = cache.build(&request, &output).unwrap();
        let entry = original.entry.unwrap();
        let original_bytes = outputs(&output, "public-native");
        let pristine = area.join("pristine");
        copy_dir(&entry, &pristine);

        let alternate = cache.build(&for_program(&other), &area.join("alternate")).unwrap();
        let foreign = alternate.entry.unwrap().join("files");
        assert!(original.stored.starts_with("stored ") && alternate.stored.starts_with("stored "));
        assert_ne!(entry, foreign.parent().unwrap());
        let primary = fs::read_to_string(pristine.join("files/public-native.metadata.json")).unwrap();
        let secondary = fs::read_to_string(foreign.join("public-native.metadata.json")).unwrap();
        for key in ["public_state_bytes", "layout_fingerprint"] {
            let prefix = format!("\"{key}\":");
            let field = |record: &str| record.lines().find(|line| line.trim_start().starts_with(&prefix))
                .unwrap().to_owned();
            assert_eq!(field(&primary), field(&secondary), "{label} {key}");
        }
        let dll = fs::read(pristine.join("files/public-native.dll")).unwrap();
        assert_ne!(dll, fs::read(foreign.join("public-native.dll")).unwrap());
        assert_eq!(cache.build(&request, &output).unwrap().status, Status::Hit);
        same_outputs(label, &original_bytes, &outputs(&output, "public-native"));

        for (changed, reason) in [
            (&["obj"][..], "the stored public Native object differs from the requested Program's exact encoding"),
            (&["dll"][..], "public image rejected: Native linked text differs from the requested encoding"),
            (&["obj", "dll"][..], "the stored public Native object differs from the requested Program's exact encoding"),
        ] {
            let swap = |directory: &Path| {
                for extension in changed {
                    let name = format!("public-native.{extension}");
                    fs::copy(foreign.join(&name), directory.join("files").join(name)).unwrap();
                }
                redigest(directory);
            };
            adversarial(label, &cache, &request, &entry, &pristine, &output, &swap, reason, &dll, "public-native");
            same_outputs(label, &original_bytes, &outputs(&output, "public-native"));
        }
    }
}

#[test]
fn every_route_has_the_files_it_is_expected_to_have() {
    let gain_plan = plan(GAIN);
    let gain_program = program(GAIN);
    let names = |request: &Request| cache::expected_payload(request).into_iter().map(str::to_string).collect::<Vec<_>>();
    let common = ["commands.txt", "descriptor.bin", "disassembly.txt", "dll", "headers.txt", "lib", "metadata.json", "obj", "plan"];
    let with = |extra: &[&str]| { let mut all: Vec<String> = common.iter().chain(extra).map(|name| name.to_string()).collect(); all.sort(); all };
    assert_eq!(names(&internal(&gain_plan, Backend::Llvm)), with(&["ll", "optimized.ll"]));
    assert_eq!(names(&internal(&gain_plan, LANES)), with(&["ll", "optimized.ll", "lanes.txt"]));
    assert_eq!(names(&internal(&gain_plan, Backend::Native)), with(&["bin", "s"]));
    assert_eq!(names(&internal(&gain_plan, Backend::NativeAllocated)), with(&["allocation.json", "allocation.txt", "bin", "s"]));
    assert_eq!(names(&public(&gain_program, Backend::Llvm, false)), with(&["ll", "object-diagnostics.json", "optimized.ll", "program.txt"]));
    assert_eq!(names(&Request::Public { program: &gain_program, backend: Backend::Native, opt: 3, events: false, storage: Storage::Compact,
        options: LlvmOptions::default(), factory: Factory::Plain }), with(&["bin", "compact.txt", "object-diagnostics.json", "program.txt", "s"]));
}

#[test]
fn an_entry_needing_a_feature_the_cpu_lacks_is_refused_and_rebuilt() {
    let base = fresh("cpu");
    let poly = plan(POLY);
    let request = internal(&poly, Backend::LlvmLanes(lanes::Options::WIDE));
    let id = identity();
    assert!(id.running_features.iter().any(|feature| feature == "avx2"), "this test needs a CPU with AVX2: {:?}", id.running_features);
    let cache = Cache::open(&base.join("cache"), id.clone()).unwrap();
    let first = cache.build(&request, &base.join("out")).unwrap();
    assert!(first.stored.starts_with("stored "), "{}", first.summary());
    assert_eq!(first.key.as_ref().unwrap().features, "sse2,avx2");
    let lacking = Cache::open(&base.join("cache"), with(&id, |changed| changed.running_features.retain(|feature| feature != "avx2"))).unwrap();
    let outcome = lacking.build(&request, &base.join("out")).unwrap();
    assert_eq!(outcome.status, Status::Miss("the running CPU lacks avx2".into()), "{}", outcome.summary());
    assert!(outcome.quarantined.as_ref().is_some_and(|path| path.exists()));
    assert_eq!(outcome.stored, "not stored: the new entry fails its own check: the running CPU lacks avx2");
    let narrow = internal(&poly, LANES);
    assert!(lacking.build(&narrow, &base.join("narrow")).unwrap().stored.starts_with("stored "));
    assert_eq!(lacking.build(&narrow, &base.join("narrow")).unwrap().status, Status::Hit);
}

#[test]
fn killed_writer_child() {
    let Some(target) = std::env::var_os("CL26_KILLED_WRITER") else { return };
    let target = PathBuf::from(target);
    let gain = plan(GAIN);
    let hooks = Hooks { before_rename: Some(Arc::new(|temporary: &Path| {
        println!("READY {}", temporary.display());
        use std::io::Write;
        std::io::stdout().flush().unwrap();
        loop { std::thread::sleep(std::time::Duration::from_secs(1)); }
    })) };
    let cache = Cache::with_hooks(&target.join("cache"), identity(), hooks).unwrap();
    cache.build(&internal(&gain, Backend::Llvm), &target.join("child-out")).unwrap();
}

#[test]
fn a_killed_writers_temporary_directory_is_ignored_then_cleaned() {
    use std::io::BufRead;
    let base = fresh("killed");
    let mut child = Command::new(std::env::current_exe().unwrap()).args(["killed_writer_child", "--exact", "--nocapture", "--test-threads=1"])
        .env("CL26_KILLED_WRITER", &base).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut temporary = None;
    for line in std::io::BufReader::new(child.stdout.take().unwrap()).lines() {
        let line = line.unwrap();
        if let Some(at) = line.find("READY ") { temporary = Some(PathBuf::from(&line[at + 6..])); break; }
    }
    let temporary = temporary.expect("the child writer never reached its rename");
    child.kill().unwrap();
    child.wait().unwrap();
    let lock = PathBuf::from(format!("{}.lock", temporary.display()));
    assert!(temporary.join("key.json").exists() && lock.exists(), "the killed writer left no temporary directory");
    let cache_root = base.join("cache");
    assert!(entries(&cache_root).is_empty(), "the killed writer placed an entry");
    let gain = plan(GAIN);
    let cache = Cache::open(&cache_root, identity()).unwrap();
    let outcome = cache.build(&internal(&gain, Backend::Llvm), &base.join("out")).unwrap();
    assert_eq!(outcome.status, Status::Miss("no entry".into()), "{}", outcome.summary());
    assert!(outcome.stored.starts_with("stored "), "{}", outcome.summary());
    assert!(!temporary.exists() && !lock.exists(), "the killed writer's temporary directory was not cleaned");
    assert!(temporaries(&cache_root).is_empty(), "{:?}", temporaries(&cache_root));
    let live = cache_root.join(".tmp-live");
    let live_lock = cache_root.join(".tmp-live.lock");
    fs::create_dir(&live).unwrap();
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(windows)]
    { use std::os::windows::fs::OpenOptionsExt; options.share_mode(0); }
    let held = options.open(&live_lock).unwrap();
    assert!(cache.clean_abandoned().is_empty() && live.exists() && live_lock.exists(), "a live writer's temporary directory was removed");
    assert_eq!(cache.build(&internal(&gain, Backend::Llvm), &base.join("out")).unwrap().status, Status::Hit);
    assert!(live.exists(), "a live writer's temporary directory was removed by a build");
    drop(held);
    let cleaned: Vec<String> = cache.clean_abandoned().iter().map(|path| path.file_name().unwrap().to_string_lossy().to_string()).collect();
    assert_eq!(cleaned, [".tmp-live"]);
    assert!(!live.exists() && !live_lock.exists());
}

#[test]
fn a_writer_that_loses_the_rename_keeps_the_other_entry() {
    let base = fresh("race");
    let cache_root = base.join("cache");
    let gain = Arc::new(plan(GAIN));
    let other = Arc::new(Cache::open(&cache_root, identity()).unwrap());
    let inner: Arc<Mutex<Option<cache::Outcome>>> = Arc::new(Mutex::new(None));
    let hook = {
        let (gain, other, inner, out) = (Arc::clone(&gain), Arc::clone(&other), Arc::clone(&inner), base.join("second"));
        Arc::new(move |_: &Path| { *inner.lock().unwrap() = Some(other.build(&internal(&gain, Backend::Llvm), &out).unwrap()); })
    };
    let first = Cache::with_hooks(&cache_root, identity(), Hooks { before_rename: Some(hook) }).unwrap();
    let outcome = first.build(&internal(&gain, Backend::Llvm), &base.join("first")).unwrap();
    let second = inner.lock().unwrap().clone().expect("the hook did not run");
    assert_eq!(second.status, Status::Miss("no entry".into()), "{}", second.summary());
    assert!(second.stored.starts_with("stored "), "{}", second.summary());
    assert_eq!(outcome.status, Status::Miss("no entry".into()));
    assert_eq!(outcome.stored, "another writer's entry kept", "{}", outcome.summary());
    assert_eq!(entries(&cache_root).len(), 1);
    assert!(temporaries(&cache_root).is_empty(), "{:?}", temporaries(&cache_root));
    for name in ["llvm.dll", "llvm.obj", "llvm.ll", "llvm.plan", "llvm.descriptor.bin", "llvm.metadata.json"] {
        assert!(fs::read(base.join("first").join(name)).unwrap() == fs::read(base.join("second").join(name)).unwrap(), "{name}");
    }
    let third = Cache::open(&cache_root, identity()).unwrap().build(&internal(&gain, Backend::Llvm), &base.join("third")).unwrap();
    assert_eq!(third.status, Status::Hit, "{}", third.summary());
}

fn audioc(args: &[&str], env: &[(&str, &Path)]) -> (bool, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_audioc"));
    command.args(args);
    for (name, value) in env { command.env(name, value); }
    let output = command.output().unwrap();
    (output.status.success(), format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
}

fn last_line(text: &str) -> String { text.lines().last().unwrap_or("").to_string() }

#[test]
fn c364_cli_builds_guarded_avx2_lanes_with_sse2_fallback_and_cache_identity() {
    let base = fresh("c364-guarded-lanes");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lanes/poly.aud");
    let cache = base.join("cache");
    let build = |label: &str, opt: &str, extra: &[&str]| {
        let out = base.join(label);
        let mut args = vec!["build", source.to_str().unwrap(), "--backend", "llvm-lanes",
                            "--llvm-opt", opt, "--out", out.to_str().unwrap()];
        args.extend_from_slice(extra);
        let (pass, log) = audioc(&args, &[]);
        fs::write(base.join(format!("{label}.log")), &log).unwrap();
        (out, pass, log)
    };
    for opt in ["0", "3"] {
        let (baseline, ok, log) = build(&format!("baseline-{opt}"), opt, &[]);
        assert!(ok, "{log}");
        let (guarded, ok, log) = build(&format!("guarded-{opt}"), opt, &["--llvm-lanes-avx2", "on"]);
        assert!(ok, "{log}");
        for file in ["llvm-lanes.descriptor.bin", "llvm-lanes.plan"] {
            assert_eq!(fs::read(baseline.join(file)).unwrap(), fs::read(guarded.join(file)).unwrap());
        }
        let ir = fs::read_to_string(guarded.join("llvm-lanes.ll")).unwrap();
        assert!(ir.contains("musttail call void @mq_lanes_sse2") && ir.contains("musttail call void @mq_lanes_avx2"));
        let listing = fs::read_to_string(guarded.join("llvm-lanes.disassembly.txt")).unwrap();
        assert!(listing.contains("xgetbv") && listing.contains("ymm"), "expected real wide code at O{opt}");
        let meta = fs::read_to_string(guarded.join("llvm-lanes.metadata.json")).unwrap();
        assert!(meta.contains("SSE2; guarded AVX2 block"));
    }
    let (off, ok, log) = build("explicit-off", "3", &["--llvm-lanes-avx2", "off"]);
    assert!(ok, "{log}");
    for file in ["llvm-lanes.ll", "llvm-lanes.obj", "llvm-lanes.dll"] {
        assert_eq!(fs::read(off.join(file)).unwrap(), fs::read(base.join("baseline-3").join(file)).unwrap());
    }
    let cache_flags = ["--cache", cache.to_str().unwrap()];
    let (out, ok, log) = build("cache-baseline", "3", &cache_flags);
    assert!(ok && out.is_dir() && last_line(&log).starts_with("cache: miss (no entry);"), "{log}");
    for (label, status) in [("cold", "cache: miss (no entry);"), ("warm", "cache: hit;")] {
        let extra = [cache_flags.as_slice(), &["--llvm-lanes-avx2", "on"][..]].concat();
        let (out, ok, log) = build(label, "3", &extra);
        assert!(ok && last_line(&log).starts_with(status), "{log}");
        for file in ["llvm-lanes.ll", "llvm-lanes.obj", "llvm-lanes.dll"] {
            assert_eq!(fs::read(out.join(file)).unwrap(), fs::read(base.join("guarded-3").join(file)).unwrap());
        }
    }
    let keys = entries(&cache);
    assert_eq!(keys.len(), 2);
    for key in keys {
        let record = fs::read_to_string(cache.join(key).join("key.json")).unwrap();
        assert!(!record.contains("sse2,avx2"), "guarded builds need only SSE2 for admission");
    }
    let (out, ok, log) = build("public-refused", "3",
        &["--abi", "public", "--public-storage", "ssa", "--llvm-lanes-avx2", "on"]);
    assert!(!ok && !out.exists() && log.contains("requires an internal llvm-lanes build or render"), "{log}");
}


#[test]
fn c371_guarded_cache_binds_the_linked_image_to_its_object() {
    let out = root().join("c371-guarded-linked-image");
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    fs::create_dir(&out).unwrap();
    let stereo = include_str!("../docs/development/C368/stereo_02.aud");
    for (label, source, expected) in [
        ("mono", POLY, [
            "b7ce4cea977c7318aea7fd3e6f7512a302a3a3b588800c781b2c49b3fdfb06b7",
            "38e7f0fdc2e49a9488ac3accb75eca47a45a37c1b49134c16d783f6a984c2305",
        ]),
        ("stereo", stereo, [
            "e4843a04bf713ca253375ae346def3abe0c80e3d22cada6402ec2a65c2430c98",
            "f3b2af6422ad239ede4b378e3dffc73289aedf849b46e57f963b03a90449340c",
        ]),
    ] {
        let plan = plan(source);
        for (opt, expected) in [0, 3].into_iter().zip(expected) {
            let directory = out.join(format!("{label}-{opt}"));
            let baseline = musicalqcompiler::artifact::build(&plan, LANES, &directory.join("baseline"), opt).unwrap();
            let cached = directory.join("guarded");
            let cache = Cache::open(&directory.join("cache"), identity()).unwrap();
            let backend = Backend::LlvmLanes(lanes::Options::GUARDED_WIDE);
            let request = Request::Internal {
                plan: &plan, delays: DelayPolicy::Ring, backend, opt, options: llvm::Options::default(),
                divisions: IntervalDivisions::Legacy, factory: Factory::for_plan(&plan, backend),
            };
            let first = cache.build(&request, &cached).unwrap();
            let guarded = fs::read(&first.dll).unwrap();
            assert_eq!(sha256(&guarded), expected);
            assert_eq!(cache.build(&request, &cached).unwrap().status, Status::Hit);
            assert_eq!(
                fs::read(baseline.dll.with_extension("descriptor.bin")).unwrap(),
                fs::read(first.dll.with_extension("descriptor.bin")).unwrap(),
            );
            let entry = first.entry.unwrap();
            let cached_dll = entry.join("files/llvm-lanes.dll");
            let companion = fs::read(baseline.dll).unwrap();
            assert_ne!(companion, guarded);
            fs::write(&cached_dll, &companion).unwrap();
            redigest(&entry);
            let rebuilt = cache.build(&request, &cached).unwrap();
            assert!(matches!(&rebuilt.status, Status::Miss(reason) if reason.contains("guarded lanes linked image rejected")),
                    "{label} O{opt}: {:?}", rebuilt.status);
            let quarantine = rebuilt.quarantined.unwrap();
            assert_eq!(fs::read(quarantine.join("files/llvm-lanes.dll")).unwrap(), companion);
            assert_eq!(fs::read(&rebuilt.dll).unwrap(), guarded);
            assert_eq!(cache.build(&request, &cached).unwrap().status, Status::Hit);
            fs::write(directory.join("linked-refusal.txt"), format!("{:?}\n", rebuilt.status)).unwrap();
        }
    }
}

#[test]
fn c360_stateful_native_cli_publication_reproduces_admitted_images() {
    let base = fresh("c360-nested-delay");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = root.join("docs/development/C123/fixtures/public_child_delay_01.aud");
    let cache = base.join("cache");
    let modes = [
        ("ordinary", "off", "artifacts/C123-native-construction-01/payload"),
        ("events", "on", "artifacts/development-C312/review-01/build-01-out/native"),
    ];
    for (mode, events, predecessor) in modes {
        let reference = root.join(predecessor);
        for route in ["direct", "cold", "warm"] {
            let label = format!("{mode}-{route}");
            let output = base.join(&label);
            let mut args = vec![
                "build", source.to_str().unwrap(), "--processor", "Parent",
                "--abi", "public", "--backend", "native", "--llvm-opt", "3",
                "--public-events", events, "--out", output.to_str().unwrap(),
            ];
            if route != "direct" {
                args.extend(["--cache", cache.to_str().unwrap()]);
            }
            let (success, text) = audioc(&args, &[]);
            fs::write(base.join(format!("{label}.txt")), &text).unwrap();
            assert!(success, "{label}: {text}");
            if route != "direct" {
                let status = if route == "cold" { "cache: miss (no entry);" } else { "cache: hit;" };
                assert!(last_line(&text).starts_with(status), "{label}: {text}");
            }
            for extension in ["dll", "obj", "bin", "s", "plan", "descriptor.bin"] {
                let name = format!("public-native.{extension}");
                assert_eq!(fs::read(output.join(&name)).unwrap(), fs::read(reference.join(&name)).unwrap(),
                           "{label}: {name}");
            }
        }
    }
    assert_eq!(entries(&cache).len(), 2);
}

#[test]
fn two_processes_building_one_key_leave_one_valid_entry() {
    let base = fresh("processes");
    let source = base.join("poly.aud");
    fs::write(&source, POLY).unwrap();
    let cache_root = base.join("cache");
    let spawn = |out: &str| Command::new(env!("CARGO_BIN_EXE_audioc")).args(["build", source.to_str().unwrap(), "--backend", "llvm-lanes",
        "--out", base.join(out).to_str().unwrap(), "--cache", cache_root.to_str().unwrap()]).output().unwrap();
    let (a, b) = std::thread::scope(|scope| { let a = scope.spawn(|| spawn("a")); let b = scope.spawn(|| spawn("b")); (a.join().unwrap(), b.join().unwrap()) });
    let text = |output: &std::process::Output| format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert!(a.status.success() && b.status.success(), "{}\n{}", text(&a), text(&b));
    println!("process a: {}\nprocess b: {}", last_line(&text(&a)), last_line(&text(&b)));
    assert_eq!(entries(&cache_root).len(), 1, "{:?}", entries(&cache_root));
    assert!(temporaries(&cache_root).is_empty() && !cache_root.join(".quarantine").exists());
    let (ok, third) = audioc(&["build", source.to_str().unwrap(), "--backend", "llvm-lanes", "--out", base.join("c").to_str().unwrap(), "--cache", cache_root.to_str().unwrap()], &[]);
    assert!(ok && last_line(&third).starts_with("cache: hit;"), "{third}");
    for name in ["llvm-lanes.dll", "llvm-lanes.obj", "llvm-lanes.ll", "llvm-lanes.metadata.json", "llvm-lanes.lanes.txt"] {
        let want = fs::read(base.join("a").join(name)).unwrap();
        assert!(fs::read(base.join("b").join(name)).unwrap() == want && fs::read(base.join("c").join(name)).unwrap() == want, "{name}");
    }
}

#[test]
fn the_command_line_serves_hits_that_equal_builds_without_the_cache() {
    let base = fresh("cli");
    let source = base.join("gain.aud");
    fs::write(&source, GAIN).unwrap();
    let source = source.to_str().unwrap().to_string();
    let cache_root = base.join("cache");
    let cache = cache_root.to_str().unwrap().to_string();
    let folder = |name: &str| base.join(name).to_str().unwrap().to_string();
    let (ok, text) = audioc(&["check", &source, "--cache", &cache], &[]);
    assert!(!ok && text.contains("--cache requires build or render"), "{text}");
    let (ok, text) = audioc(&["build", &source, "--cache", &cache, "--cache", &cache], &[]);
    assert!(!ok && text.contains("--cache may be specified only once"), "{text}");
    for (route, extra) in [("internal", vec![]), ("public", vec!["--abi", "public", "--public-storage", "ssa"])] {
        let stem = if route == "internal" { "llvm" } else { "public-llvm" };
        let out = folder(&format!("{route}-same"));
        let build = |cached: bool| {
            let mut args = vec!["build", source.as_str(), "--out", out.as_str()];
            args.extend(extra.iter().copied());
            if cached { args.extend(["--cache", cache.as_str()]); }
            let (ok, text) = audioc(&args, &[]);
            assert!(ok, "{route}: {text}");
            (text, outputs(Path::new(&out), stem))
        };
        let (plain_text, plain) = build(false);
        assert!(!plain_text.contains("cache:"), "{plain_text}");
        let (miss_text, miss) = build(true);
        assert!(last_line(&miss_text).starts_with("cache: miss (no entry); stored "), "{miss_text}");
        let (hit_text, hit) = build(true);
        assert!(last_line(&hit_text).starts_with("cache: hit; served from the entry"), "{hit_text}");
        same_outputs(&format!("{route} miss"), &plain, &miss);
        same_outputs(&format!("{route} hit"), &plain, &hit);
        assert_eq!(plain_text.lines().next(), hit_text.lines().next(), "{route}: the build line");
    }
    let render = |out: &str| {
        let (ok, text) = audioc(&["render", &source, "--out", &folder(out), "--seconds", "0.25", "--cache", &cache], &[]);
        assert!(ok, "{text}");
        (text, fs::read(base.join(out).join("llvm.wav")).unwrap())
    };
    let (_, first) = render("render-a");
    let (hit_text, second) = render("render-b");
    assert!(hit_text.contains("cache: hit;"), "{hit_text}");
    let (ok, text) = audioc(&["render", &source, "--out", &folder("render-plain"), "--seconds", "0.25"], &[]);
    assert!(ok, "{text}");
    assert!(first == second && second == fs::read(base.join("render-plain").join("llvm.wav")).unwrap(), "the rendered WAVs differ");
}

#[test]
fn every_command_line_option_set_has_its_own_entry() {
    let base = fresh("cli-options");
    let source = base.join("gain.aud");
    fs::write(&source, GAIN).unwrap();
    let source = source.to_str().unwrap().to_string();
    let cache = base.join("cache").to_str().unwrap().to_string();
    let sets: Vec<Vec<&str>> = vec![
        vec![], vec!["--llvm-opt", "0"], vec!["--llvm-literals", "interned"], vec!["--llvm-tick-noimplicitfloat", "on"],
        vec!["--llvm-interval-divisions", "first-frame"], vec!["--delays", "fixed"], vec!["--backend", "native"], vec!["--backend", "native-allocated"],
        vec!["--backend", "llvm-lanes"], vec!["--abi", "public"], vec!["--abi", "public", "--public-events", "on"],
        vec!["--abi", "public", "--public-storage", "ssa"], vec!["--abi", "public", "--public-storage", "compact", "--backend", "native"],
        vec!["--abi", "public", "--public-storage", "ssa", "--llvm-literals", "interned"],
        vec!["--abi", "public", "--public-storage", "ssa", "--public-llvm-recompute-pointers", "on"],
        vec!["--abi", "public", "--public-storage", "ssa", "--backend", "llvm-lanes"],
    ];
    let mut seen: Vec<String> = Vec::new();
    for (index, set) in sets.iter().enumerate() {
        let out = base.join(format!("out-{index}")).to_str().unwrap().to_string();
        let mut args = vec!["build", source.as_str(), "--out", out.as_str(), "--cache", cache.as_str()];
        args.extend(set.iter().copied());
        let (ok, text) = audioc(&args, &[]);
        assert!(ok, "{set:?}: {text}");
        assert!(last_line(&text).starts_with("cache: miss (no entry); stored "), "{set:?}: {text}");
        let now = entries(&base.join("cache"));
        let added: Vec<String> = now.iter().filter(|name| !seen.contains(name)).cloned().collect();
        assert_eq!(added.len(), 1, "{set:?} did not add one entry of its own");
        seen = now;
    }
}

#[test]
fn a_copied_tool_with_one_changed_byte_changes_only_its_own_fields() {
    let base = fresh("tools");
    let tools = base.join("tools");
    fs::create_dir_all(&tools).unwrap();
    let real = PathBuf::from(std::env::var_os("MUSICALQ_LLVM_BIN").unwrap_or_else(|| "C:/Program Files/LLVM/bin".into()));
    for name in cache::TOOLS { fs::copy(real.join(format!("{name}.exe")), tools.join(format!("{name}.exe"))).unwrap(); }
    let source = base.join("gain.aud");
    fs::write(&source, GAIN).unwrap();
    let cache_root = base.join("cache");
    let build = |out: &str, extra: &[(&str, &Path)]| {
        let mut env: Vec<(&str, &Path)> = vec![("MUSICALQ_LLVM_BIN", tools.as_path())];
        env.extend_from_slice(extra);
        let (ok, text) = audioc(&["build", source.to_str().unwrap(), "--out", base.join(out).to_str().unwrap(), "--cache", cache_root.to_str().unwrap()], &env);
        assert!(ok, "{text}");
        last_line(&text)
    };
    let key_of = |entry: &str| cache::parse_fields(&fs::read_to_string(cache_root.join(entry).join("key.json")).unwrap()).unwrap();
    let changed = |before: &[String]| {
        let now = entries(&cache_root);
        let added: Vec<String> = now.iter().filter(|name| !before.contains(name)).cloned().collect();
        assert_eq!(added.len(), 1, "{now:?}");
        (now, added[0].clone())
    };
    assert!(build("first", &[]).starts_with("cache: miss (no entry); stored "));
    assert!(build("second", &[]).starts_with("cache: hit;"));
    let (seen, original) = changed(&[]);
    let clang = tools.join("clang.exe");
    let mut bytes = fs::read(&clang).unwrap();
    let at = bytes.windows(19).position(|window| window == b"This program cannot").expect("clang.exe has no DOS stub text");
    bytes[at] = b't';
    fs::write(&clang, &bytes).unwrap();
    assert!(build("third", &[]).starts_with("cache: miss (no entry); stored "));
    let (seen, perturbed) = changed(&seen);
    let differs = |a: &str, b: &str| key_of(a).into_iter().zip(key_of(b)).filter(|(x, y)| x != y).map(|(x, _)| x.0).collect::<Vec<_>>();
    assert_eq!(differs(&original, &perturbed), ["clang.sha256"]);
    let included = base.join("included options.cfg");
    fs::write(&included, b"-mllvm -align-all-functions=6").unwrap();
    fs::write(tools.join("clang.cfg"), format!("@\"{}\"\n", included.to_str().unwrap().replace('\\', "/"))).unwrap();
    let bypassed = "cache: bypassed (a clang configuration file is in a tool folder, and what it includes cannot be keyed)";
    assert!(build("fourth", &[]).starts_with(bypassed));
    let six = fs::read(base.join("fourth").join("llvm.obj")).unwrap();
    fs::write(&included, b"-mllvm -align-all-functions=9").unwrap();
    assert!(build("fourth-again", &[]).starts_with(bypassed));
    assert_ne!(fs::read(base.join("fourth-again").join("llvm.obj")).unwrap(), six);
    assert_eq!(entries(&cache_root), seen);
    let (ok, text) = {
        let mut command = Command::new(env!("CARGO_BIN_EXE_audioc"));
        command.args(["build", source.to_str().unwrap(), "--out", base.join("no-default").to_str().unwrap(), "--cache", cache_root.to_str().unwrap()])
            .env("MUSICALQ_LLVM_BIN", &tools).env("CLANG_NO_DEFAULT_CONFIG", "1");
        let output = command.output().unwrap();
        (output.status.success(), format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
    };
    assert!(ok && last_line(&text).starts_with(bypassed), "{text}");
    assert_eq!(entries(&cache_root), seen);
    fs::remove_file(tools.join("clang.cfg")).unwrap();
    let (ok, text) = {
        let mut command = Command::new(env!("CARGO_BIN_EXE_audioc"));
        command.args(["build", source.to_str().unwrap(), "--out", base.join("fifth").to_str().unwrap(), "--cache", cache_root.to_str().unwrap()])
            .env("MUSICALQ_LLVM_BIN", &tools).env("LINK", "/nologo");
        let output = command.output().unwrap();
        (output.status.success(), format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
    };
    assert!(ok && last_line(&text).starts_with("cache: miss (no entry); stored "), "{text}");
    let (_, linked) = changed(&seen);
    assert_eq!(differs(&perturbed, &linked), ["environment"]);
    let _ = fs::remove_dir_all(&tools);
}

fn separate(args: &[&str], env: &[(&str, &str)]) -> (String, String) {
    let mut command = Command::new(env!("CARGO_BIN_EXE_audioc"));
    command.args(args);
    for (name, value) in env { command.env(name, value); }
    let output = command.output().unwrap();
    let (stdout, stderr) = (String::from_utf8_lossy(&output.stdout).into_owned(), String::from_utf8_lossy(&output.stderr).into_owned());
    assert!(output.status.success(), "{stdout}{stderr}");
    (stdout, stderr)
}

#[test]
fn the_tool_memo_follows_windows_file_changes_and_can_be_turned_off() {
    let base = fresh("memo");
    let tools = base.join("tools");
    fs::create_dir_all(&tools).unwrap();
    let real = PathBuf::from(std::env::var_os("MUSICALQ_LLVM_BIN").unwrap_or_else(|| "C:/Program Files/LLVM/bin".into()));
    for name in cache::TOOLS { fs::copy(real.join(format!("{name}.exe")), tools.join(format!("{name}.exe"))).unwrap(); }
    let source = base.join("gain.aud");
    fs::write(&source, GAIN).unwrap();
    let cache_root = base.join("cache");
    let tools_text = tools.to_str().unwrap().to_string();
    let run = |out: &str, extra: &[(&str, &str)]| {
        let mut env = vec![("MUSICALQ_LLVM_BIN", tools_text.as_str())];
        env.extend_from_slice(extra);
        let (stdout, _) = separate(&["build", source.to_str().unwrap(), "--out", base.join(out).to_str().unwrap(), "--cache", cache_root.to_str().unwrap()], &env);
        last_line(&stdout)
    };
    let first = run("a", &[]);
    assert!(first.starts_with("cache: miss (no entry); stored ") && first.ends_with("; tool identities: 0 of 4 from the memo (absent)"), "{first}");
    assert!(cache_root.join(cache::MEMO).is_file());
    let original = entries(&cache_root);
    let second = run("b", &[]);
    assert!(second.starts_with("cache: hit;") && second.ends_with("; tool identities: 4 of 4 from the memo (read)"), "{second}");
    let readobj = tools.join("llvm-readobj.exe");
    let mut bytes = fs::read(&readobj).unwrap();
    let at = bytes.windows(19).position(|window| window == b"This program cannot").expect("llvm-readobj.exe has no DOS stub text");
    bytes[at] = b't';
    fs::write(&readobj, &bytes).unwrap();
    let third = run("c", &[]);
    assert!(third.starts_with("cache: miss (no entry); stored ") && third.ends_with("; tool identities: 3 of 4 from the memo (read)"), "{third}");
    let after: Vec<String> = entries(&cache_root).into_iter().filter(|name| !original.contains(name)).collect();
    assert_eq!(after.len(), 1);
    let key_of = |entry: &str| cache::parse_fields(&fs::read_to_string(cache_root.join(entry).join("key.json")).unwrap()).unwrap();
    let differs: Vec<String> = key_of(&original[0]).into_iter().zip(key_of(&after[0])).filter(|(x, y)| x != y).map(|(x, _)| x.0).collect();
    assert_eq!(differs, ["llvm_readobj.sha256"]);
    let meta = fs::metadata(&readobj).unwrap();
    let (written, created) = (meta.modified().unwrap(), meta.created().unwrap());
    let before_stamp = cache::tool_stamp(&readobj).unwrap();
    bytes[at + 1] ^= 0x20;
    fs::write(&readobj, &bytes).unwrap();
    {
        use std::os::windows::fs::FileTimesExt;
        let file = fs::OpenOptions::new().write(true).open(&readobj).unwrap();
        file.set_times(fs::FileTimes::new().set_modified(written).set_created(created)).unwrap();
    }
    let restored = fs::metadata(&readobj).unwrap();
    assert_eq!((restored.len(), restored.modified().unwrap(), restored.created().unwrap()), (meta.len(), written, created));
    assert_ne!(cache::tool_stamp(&readobj).unwrap(), before_stamp);
    let rewritten = run("d", &[]);
    assert!(rewritten.starts_with("cache: miss (no entry); stored ")
        && rewritten.ends_with("; tool identities: 3 of 4 from the memo (read)"), "{rewritten}");
    let hashed = run("e", &[(cache::MEMO_SWITCH, "off")]);
    assert!(hashed.starts_with("cache: hit;") && hashed.ends_with("; tool identities hashed"), "{hashed}");
    let memo = cache_root.join(cache::MEMO);
    let text = fs::read_to_string(&memo).unwrap();
    let records = cache::parse_memo(&text).expect("the memo reads back");
    let folder = tools_text.replace('/', "\\").to_lowercase();
    assert!(records.len() == 6 && records.iter().all(|record| record[1].to_lowercase().contains(&folder)), "{records:?}");
    let forged_digest = records[0][3].chars().rev().collect::<String>();
    fs::write(&memo, text.replacen(&records[0][3], &forged_digest, 1)).unwrap();
    let corrupt = run("f", &[]);
    assert!(corrupt.starts_with("cache: hit;") && corrupt.ends_with("; tool identities: 0 of 4 from the memo (corrupt, rebuilt)"), "{corrupt}");
    let healed = run("g", &[]);
    assert!(healed.starts_with("cache: hit;") && healed.ends_with("; tool identities: 4 of 4 from the memo (read)"), "{healed}");
    let current = fs::read_to_string(&memo).unwrap();
    let (body, _) = current.trim_end_matches('\n').rsplit_once('\n').unwrap();
    let legacy = format!("{}\n", body.replacen("musicalq-cache-tool-memo 2", "musicalq-cache-tool-memo 1", 1));
    fs::write(&memo, format!("{legacy}sha256 {}\n", sha256(legacy.as_bytes()))).unwrap();
    let migrated = run("h", &[]);
    assert!(migrated.starts_with("cache: hit;") && migrated.ends_with("; tool identities: 0 of 4 from the memo (legacy, rebuilt)"), "{migrated}");
    assert!(fs::read_to_string(&memo).unwrap().starts_with("musicalq-cache-tool-memo 2\n"));
    let warm = run("i", &[]);
    assert!(warm.starts_with("cache: hit;") && warm.ends_with("; tool identities: 4 of 4 from the memo (read)"), "{warm}");
    for folder in ["a", "b", "c", "e", "f", "g", "h", "i"] {
        for product in ["llvm.dll", "llvm.obj", "llvm.plan", "llvm.descriptor.bin"] {
            assert_eq!(fs::read(base.join(folder).join(product)).unwrap(), fs::read(base.join("d").join(product)).unwrap());
        }
    }
}

#[test]
fn phase_times_go_to_standard_error_and_change_no_file() {
    let base = fresh("phases");
    let source = base.join("gain.aud");
    fs::write(&source, GAIN).unwrap();
    let cache_root = base.join("cache");
    let out = base.join("out");
    let args = ["build", source.to_str().unwrap(), "--out", out.to_str().unwrap(), "--cache", cache_root.to_str().unwrap()];
    let (stdout, stderr) = separate(&args, &[]);
    assert!(last_line(&stdout).starts_with("cache: miss (no entry); stored ") && !stderr.contains("cache phase"), "{stdout}{stderr}");
    let (plain_stdout, plain_stderr) = separate(&args, &[]);
    let plain = outputs(&out, "llvm");
    assert!(last_line(&plain_stdout).starts_with("cache: hit;") && plain_stderr.is_empty(), "{plain_stdout}{plain_stderr}");
    let (timed_stdout, timed_stderr) = separate(&args, &[(cache::PHASES_SWITCH, "1")]);
    assert_eq!(plain_stdout, timed_stdout);
    same_outputs("phases", &plain, &outputs(&out, "llvm"));
    for phase in ["compiler hash", "tool memo read", "key", "lookup", "digests", "bindings", "objdump re-check", "readobj re-check", "serve", "output write"] {
        assert!(timed_stderr.lines().any(|line| line.starts_with("cache phase ") && line.ends_with(&format!(" ms {phase}"))), "{phase}: {timed_stderr}");
    }
    assert!(timed_stderr.lines().all(|line| line.starts_with("cache phase ")), "{timed_stderr}");
}

#[test]
fn an_output_folder_the_rewrite_cannot_cover_bypasses_the_cache() {
    let base = fresh("bypass");
    let gain = plan(GAIN);
    let cache = Cache::open(&base.join("cache"), identity()).unwrap();
    let outcome = cache.build(&internal(&gain, Backend::Llvm), &base.join("caf\u{e9}")).unwrap();
    assert_eq!(outcome.status, Status::Bypassed("the output folder has a character the report rewrite does not cover".into()), "{}", outcome.summary());
    assert!(outcome.dll.exists() && entries(cache.root()).is_empty());
}
