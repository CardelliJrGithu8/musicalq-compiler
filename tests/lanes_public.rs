// CL06 acceptance: llvm-lanes as the body of Codex's public SSA modules (`aud` v1), driven through the language's
// pinned public host exactly as a plug-in host would. Every output word, every state word and every parameter word
// after every call is compared with the reference evaluator, over sample rates, caller MXCSR modes, block partitions
// (zero-length calls included), parameter events through the eight-export pair, the host's splitter and in place,
// then reset and re-prepare.
use musicalqcompiler::{artifact::Backend, lanes::Options, llvm_lanes, plan::{Plan, ScalarType}, public::{self, LlvmOptions, Storage},
    reference::Evaluator};
use musicalqlang::host::{Event, Instance, Module};
use std::path::{Path, PathBuf};

const MODES: [u32; 4] = [0x1f80, 0x9fc0, 0x3f80, 0x9fe5];
const FRAMES: usize = 600;

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL06"))
        .join("public").join(name)
}

fn mxcsr() -> u32 { let mut value = 0; unsafe { std::arch::asm!("stmxcsr [{p}]", p=in(reg) &mut value, options(nostack, preserves_flags)); } value }
unsafe fn set_mxcsr(value: u32) { std::arch::asm!("ldmxcsr [{p}]", p=in(reg) &value, options(nostack)); }
fn nan(word: u32) -> bool { word & 0x7fffffff > 0x7f800000 }
/// Exact words, except that F32 NaNs compare by class (the compiler contract for arithmetic NaNs).
fn same(actual: u32, expected: u32, float: bool) -> bool { actual == expected || (float && nan(actual) && nan(expected)) }

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 16) as u32 }
    fn below(&mut self, n: usize) -> usize { self.next() as usize % n }
    fn unit(&mut self) -> f32 { (self.next() >> 8) as f32 / 16_777_216.0 }
}

fn fixture(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lanes").join(format!("{name}.aud"))).unwrap()
}
fn voices(source: &str, from: usize, to: usize) -> String {
    let (old, new) = (format!("voices v: Voice[{from}];"), format!("voices v: Voice[{to}];"));
    assert!(source.contains(&old));
    source.replace(&old, &new)
}

/// A random stream of parameter events over the whole run, at absolute frames, in order.
fn events(plan: &Plan, rng: &mut Rng) -> Vec<(usize, u32, u32)> {
    let parameters = plan.parameter_initial.len();
    if parameters == 0 { return Vec::new(); }
    let mut list: Vec<(usize, u32, u32)> = (0..rng.below(16)).map(|_| {
        let value = match rng.below(10) {
            0 => [0x7fc0_0000, 0xff80_0000, 0x0000_0001, 0x8000_0000, 0x7f7f_ffff][rng.below(5)],
            1 => 0f32.to_bits(), 2 => 1f32.to_bits(), 3 | 4 => (rng.unit() * 2000.0).to_bits(),
            _ => (rng.unit() * 2.0 - 0.5).to_bits() };
        (rng.below(FRAMES), rng.below(parameters) as u32, value)
    }).collect();
    list.sort_by_key(|e| e.0);
    list
}

/// Call boundaries: one whole call, single frames and a zero-length call, and random sizes.
fn partition(rng: &mut Rng, kind: usize) -> Vec<usize> {
    match kind {
        0 => vec![FRAMES],
        1 => { let mut p = vec![1, 1, 7, 0, 64, 256]; p.push(FRAMES - p.iter().sum::<usize>()); p }
        _ => { let mut p = Vec::new(); let mut left = FRAMES; while left > 0 { let n = (1 + rng.below(160)).min(left); p.push(n); left -= n; } p }
    }
}

fn input(plan: &Plan) -> Option<Vec<f32>> {
    plan.has_input.then(|| (0..FRAMES).map(|i| ((i * 7919) % 2003) as f32 / 1001.0 - 1.0).collect())
}

/// The reference: output words per frame, and the state and parameter words after every frame.
fn reference(plan: &Plan, rate: f32, events: &[(usize, u32, u32)], input: &Option<Vec<f32>>) -> (Vec<u32>, Vec<Vec<u32>>, Vec<Vec<u32>>) {
    let mut evaluator = Evaluator::new(plan);
    let (mut output, mut states, mut params) = (Vec::new(), Vec::new(), Vec::new());
    for frame in 0..FRAMES {
        for (at, index, word) in events { if *at == frame { evaluator.parameters_mut()[*index as usize] = f32::from_bits(*word); } }
        output.push(evaluator.tick(plan, input.as_ref().map_or(0.0, |x| x[frame]), rate).to_bits());
        states.push(evaluator.state().iter().map(|v| v.to_bits()).collect());
        params.push(evaluator.parameters_mut().iter().map(|v| v.to_bits()).collect());
    }
    (output, states, params)
}

#[derive(Clone, Copy, Debug)]
enum Route { Events, InPlace, Split }

/// One run of the module against the reference, call by call.
fn run<'m>(plan: &Plan, module: &'m Module, label: &str, rate: f32, mode: u32, route: Route, events: &[(usize, u32, u32)], calls: &[usize],
    expected: &(Vec<u32>, Vec<Vec<u32>>, Vec<Vec<u32>>), input: &Option<Vec<f32>>) -> Instance<'m> {
    let floats = plan.persistent_types().unwrap();
    let (states, parameters) = (plan.state_initial.len(), plan.parameter_initial.len());
    let mut instance = module.instance(rate, FRAMES as u32).unwrap();
    let mut output = vec![f32::from_bits(0x7fc0_1545); FRAMES];
    let mut start = 0;
    for frames in calls {
        let end = start + frames;
        let local: Vec<Event> = events.iter().filter(|(at, ..)| *at >= start && *at < end)
            .map(|(at, index, word)| Event { offset: (*at - start) as u32, index: *index, value: f32::from_bits(*word) }).collect();
        let before = instance.state_bits().to_vec();
        let old = mxcsr();
        unsafe { set_mxcsr(mode); }
        let status = match route {
            Route::Events => instance.process_events(input.as_ref().map(|x| &x[start..end]), &mut output[start..end], &local),
            Route::InPlace => { output[start..end].copy_from_slice(&input.as_ref().unwrap()[start..end]); instance.process_events_in_place(&mut output[start..end], &local) }
            Route::Split => instance.process_events_by_splitting(input.as_ref().map(|x| &x[start..end]), &mut output[start..end], &local),
        };
        let after = mxcsr();
        unsafe { set_mxcsr(old); }
        let context = format!("{label} rate {rate} mode {mode:04x} {route:?} call ending {end}");
        assert_eq!((status, after), (0, mode), "{context}: status and the caller's MXCSR");
        if *frames == 0 { assert_eq!(instance.state_bits(), before, "{context}: a zero-length call changes nothing"); start = end; continue; }
        for frame in start..end {
            assert!(same(output[frame].to_bits(), expected.0[frame], true), "{context}: output frame {frame}: {:08x} != {:08x}", output[frame].to_bits(), expected.0[frame]);
        }
        let words = &instance.state_bits()[4..4 + states + parameters];
        for slot in 0..states {
            assert!(same(words[slot], expected.1[end - 1][slot], floats[slot] == ScalarType::F32), "{context}: state {slot}: {:08x} != {:08x}", words[slot], expected.1[end - 1][slot]);
        }
        assert_eq!(&words[states..], &expected.2[end - 1][..], "{context}: parameters");
        start = end;
    }
    instance
}

/// Build `source` as public llvm-lanes, ordinary and with the event pair, and check both against the evaluator.
/// `notes`: (stride, voices) for a synth played by notes (on, off, pitch[, velocity] per voice): every voice gets a note
/// at frame 0, so the run is not silent; the random events may then change any parameter.
fn check(name: &str, source: &str, seed: u64, scenarios: usize, notes: Option<(u32, u32)>) -> (Plan, Vec<public::Artifact>) {
    let program = musicalqlang::compile(source, None).unwrap_or_else(|e| panic!("{name}: {e}"));
    let plan = Plan::lower(&program).unwrap();
    let mut built = Vec::new();
    for events in [false, true] {
        let dir = directory(&format!("{name}-{}", if events { "events" } else { "ordinary" }));
        let artifact = llvm_lanes::build_public(&program, Options::ALL, &dir, 3, events, LlvmOptions::default())
            .unwrap_or_else(|e| panic!("{name} events={events}: {e}"));
        let report = std::fs::read_to_string(artifact.dll.with_extension("lanes.txt")).unwrap();
        assert!(!report.contains(llvm_lanes::GUARDS_FAILED), "{name}: {report}");
        let metadata = std::fs::read_to_string(artifact.dll.with_extension("metadata.json")).unwrap();
        let first = report.lines().next().unwrap();
        let used = first.rsplit("built with ").next().unwrap();
        assert!(first.contains("built with ") && metadata.contains(&format!("\"llvm_lanes_options\":\"{used}\"")), "{name}: {first} / {metadata}");
        assert_eq!(metadata.contains("\"fallback\":true"), first.starts_with("fallback:"), "{name}: {metadata}");
        // The body is the lanes kernel: packed arithmetic wherever the plan has vectors and the ladder kept lanes.
        if !used.contains("lanes=false") && musicalqcompiler::lanes::plan(&plan, Options::ALL).unwrap().vectors > 0 {
            let listing = std::fs::read_to_string(artifact.dll.with_extension("disassembly.txt")).unwrap();
            assert!(listing.contains("mulps") || listing.contains("addps"), "{name} events={events}: no packed arithmetic in the public module");
        }
        built.push(artifact);
    }
    let mut rng = Rng(seed | 1);
    let signal = input(&plan);
    for s in 0..scenarios {
        let rate = [8000.0, 44100.0, 48000.0, 96000.0, 192000.0][s % 5];
        let mode = MODES[s % MODES.len()];
        let mut stream = events(&plan, &mut rng);
        if let Some((stride, count)) = notes {
            let mut on: Vec<(usize, u32, u32)> = (0..count).flat_map(|k| {
                let mut list = vec![(0, stride * k, 1f32.to_bits())];
                if stride >= 3 { list.push((0, stride * k + 2, (110.0 * (1.0 + k as f32 * 0.37)).to_bits())); }
                if stride == 4 { list.push((0, stride * k + 3, 0.5f32.to_bits())); }
                list
            }).collect();
            on.extend(stream);
            stream = on;
        }
        let calls = partition(&mut rng, s % 3);
        let expected = reference(&plan, rate, &stream, &signal);
        assert!(expected.0.iter().any(|w| w & 0x7fff_ffff != 0), "{name} scenario {s}: a silent run checks little");
        for (artifact, events) in built.iter().zip([false, true]) {
            let module = unsafe { Module::load(&artifact.dll).unwrap() };
            assert_eq!(module.event_requirements().is_some(), events);
            let mut routes = vec![Route::Split];
            if events { routes.push(Route::Events); if plan.has_input { routes.push(Route::InPlace); } }
            for route in routes {
                let mut instance = run(&plan, &module, name, rate, mode, route, &stream, &calls, &expected, &signal);
                instance.check_identity(&program, &artifact.dll).unwrap();
                // Reset restores the state and keeps the parameters; re-prepare restores both.
                let parameters = instance.state_bits()[4 + plan.state_initial.len()..].to_vec();
                assert_eq!(instance.reset(), 0);
                assert_eq!(&instance.state_bits()[4..4 + plan.state_initial.len()], &plan.state_initial[..], "{name}: reset state");
                assert_eq!(&instance.state_bits()[4 + plan.state_initial.len()..], &parameters[..], "{name}: reset keeps parameters");
                assert_eq!(instance.prepare(48000.0, 64), 0);
                assert_eq!(&instance.state_bits()[4..], &[plan.state_initial.clone(), plan.parameter_initial.clone()].concat()[..], "{name}: prepare");
            }
        }
    }
    (plan, built)
}

fn stack(artifact: &public::Artifact) -> usize {
    let metadata = std::fs::read_to_string(artifact.dll.with_extension("metadata.json")).unwrap();
    let field = metadata.split("\"actual_maximum_stack_bytes\":").nth(1).unwrap();
    field[..field.find(|c: char| !c.is_ascii_digit()).unwrap()].parse().unwrap()
}

#[test]
fn public_lanes_modules_match_the_evaluator_through_the_public_host() {
    // A note-driven synth, the language's two self-playing synths, and an effect with an input (in place too).
    for (k, (name, source, notes)) in [("poly8", fixture("poly"), Some((4, 8))), ("synth", fixture("synth"), None), ("sweep3", fixture("sweep"), None), ("wah", fixture("wah"), None)].iter().enumerate() {
        let (plan, built) = check(name, source, 900 + k as u64, 5, *notes);
        let lane = musicalqcompiler::lanes::plan(&plan, Options::ALL).unwrap();
        if *name != "wah" { assert!(lane.vectors >= 1, "{name}: {}", lane.dump()); }
        for artifact in &built { assert!(stack(artifact) < public::MAX_STACK_BYTES); }
    }
}

#[test]
fn public_lanes_build_and_match_larger_synths() {
    // Larger synths: below the public stack bound, and exact. (Codex's public SSA llvm refuses them with legacy literals,
    // and builds them with interned literals, C016; CL06 review, M1.)
    for (k, (name, source, notes)) in [("heavy4", voices(&fixture("heavy"), 8, 4), (4, 4)), ("heavy8", fixture("heavy"), (4, 8)), ("pad8", fixture("pad"), (3, 8)), ("poly16", voices(&fixture("poly"), 8, 16), (4, 16))].iter().enumerate() {
        let (_, built) = check(name, source, 950 + k as u64, 3, Some(*notes));
        for artifact in &built { assert!(stack(artifact) < public::MAX_STACK_BYTES, "{name}"); }
    }
}

#[test]
fn public_lanes_fall_back_to_lighter_options_and_refuse_past_them() {
    // 24 resident states of 8 taps per voice: refused with every option and without hoisting, built without residency.
    let source = bank(24, 8, 4);
    let (_, built) = check("bank24x8", &source, 990, 2, Some((2, 4)));
    for artifact in &built {
        let report = std::fs::read_to_string(artifact.dll.with_extension("lanes.txt")).unwrap();
        assert!(report.starts_with("fallback:") && report.contains("(public stack bound)") && report.contains("built with lanes=true resident=false hoist=false"), "{report}");
        let metadata = std::fs::read_to_string(artifact.dll.with_extension("metadata.json")).unwrap();
        assert!(metadata.contains("\"fallback\":true") && metadata.matches("(public stack bound)").count() == 2, "{metadata}");
    }
    // More than a page of state: the wrapper's private copy of it is on the stack, so every option set is refused, the
    // scalar kernel too, with each attempt named. (At 48 states of 6 taps the scalar kernel builds; second follow-up.)
    let program = musicalqlang::compile(&bank(249, 2, 4), None).unwrap();
    let error = llvm_lanes::build_public(&program, Options::ALL, &directory("bank249x2"), 3, false, LlvmOptions::default()).err().unwrap();
    assert!(error.contains("passes the public stack bound under every option set") && error.matches("(public stack bound)").count() == 4
        && error.contains("lanes=false resident=false hoist=false"), "{error}");
    // The bank under a control block (the reviewer's `gbank`): its guarded bodies are refused for their stack in
    // objects Codex's diagnostics cannot read. Those are stack refusals on the guarded rungs too, never "guards
    // failed" (CL06 follow-up review, N3; `check` refuses that line), and the ladder goes on to the rungs without guards.
    let (_, built) = check("gbank25x8", &gbank(25, 8, 4), 991, 2, Some((2, 4)));
    for artifact in &built {
        let report = std::fs::read_to_string(artifact.dll.with_extension("lanes.txt")).unwrap();
        let first = report.lines().next().unwrap();
        // Every guarded rung is refused (the event pair's larger frame also refuses the first rung without guards).
        let guarded = first.split("; ").take(3).all(|attempt| !attempt.contains("blocks=false") && attempt.ends_with("(public stack bound)"));
        assert!(first.starts_with("fallback:") && guarded && first.contains("built with lanes=true") && first.ends_with("blocks=false"), "{first}");
    }
    // Two states more: refused on all six rungs with lanes, and built, exact, as the scalar kernel (CL06 second
    // follow-up review).
    let (_, built) = check("gbank27x8", &gbank(27, 8, 4), 992, 2, Some((2, 4)));
    for artifact in &built {
        let first = std::fs::read_to_string(artifact.dll.with_extension("lanes.txt")).unwrap().lines().next().unwrap().to_owned();
        assert!(first.matches("(public stack bound)").count() == 6 && first.contains("built with lanes=false"), "{first}");
    }
}

/// `bank`, with every state update held in a control block that runs every 8 frames, so the plan has a guard.
fn gbank(states: usize, taps: usize, voices: usize) -> String {
    let mut s = String::from("processor Bank {\n    note on: f32 = 0.0;\n    note k: f32 = 0.5;\n    state clock: i32 = 0;\n");
    for i in 0..states { s.push_str(&format!("    state s{i}: f32 = 0.0;\n")); }
    s.push_str(&format!("    output y: f32;\n    process {{\n        let due = clock == 0;\n        clock <- select(due, 7, clock - 1);\n        y = s{} * 0.25;\n        s0 <- select(due, s0 * k + on, s0);\n", states - 1));
    for i in 1..states {
        let terms: Vec<String> = (0..taps.min(i + 1)).map(|j| format!("s{} * (k * {:.4})", i - j, 0.9 - (i * taps + j) as f64 * 0.0001)).collect();
        s.push_str(&format!("        s{i} <- select(due, {}, s{i});\n", terms.join(" + ")));
    }
    s + &format!("    }}\n}}\n\nprocessor Group {{\n    voices v: Bank[{voices}];\n    output y: f32;\n    process {{\n        y = v();\n    }}\n}}\n")
}

#[test]
fn public_lanes_requests_outside_their_scope_are_refused() {
    let program = musicalqlang::compile(&fixture("poly"), None).unwrap();
    for (storage, expected) in [(Storage::Legacy, "requires --public-storage ssa"), (Storage::Compact, "compact public storage requires native")] {
        let error = public::build_with_options(&program, Backend::LlvmLanes(Options::ALL), &directory("refused"), 3, false, storage).err().unwrap();
        assert!(error.contains(expected), "{error}");
    }
    let error = llvm_lanes::build_public(&program, Options::WIDE, &directory("refused-wide"), 3, false, LlvmOptions::default()).err().unwrap();
    assert!(error.contains("SSE2 only"), "{error}");
    let interned = LlvmOptions { literals: musicalqcompiler::llvm::Literals::Interned, ..LlvmOptions::default() };
    let error = llvm_lanes::build_public(&program, Options::ALL, &directory("refused-interned"), 3, false, interned).err().unwrap();
    assert!(error.contains("interned"), "{error}");
}

/// tests/lanes.rs's `bank`: `voices` voices of a `states`-deep filter chain whose weights are hoisted per-voice vectors.
fn bank(states: usize, taps: usize, voices: usize) -> String {
    let mut s = String::from("processor Bank {\n    note on: f32 = 0.0;\n    note k: f32 = 0.5;\n");
    for i in 0..states { s.push_str(&format!("    state s{i}: f32 = 0.0;\n")); }
    s.push_str(&format!("    output y: f32;\n    process {{\n        y = s{} * 0.25;\n        s0 <- s0 * k + on;\n", states - 1));
    for i in 1..states {
        let terms: Vec<String> = (0..taps.min(i + 1)).map(|j| format!("s{} * (k * {:.4})", i - j, 0.9 - (i * taps + j) as f64 * 0.0001)).collect();
        s.push_str(&format!("        s{i} <- {};\n", terms.join(" + ")));
    }
    s + &format!("    }}\n}}\n\nprocessor Group {{\n    voices v: Bank[{voices}];\n    output y: f32;\n    process {{\n        y = v();\n    }}\n}}\n")
}

#[test]
fn public_lanes_from_the_command_line() {
    let audioc = env!("CARGO_BIN_EXE_audioc");
    let root = directory("cli");
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("poly.aud");
    std::fs::write(&source, fixture("poly")).unwrap();
    let bank_source = root.join("bank.aud");
    std::fs::write(&bank_source, bank(24, 8, 4)).unwrap();
    let run = |file: &Path, out: &str, extra: &[&str]| {
        let output = std::process::Command::new(audioc).arg("build").arg(file).args(["--abi", "public", "--backend", "llvm-lanes", "--out"])
            .arg(root.join(out)).args(extra).output().unwrap();
        (output.status.success(), format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)))
    };
    // "symmetry": the listing's first line holds the object's path, which the VEX gate must not read (follow-up review, N1).
    for (out, extra, events) in [("ssa-symmetry", vec!["--public-storage", "ssa"], false), ("ssa-events", vec!["--public-storage", "ssa", "--public-events", "on"], true)] {
        let (ok, text) = run(&source, out, &extra);
        assert!(ok && text.contains("via llvm-lanes public aud v1"), "{text}");
        let dll = root.join(out).join("public-llvm-lanes.dll");
        let module = unsafe { Module::load(&dll).unwrap() };
        assert_eq!(module.event_requirements().is_some(), events);
    }
    let (ok, text) = run(&bank_source, "bank", &["--public-storage", "ssa"]);
    assert!(ok, "{text}");
    assert!(std::fs::read_to_string(root.join("bank").join("public-llvm-lanes.lanes.txt")).unwrap().starts_with("fallback:"));
    for (out, extra, expected) in [("legacy", vec![], "requires --public-storage ssa"), ("compact", vec!["--public-storage", "compact"], "compact public storage requires native"),
        ("interned", vec!["--public-storage", "ssa", "--llvm-literals", "interned"], "interned")] {
        let (ok, text) = run(&source, out, &extra);
        assert!(!ok && text.contains(expected), "{out}: {text}");
        assert!(!root.join(out).join("public-llvm-lanes.dll").exists(), "{out}: a refused request wrote a module");
    }
}
