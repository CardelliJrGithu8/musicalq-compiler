#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{artifact::Backend, cache::{Factory, Identity, Key, Request}, lanes, llvm_lanes,
    module, plan::{DelayPolicy, Plan}, public::{self, Layout, LlvmOptions, Storage}, reference::Evaluator};
use musicalqlang::{backend::Llvm, host::{Event, Module}, ir::Program,
    table_resource::sha256};
use std::{fs, path::{Path, PathBuf}, process::Command, sync::OnceLock, time::{SystemTime, UNIX_EPOCH}};

const ROOT: &str = "processor Echo { input x: sample; param mix: f32 = 0.5; state held: f32 = 0.25; state ticks: i32 = 0; delay near: sample[3]; delay far: sample[5]; output y: sample; process { let a = tap(near, 1 + 1); let b = tap(far, 4); y = x + mix * a + b * 0.125 + held * 0.0625; held <- x * 0.5; ticks <- ticks + 1; near <- x + a * 0.25; far <- x - b * 0.125; } }";
const CHILD: &str = "processor Cell { input x: sample; state saved: f32 = 0.125; delay memory: sample[4]; output y: sample; process { y = x + tap(memory, 3) + saved * 0.125; saved <- x; memory <- x * 0.5; } } processor Main { input x: sample; param mix: f32 = 0.5; node child: Cell; output y: sample; process { y = child(x) * mix; } }";
const TABLE: &str = "table wave: f32[4] = [0.25, 0.5, -0.25, -0.5]; processor Shape { input x: sample; param mix: f32 = 0.5; state count: i32 = 0; delay memory: sample[3]; output y: sample; process { let value = table_read(wave, count); y = x + mix * tap(memory, 2) + value; count <- select(count >= 3, 0, count + 1); memory <- x + value; } }";
const UNSUPPORTED_LAYOUT: &str = "public delay storage layout is unsupported; use the internal mq ABI";
const LANES: Backend = Backend::LlvmLanes(lanes::Options::ALL);

fn directory(name: &str) -> PathBuf {
    static ROOT_DIR: OnceLock<PathBuf> = OnceLock::new();
    ROOT_DIR.get_or_init(|| {
        let base = std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C150"));
        base.join(format!("ssa-delays-{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()))
    }).join(name)
}

fn program(source: &str) -> Program { musicalqlang::compile(source, if source == CHILD { Some("Main") } else { None }).unwrap() }
fn bits(values: &[f32]) -> Vec<u32> { values.iter().map(|value| value.to_bits()).collect() }

fn request(program: &Program, storage: Storage) -> Request<'_> {
    Request::Public { program, backend: Backend::Llvm, opt: 3, events: true, storage,
        options: LlvmOptions::default(), factory: Factory::for_program(program) }
}

fn build(program: &Program, name: &str, backend: Backend, opt: u8, events: bool) -> public::Artifact {
    let out = directory(name);
    match (program.tables.is_empty(), backend) {
        (true, Backend::LlvmLanes(options)) => llvm_lanes::build_public(program, options, &out, opt, events, LlvmOptions::default()),
        (false, Backend::LlvmLanes(options)) => llvm_lanes::build_public_tables(program, options, &out, opt, events, LlvmOptions::default()),
        (false, _) => public::build_tables(program, backend, &out, opt, events, LlvmOptions::default()),
        (true, _) => public::build_with_options(program, backend, &out, opt, events, Storage::Ssa),
    }.unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn language(program: &Program, name: &str, opt: u8) -> PathBuf {
    let out = directory(name);
    fs::create_dir_all(&out).unwrap();
    let built = Llvm.build_requiring(program, &out, "language", opt, true, true).unwrap();
    assert!(built.event_extension && built.fallback.is_empty());
    built.library.unwrap()
}

fn state(model: &mut Evaluator, plan: &Plan, layout: &Layout, rate: f32, capacity: u32) -> Vec<u32> {
    let mut words = vec![public::MAGIC, capacity, rate.to_bits(), layout.fingerprint, layout.state_bytes];
    words.extend(bits(model.state()));
    words.extend(bits(model.parameters_mut()));
    let rings = model.rings();
    let (mut at, mut heads, mut histories) = (0, Vec::new(), Vec::new());
    for delay in &plan.delays {
        heads.push(rings[at]);
        let end = at + 1 + delay.capacity as usize;
        histories.extend_from_slice(&rings[at + 1..end]);
        at = end;
    }
    assert_eq!(at, rings.len());
    words.extend(heads);
    words.extend(histories);
    words
}

fn compare(program: &Program, image: &public::Artifact, other: &Path, events: bool) {
    let ours = unsafe { Module::load(&image.dll).unwrap() };
    let theirs = unsafe { Module::load(other).unwrap() };
    assert_eq!(ours.event_requirements().is_some(), events);
    let mut a = ours.instance(48000.0, 64).unwrap();
    let mut b = theirs.instance(48000.0, 64).unwrap();
    a.check_identity(program, &image.dll).unwrap();
    b.check_identity(program, other).unwrap();
    let mut model = Evaluator::new(&image.plan);
    assert_eq!(a.state_bits(), b.state_bits());
    assert_eq!(a.state_bits(), state(&mut model, &image.plan, &image.layout, 48000.0, 64));
    let input: Vec<f32> = (0..133).map(|index| ((index * 17 % 73) as f32 - 36.0) * 0.03125).collect();
    let schedule = [(0usize, 0.75), (1, 0.25), (1, 1.0), (63, 0.5), (64, -0.5), (127, 0.125)];
    let mut at = 0;
    let mut signal = Vec::new();
    for count in [0usize, 1, 63, 0, 64, 5] {
        let list: Vec<Event> = if events { schedule.iter().filter(|(frame, _)| *frame >= at && *frame < at + count)
            .map(|(frame, value)| Event { offset: (*frame - at) as u32, index: 0, value: *value }).collect() } else { Vec::new() };
        let (mut x, mut y) = (vec![f32::from_bits(0x7fc01545); count], vec![f32::from_bits(0x7fc01545); count]);
        let provided = &input[at..at + count];
        let (sa, sb) = if events { (a.process_events(Some(provided), &mut x, &list), b.process_events(Some(provided), &mut y, &list)) }
            else { (a.process(Some(provided), &mut x), b.process(Some(provided), &mut y)) };
        assert_eq!((sa, sb), (0, 0));
        let mut want = Vec::new();
        for (offset, sample) in provided.iter().enumerate() {
            for event in list.iter().filter(|event| event.offset as usize == offset) { model.parameters_mut()[event.index as usize] = event.value; }
            want.push(model.tick(&image.plan, *sample, 48000.0).to_bits());
        }
        assert_eq!(bits(&x), want);
        assert_eq!(bits(&x), bits(&y));
        assert_eq!(a.state_bits(), b.state_bits());
        assert_eq!(a.state_bits(), state(&mut model, &image.plan, &image.layout, 48000.0, 64));
        signal.extend(want);
        at += count;
    }
    assert_eq!(at, input.len());
    assert!(signal.iter().any(|word| word & 0x7fff_ffff != 0));
    if events {
        let before = a.state_bits().to_vec();
        let mut x = vec![f32::from_bits(0x7fc01545); 7];
        let mut y = x.clone();
        let list = [Event { offset: 0, index: 0, value: 9.0 }, Event { offset: 6, index: 1, value: 1.0 }];
        assert_eq!((a.process_events(Some(&input[..7]), &mut x, &list), b.process_events(Some(&input[..7]), &mut y, &list)), (4, 4));
        assert_eq!(bits(&x), vec![0x7fc01545; 7]);
        assert_eq!(bits(&x), bits(&y));
        assert_eq!(a.state_bits(), &before[..]);
        assert_eq!(a.state_bits(), b.state_bits());
        let list = [Event { offset: 0, index: 0, value: 9.0 }];
        assert_eq!((a.process_events(Some(&[]), &mut [], &list), b.process_events(Some(&[]), &mut [], &list)), (4, 4));
        assert_eq!(a.state_bits(), &before[..]);
        assert_eq!(a.state_bits(), b.state_bits());
    }
    let gain = model.parameters_mut()[0];
    let untouched = ours.instance(48000.0, 64).unwrap();
    let mut initial = Evaluator::new(&image.plan);
    assert_eq!(untouched.state_bits(), state(&mut initial, &image.plan, &image.layout, 48000.0, 64));
    assert_eq!((a.reset(), b.reset()), (0, 0));
    model = Evaluator::new(&image.plan);
    model.parameters_mut()[0] = gain;
    assert_eq!(a.state_bits(), b.state_bits());
    assert_eq!(a.state_bits(), state(&mut model, &image.plan, &image.layout, 48000.0, 64));
    let (mut x, mut y) = (input[..7].to_vec(), input[..7].to_vec());
    assert_eq!((a.process_in_place(&mut x), b.process_in_place(&mut y)), (0, 0));
    let want: Vec<u32> = input[..7].iter().map(|sample| model.tick(&image.plan, *sample, 48000.0).to_bits()).collect();
    assert_eq!(bits(&x), want);
    assert_eq!(bits(&x), bits(&y));
    assert_eq!(a.state_bits(), b.state_bits());
    assert_eq!(a.state_bits(), state(&mut model, &image.plan, &image.layout, 48000.0, 64));
    assert_eq!((a.prepare(44100.0, 16), b.prepare(44100.0, 16)), (0, 0));
    initial = Evaluator::new(&image.plan);
    assert_eq!(a.state_bits(), b.state_bits());
    assert_eq!(a.state_bits(), state(&mut initial, &image.plan, &image.layout, 44100.0, 16));
}

#[test]
fn explicit_ssa_selects_rings_without_reinterpreting_fixed_plans_or_legacy_layouts() {
    for source in [ROOT, CHILD, TABLE] {
        let program = program(source);
        let fixed = public::lower(&program).unwrap();
        assert!(!public::ring_state(&program));
        assert_eq!(module::descriptor(&fixed).unwrap(), module::descriptor(&Plan::lower(&program).unwrap()).unwrap());
        let legacy = Layout::new(&program, &fixed).unwrap();
        assert_eq!(public::lower_with_storage(&program, Storage::Legacy).unwrap().dump(), fixed.dump());
        assert_eq!(legacy.header_words(), 4);
        assert_eq!(Layout::new_ssa(&program, &fixed).unwrap_err(), UNSUPPORTED_LAYOUT);
        assert_eq!(Layout::new_compact(&program, &fixed).unwrap_err(), UNSUPPORTED_LAYOUT);
        let rings = public::lower_with_storage(&program, Storage::Ssa).unwrap();
        assert_eq!(rings.dump(), Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap().dump());
        assert_eq!(rings.delays.len(), program.delays.len());
        let layout = Layout::new_ssa(&program, &rings).unwrap();
        assert_eq!((layout.header_words(), layout.state_bytes), (5, program.state_bytes() as u32));
        assert_eq!(layout.parameter_offset as usize, (5 + program.states.len()) * 4);
        assert_eq!(layout.fingerprint, musicalqlang::backend::module_identity(&program).unwrap());
        layout.verify_program(&program, &rings).unwrap();
        assert!(Layout::new(&program, &rings).unwrap_err().contains("differ in exact executable meaning/layout"));
        let mut bad = layout.clone();
        bad.parameter_offset += 4;
        assert!(bad.verify_program(&program, &rings).is_err());
    }
    let large = program("processor Large { input x: f32; delay memory: f32[512]; output y: f32; process { y = tap(memory, 1); memory <- x; } }");
    let fixed = public::lower(&large).unwrap();
    assert!(Layout::new(&large, &fixed).unwrap_err().starts_with("public stack frame "));
    let rings = public::lower_with_storage(&large, Storage::Ssa).unwrap();
    let layout = Layout::new_ssa(&large, &rings).unwrap();
    assert_eq!(layout.state_bytes as usize, large.state_bytes());
    layout.verify_program(&large, &rings).unwrap();
    let completion = program("processor Completed { state quiet: bool = false; param on_id: f32 = 1.0; param off_id: f32 = 2.0; delay memory: f32[1]; output y: f32; process { y = tap(memory, 1); quiet <- true; memory <- 0.0; completion quiet,on_id,off_id using on_id,off_id; } }");
    assert!(public::lower_with_storage(&completion, Storage::Ssa).is_err());
}

#[test]
fn short_root_delays_equal_the_language_and_reference_on_llvm_and_lanes() {
    let program = program(ROOT);
    for opt in [0u8, 3] {
        let other = language(&program, &format!("root-language-O{opt}"), opt);
        for backend in [Backend::Llvm, LANES] { for events in [false, true] {
            let name = format!("root-{}-O{opt}-events-{events}", backend.name());
            let image = build(&program, &name, backend, opt, events);
            compare(&program, &image, &other, events);
        }}
    }
}

#[test]
fn child_and_table_delay_compositions_equal_the_language_and_reference_with_events() {
    for (name, source) in [("child", CHILD), ("table", TABLE)] {
        let program = program(source);
        let other = language(&program, &format!("{name}-language"), 3);
        for backend in [Backend::Llvm, LANES] {
            let image = build(&program, &format!("{name}-{}", backend.name()), backend, 3, true);
            compare(&program, &image, &other, true);
        }
    }
}

#[test]
fn the_cli_cache_keys_builds_and_rechecks_the_storage_selected_plan() {
    let identity = Identity::current().unwrap();
    for source in [ROOT, TABLE] {
        let program = program(source);
        let fixed = public::lower(&program).unwrap();
        let rings = public::lower_with_storage(&program, Storage::Ssa).unwrap();
        let legacy = Key::new(&request(&program, Storage::Legacy), &identity).unwrap();
        let ssa = Key::new(&request(&program, Storage::Ssa), &identity).unwrap();
        assert_eq!(legacy.plan, sha256(fixed.dump().as_bytes()));
        assert_eq!(ssa.plan, sha256(rings.dump().as_bytes()));
        assert_ne!(legacy.hash(), ssa.hash());
        assert_ne!(legacy.descriptor, ssa.descriptor);
        assert_ne!(legacy.layout, ssa.layout);
    }
    let root = directory("cli");
    fs::create_dir_all(&root).unwrap();
    let source = root.join("shape.aud");
    fs::write(&source, TABLE).unwrap();
    let cache = root.join("cache");
    let run = |out: &str, cached: bool| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_audioc"));
        command.arg("build").arg(&source).args(["--abi", "public", "--backend", "llvm", "--public-storage", "ssa", "--public-events", "on"])
            .arg("--out").arg(root.join(out));
        if cached { command.arg("--cache").arg(&cache); }
        let result = command.output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
        assert!(result.status.success(), "{out}: {text}");
        text
    };
    assert!(run("first", true).contains("cache: miss (no entry)"));
    assert!(run("hit", true).contains("cache: hit"));
    run("fresh", false);
    for suffix in ["dll", "obj", "ll", "plan", "descriptor.bin", "metadata.json", "lib"] {
        let name = format!("public-llvm.{suffix}");
        let fresh = fs::read(root.join("fresh").join(&name)).unwrap();
        assert_eq!(fs::read(root.join("first").join(&name)).unwrap(), fresh, "{name}: first");
        assert_eq!(fs::read(root.join("hit").join(&name)).unwrap(), fresh, "{name}: hit");
    }
    let program = program(TABLE);
    let plan = public::lower_with_storage(&program, Storage::Ssa).unwrap();
    let layout = Layout::new_ssa(&program, &plan).unwrap();
    assert_eq!(fs::read_to_string(root.join("hit/public-llvm.plan")).unwrap(), plan.dump());
    let dll = root.join("hit/public-llvm.dll");
    let module = unsafe { Module::load(&dll).unwrap() };
    let mut instance = module.instance(48000.0, 64).unwrap();
    instance.check_identity(&program, &dll).unwrap();
    let input = [1.0f32, 0.5, -0.25, 0.0, 0.125, -0.5, 0.75, 1.0];
    let mut output = [0.0f32; 8];
    let mut model = Evaluator::new(&plan);
    let want: Vec<u32> = input.iter().map(|sample| model.tick(&plan, *sample, 48000.0).to_bits()).collect();
    assert_eq!(instance.process(Some(&input), &mut output), 0);
    assert_eq!(bits(&output), want);
    assert_eq!(instance.state_bits(), state(&mut model, &plan, &layout, 48000.0, 64));
    let source = root.join("echo.aud");
    fs::write(&source, ROOT).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_audioc")).arg("build").arg(&source)
        .args(["--abi", "public", "--backend", "llvm"]).arg("--out").arg(root.join("legacy")).output().unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    assert_eq!(fs::read_to_string(root.join("legacy/public-llvm.plan")).unwrap(), public::lower(&musicalqlang::compile(ROOT, None).unwrap()).unwrap().dump());
}
