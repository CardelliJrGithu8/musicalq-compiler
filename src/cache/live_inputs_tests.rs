use super::*;

const CHILD: &str = "MUSICALQ_TEST_LIVE_CACHE_CASE";
const TEST: &str = "cache::live_inputs_tests::current_cache_refuses_stale_lookup_and_publication";
const GAIN: &str = include_str!("../../examples/gain.aud");
const CONFIG: &[u8] = b"-mllvm -align-all-functions=9\n";

#[test]
fn current_cache_refuses_stale_lookup_and_publication() {
    if let Some(directory) = std::env::var_os(CHILD) {
        run_case(Path::new(&directory));
        return;
    }
    let root = std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/cache-live-inputs"));
    fs::create_dir_all(&root).unwrap();
    let base = root.join(unique());
    fs::create_dir(&base).unwrap();
    let base = fs::canonicalize(base).unwrap();
    let tools = base.join("tools");
    fs::create_dir(&tools).unwrap();
    for name in TOOLS {
        fs::copy(artifact::tool(name), tools.join(format!("{name}.exe"))).unwrap();
    }
    let result = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", TEST, "--nocapture", "--test-threads=1"])
        .env(CHILD, &base).env("MUSICALQ_LLVM_BIN", &tools).output().unwrap();
    fs::write(base.join("child.stdout"), &result.stdout).unwrap();
    fs::write(base.join("child.stderr"), &result.stderr).unwrap();
    assert!(result.status.success(), "{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
}

fn run_case(base: &Path) {
    let tools = base.join("tools");
    assert_eq!(artifact::tool("clang"), tools.join("clang.exe"));
    let compiled = crate::compile(GAIN, None).unwrap();
    let request = Request::Internal { plan: &compiled, backend: Backend::Llvm, opt: 3,
        options: llvm::Options::default(), divisions: llvm::IntervalDivisions::Legacy,
        delays: DelayPolicy::Fixed, factory: Factory::Plain };
    let root = base.join("cache");
    let mut cache = Cache::current(&root).unwrap();
    let key = cache.key(&request).unwrap();
    let entry = cache.entry(&key);
    assert!(!entry.exists());
    let initial = cache.build(&request, &base.join("initial")).unwrap();
    assert!(matches!(initial.status, Status::Miss(_)));
    assert_eq!(initial.entry.as_ref(), Some(&entry));
    let saved_key = fs::read(entry.join("key.json")).unwrap();
    let saved_digests = fs::read(entry.join("digests.txt")).unwrap();
    let warm = cache.build(&request, &base.join("warm")).unwrap();
    assert_eq!(warm.status, Status::Hit);
    let object = fs::read(initial.object).unwrap();
    assert_eq!(fs::read(warm.object).unwrap(), object);

    let config = tools.join("clang.cfg");
    let fixed = Cache::open(&root, cache.identity().clone()).unwrap();
    fs::write(&config, CONFIG).unwrap();
    assert!(cache.key(&request).unwrap_err().contains(TOOL_INPUTS_CHANGED));
    assert_eq!(fixed.key(&request).unwrap(), key);
    let drift = cache.build(&request, &base.join("drift")).unwrap();
    assert_eq!(drift.status, Status::Bypassed(TOOL_INPUTS_CHANGED.into()));
    assert!(drift.entry.is_none() && drift.quarantined.is_none());
    let changed = fs::read(drift.object).unwrap();
    assert_ne!(changed, object);
    let fresh = Cache::current(&root).unwrap().build(&request, &base.join("fresh")).unwrap();
    assert!(matches!(fresh.status, Status::Bypassed(ref reason) if reason.contains("configuration file")));
    assert_eq!(fs::read(fresh.object).unwrap(), changed);
    fs::remove_file(&config).unwrap();
    assert_eq!(cache.build(&request, &base.join("recovered")).unwrap().status, Status::Hit);

    let replacement = crate::compile(&GAIN.replace("0.5", "0.75"), None).unwrap();
    let different = Request::Internal { plan: &replacement, backend: Backend::Llvm, opt: 3,
        options: llvm::Options::default(), divisions: llvm::IntervalDivisions::Legacy,
        delays: DelayPolicy::Fixed, factory: Factory::Plain };
    let pending = cache.entry(&cache.key(&different).unwrap());
    cache.hooks.before_rename = Some(Arc::new(move |_| fs::write(&config, CONFIG).unwrap()));
    let during_store = cache.build(&different, &base.join("drift-before-publish")).unwrap();
    assert!(matches!(during_store.status, Status::Miss(_)));
    assert_eq!(during_store.stored, format!("not stored: {TOOL_INPUTS_CHANGED}"));
    assert!(during_store.dll.is_file() && !pending.exists());
    assert_eq!(fs::read(entry.join("key.json")).unwrap(), saved_key);
    assert_eq!(fs::read(entry.join("digests.txt")).unwrap(), saved_digests);
    assert!(!root.join(".quarantine").exists());
    println!("warm hit, changed configuration bypass, fresh direct parity and drift-before-publication refusal passed");
}
