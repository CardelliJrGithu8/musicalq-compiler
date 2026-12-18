//! CL16 (Claude, 2026-11-12): tables on the internal LLVM route. A Program with table declarations builds through
//! `artifact::build_llvm_tables` (the command line uses it for `--backend llvm`), with each table a read-only
//! constant of the module and all four table operations: the clamped `table_read` and the language's three
//! periodic ones, `table_read_wrap`, `table_lerp_wrap` and `table_cycle`. The entry points that existed before
//! keep refusing a table-bearing Plan.
//!
//! Expectations are the LANGUAGE's own definitions, `musicalqlang::table_resource::{read, read_wrap, lerp_wrap,
//! cycle}`, called on the Program's own table words for every index, fraction and phase the kernel is given.
use musicalqcompiler::{artifact::{self, Backend}, compile, host::{ExecutionMode, Instance}, lanes, llvm::{self, IntervalDivisions, Options},
    module, plan::Plan, public};
use musicalqlang::table_resource;
use std::{fs, path::{Path, PathBuf}, process::Command};

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-CL16"))
        .join("tables").join(name)
}

fn bits(values: &[f32]) -> Vec<u32> { values.iter().map(|value| value.to_bits()).collect() }

/// A table declaration of `length` words: multiples of 1/8 between -6.25 and 6.25 in a scrambled order, with a
/// negative zero, two equal neighbours, a large value beside a small one, and two neighbouring negative zeros
/// among them. A one-word table is a negative zero: its only word is its own neighbour.
fn table(name: &str, length: usize) -> String {
    let mut words: Vec<String> = (0..length).map(|k| format!("{:.3}", ((k * 37 + 11) % 101) as f32 * 0.125 - 6.25)).collect();
    for (at, text) in [(1usize, "-0.0"), (3, "3.5"), (4, "3.5"), (5, "16777216.0"), (6, "0.000001"), (9, "-0.0"), (10, "-0.0")] { if at < length { words[at] = text.into(); } }
    if length == 1 { words[0] = "-0.0".into(); }
    format!("table {name}: f32[{length}] = [{}];\n", words.join(", "))
}

/// Builds `source` through the table factory at `opt` and returns the Plan, the language's Program and an instance.
fn built(name: &str, source: &str, opt: u8) -> (Plan, musicalqlang::ir::Program, Instance) { built_with(name, source, opt, None) }

/// `built`, with table 0 of both the Plan and the Program replaced by `words` first when given: a source cannot
/// hold a table of the largest admitted length, because the language bounds a source at 50,000 tokens.
fn built_with(name: &str, source: &str, opt: u8, words: Option<&[u32]>) -> (Plan, musicalqlang::ir::Program, Instance) {
    let mut program = musicalqlang::compile(source, None).unwrap();
    let mut plan = compile(source, None).unwrap_or_else(|error| panic!("{name}: {error}"));
    if let Some(words) = words {
        plan.tables[0] = words.to_vec();
        program.tables[0].elements = words.to_vec();
    }
    let artifact = artifact::build_llvm_tables(&plan, &directory(&format!("{name}-O{opt}")), opt, Options::default(), IntervalDivisions::Legacy)
        .unwrap_or_else(|error| panic!("{name} O{opt}: {error}"));
    let instance = unsafe { Instance::load(&artifact.dll, &plan, 48000.0).unwrap() };
    (plan, program, instance)
}

/// Runs `input` through the kernel in blocks of 4096, in block mode or tick mode. A program without an input is
/// given none.
fn run(instance: &mut Instance, mode: ExecutionMode, input: &[f32], has_input: bool) -> Vec<f32> {
    instance.reset();
    instance.set_execution_mode(mode);
    let mut output = vec![f32::NAN; input.len()];
    for (x, y) in input.chunks(4096).zip(output.chunks_mut(4096)) { instance.process(if has_input { x } else { &[] }, y).unwrap(); }
    output
}

/// Phases and fractions worth trying: every class of f32 the language's rules name, the neighbourhoods of 0, 1 and
/// the 2^23 bound, exact cell boundaries for the given length, and a spread of ordinary values.
fn floats(length: usize) -> Vec<f32> {
    let mut words: Vec<u32> = vec![0, 0x8000_0000, 1, 0x007f_ffff, 0x0080_0000, 0x0080_0001, 0x8080_0000, 0x7f80_0000, 0xff80_0000, 0x7fc0_0000, 0xffc0_0001, 0x7f7f_ffff, 0xff7f_ffff,
        0x3f7f_ffff, 0x3f80_0000, 0x3f80_0001, 0xbf80_0000, 0x3f00_0000, 0xbf00_0000, 0x4aff_ffff, 0x4b00_0000, 0x4b00_0001, 0xcaff_ffff, 0xcb00_0000, 0x4a80_0000, 0x4a7f_ffff, 0x3300_0000, 0xb300_0000];
    for cell in 0..length.min(40) {
        let edge = cell as f32 / length as f32;
        for word in [edge.to_bits().wrapping_sub(1), edge.to_bits(), edge.to_bits() + 1] { words.push(word); words.push(word ^ 0x8000_0000); }
    }
    let mut state = 0x2545_f491u32;
    for _ in 0..6000 {
        state ^= state << 13; state ^= state >> 17; state ^= state << 5;
        // Raw words of every class, and values spread over a few cycles on both sides of zero.
        words.push(state);
        words.push(((state >> 8) as f32 / 16_777_216.0 * 7.0 - 3.5).to_bits());
        words.push(((state >> 8) as f32 / 16_777_216.0).to_bits());
    }
    words.into_iter().map(f32::from_bits).collect()
}

const MODES: [ExecutionMode; 2] = [ExecutionMode::Block, ExecutionMode::Tick];
const LENGTHS: [usize; 7] = [1, 2, 3, 7, 8, 1024, 16384];

/// 65,536 words, the largest table the language admits: every value a multiple of 1/1000, none subnormal.
fn largest() -> Vec<u32> { (0..65536usize).map(|k| ((((k * 7919) % 65521) as f32 - 32760.0) * 0.001).to_bits()).collect() }

#[test]
fn a_table_cycle_follows_the_languages_definition_for_every_class_of_phase() {
    for length in LENGTHS {
        let source = format!("{}processor Cycle {{\n    input x: sample;\n    output y: sample;\n    process {{\n        y = table_cycle(shape, x);\n    }}\n}}\n", table("shape", length));
        let phases = floats(length);
        for opt in [0u8, 3] {
            let (plan, program, mut instance) = built(&format!("cycle-{length}"), &source, opt);
            assert_eq!(module::identity_version(&plan), 8);
            let want: Vec<u32> = phases.iter().map(|phase| table_resource::cycle(&program.tables[0].elements, *phase)).collect();
            for mode in MODES { assert_eq!(bits(&run(&mut instance, mode, &phases, true)), want, "length {length} O{opt} {mode:?}"); }
        }
    }
    // The largest table: the 8-word program's Plan with 65,536 words in its place.
    let source = format!("{}processor Cycle {{\n    input x: sample;\n    output y: sample;\n    process {{\n        y = table_cycle(shape, x);\n    }}\n}}\n", table("shape", 8));
    let (words, phases) = (largest(), floats(65536));
    for opt in [0u8, 3] {
        let (plan, program, mut instance) = built_with("cycle-65536", &source, opt, Some(&words));
        assert_eq!((plan.tables[0].len(), program.tables[0].elements.len()), (65536, 65536));
        let want: Vec<u32> = phases.iter().map(|phase| table_resource::cycle(&words, *phase)).collect();
        for mode in MODES { assert_eq!(bits(&run(&mut instance, mode, &phases, true)), want, "length 65536 O{opt} {mode:?}"); }
    }
}

#[test]
fn periodic_reads_and_interpolation_follow_the_languages_definition_over_the_whole_index_range() {
    // The index walks the whole i32 range by a large odd step, wrapping; the input carries the fraction.
    let step = 1_013_904_223i32;
    for length in LENGTHS {
        let fractions = floats(length);
        let indexes: Vec<i32> = (0..fractions.len() as i32).map(|tick| tick.wrapping_mul(step)).collect();
        for (name, read, expected) in [
            ("clamp", "table_read(shape, n)", (|words: &[u32], index: i32, _: f32| table_resource::read(words, index)) as fn(&[u32], i32, f32) -> u32),
            ("wrap", "table_read_wrap(shape, n)", |words, index, _| table_resource::read_wrap(words, index)),
            ("lerp", "table_lerp_wrap(shape, n, x)", |words, index, fraction| table_resource::lerp_wrap(words, index, fraction)),
        ] {
            let source = format!("{}processor Read {{\n    input x: sample;\n    state n: i32 = 0;\n    output y: sample;\n    process {{\n        y = {read};\n        n <- n + {step};\n    }}\n}}\n", table("shape", length));
            // Only the interpolation reads the input.
            let source = if name == "lerp" { source } else { source.replace("    input x: sample;\n", "") };
            // The longest table from source, and then the largest admitted one in the same Plan.
            let big = largest();
            for (opt, replaced) in [(0u8, false), (3, false), (3, true)] {
                if replaced && length != 16384 { continue; }
                let label = format!("{name}-{}", if replaced { 65536 } else { length });
                let (plan, program, mut instance) = built_with(&label, &source, opt, replaced.then_some(&big[..]));
                assert_eq!(module::identity_version(&plan), if name == "clamp" { 4 } else { 8 }, "{name}");
                let words = &program.tables[0].elements;
                let want: Vec<u32> = indexes.iter().zip(&fractions).map(|(index, fraction)| expected(words, *index, *fraction)).collect();
                assert_eq!(plan.has_input, name == "lerp");
                for mode in MODES { assert_eq!(bits(&run(&mut instance, mode, &fractions, plan.has_input)), want, "{name} length {length} O{opt} {mode:?}"); }
            }
        }
    }
}

/// Two wavetable voices from two tables into two channels, each with its own phase, and a table no code reads.
const WAVES: &str = "table sine: f32[8] = [0.0, 0.707, 1.0, 0.707, 0.0, -0.707, -1.0, -0.707];\ntable saw: f32[4] = [-1.0, -0.5, 0.0, 0.5];\ntable spare: f32[3] = [9.0, 8.0, 7.0];\nprocessor Waves {\n    param pitch: f32 = 220.0;\n    state a: f32 = 0.0;\n    state b: f32 = 0.25;\n    output left: sample;\n    output right: sample;\n    process {\n        left = table_cycle(sine, a) * 0.5;\n        right = table_cycle(saw, b) + table_cycle(sine, b * 2.0);\n        let na = a + pitch / sample_rate;\n        a <- select(na >= 1.0, na - 1.0, na);\n        let nb = b + pitch * 1.5 / sample_rate;\n        b <- select(nb >= 1.0, nb - 1.0, nb);\n    }\n}\n";

#[test]
fn a_two_channel_wavetable_program_plays_what_the_languages_definitions_give() {
    let program = musicalqlang::compile(WAVES, None).unwrap();
    let plan = compile(WAVES, None).unwrap();
    assert_eq!((plan.tables.len(), plan.channels.as_ref().map(|channels| channels.outputs.len()), module::identity_version(&plan)), (3, Some(2), 8));
    let (sine, saw) = (&program.tables[0].elements, &program.tables[1].elements);
    let cycle = |words: &[u32], phase: f32| f32::from_bits(table_resource::cycle(words, phase));
    let frames = 20_000;
    let (mut a, mut b) = (0.0f32, 0.25f32);
    let (mut want_left, mut want_right) = (Vec::new(), Vec::new());
    for _ in 0..frames {
        want_left.push(cycle(sine, a) * 0.5);
        want_right.push(cycle(saw, b) + cycle(sine, b * 2.0));
        let na = a + 220.0f32 / 48000.0;
        a = if na >= 1.0 { na - 1.0 } else { na };
        let nb = b + 220.0f32 * 1.5 / 48000.0;
        b = if nb >= 1.0 { nb - 1.0 } else { nb };
    }
    for opt in [0u8, 3] {
        let root = directory(&format!("waves-O{opt}"));
        let artifact = artifact::build_llvm_tables(&plan, &root, opt, Options::default(), IntervalDivisions::Legacy).unwrap();
        let mut instance = unsafe { Instance::load(&artifact.dll, &plan, 48000.0).unwrap() };
        let (mut left, mut right) = (vec![f32::NAN; frames], vec![f32::NAN; frames]);
        for (l, r) in left.chunks_mut(777).zip(right.chunks_mut(777)) { instance.process_channels(&[], &mut [l, r]).unwrap(); }
        assert_eq!((bits(&left), bits(&right)), (bits(&want_left), bits(&want_right)), "O{opt}");
        // What the build recorded: three tables, the unread one included, each found in the object's read-only data.
        let metadata = fs::read_to_string(root.join("llvm.metadata.json")).unwrap();
        assert!(metadata.contains("\"tables\": 3") && metadata.contains("\"table_bytes\": 60") && metadata.contains("{\"id\": 2, \"section\": \".rdata$MQ0002\", \"offset\": 0, \"words\": 3}"), "{metadata}");
        let ir = fs::read_to_string(root.join("llvm.ll")).unwrap();
        assert!(ir.contains("@aud_table_2 = internal constant [3 x i32]") && ir.contains("@llvm.used = appending global [3 x ptr]"), "the unread table is kept");
        // A Plan whose table differs in one word is another module: the host refuses to load this one for it.
        let mut other = plan.clone();
        other.tables[2][1] ^= 1;
        assert!(unsafe { Instance::load(&artifact.dll, &other, 48000.0) }.is_err(), "O{opt}: the module's identity covers every table word");
    }
}

#[test]
fn the_entry_points_that_existed_keep_refusing_tables_and_the_factory_has_its_own_refusals() {
    let source = format!("{}processor Read {{\n    state n: i32 = 0;\n    output y: sample;\n    process {{\n        y = table_read(shape, n) + table_cycle(shape, 0.3);\n        n <- n + 1;\n    }}\n}}\n", table("shape", 8));
    let program = musicalqlang::compile(&source, None).unwrap();
    let plan = compile(&source, None).unwrap();
    let c028 = "table-bearing machine emission is unsupported in C028";
    let out = |name: &str| directory(&format!("refused-{name}"));
    // The LLVM emitters and builders that existed, the lanes backend, and both public routes.
    assert!(llvm::emit(&plan).unwrap_err().contains(c028));
    assert!(llvm::emit_with_interval_divisions(&plan, Options::default(), IntervalDivisions::Legacy).unwrap_err().contains(c028));
    for backend in [Backend::Llvm, Backend::LlvmLanes(lanes::Options::ALL), Backend::Native, Backend::NativeAllocated] {
        assert!(artifact::build(&plan, backend, &out("build"), 3).err().unwrap().contains(c028), "{}", backend.name());
    }
    assert!(public::build(&program, Backend::Llvm, &out("public"), 3).err().unwrap().contains(c028));
    assert!(public::build_with_options(&program, Backend::Llvm, &out("public-ssa"), 3, false, public::Storage::Ssa).err().unwrap().contains(c028));
    assert!(!out("build").exists() && !out("public").exists() && !out("public-ssa").exists(), "a refusal writes nothing");
    // The table emitter itself.
    let text = llvm::emit_tables(&plan, Options::default(), IntervalDivisions::Legacy).unwrap().into_parts().0;
    assert!(text.contains("@aud_table_0 = internal constant [8 x i32] [") && text.contains("section \".rdata$MQ0000\", align 4") && text.contains("define float @mq_tick_v1(") && text.contains("define void @mq_process_v1("));
    // A Plan without tables gets the very text of the ordinary entry point.
    let plain = compile("processor Plain {\n    input x: sample;\n    output y: sample;\n    process {\n        y = x * 0.5;\n    }\n}\n", None).unwrap();
    assert_eq!(llvm::emit_tables(&plain, Options::default(), IntervalDivisions::Legacy).unwrap().into_parts().0, llvm::emit(&plain).unwrap());
    // Division reuse is not qualified for tables, and the factory says so.
    let reuse = artifact::build_llvm_tables(&plan, &out("first-frame"), 3, Options::default(), IntervalDivisions::FirstFrame);
    assert!(reuse.err().unwrap().contains("first-frame interval divisions are not qualified for a Plan with tables"));
    // The explicit Native table route can encode both operations in this Plan.
    assert!(musicalqcompiler::native::encode_table_tick(&plan).is_ok());
    assert!(musicalqcompiler::native::encode_table_block(&plan).is_ok());
}

fn audioc(arguments: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_audioc")).args(arguments).output().unwrap();
    (output.status.success(), String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr))
}

#[test]
fn the_command_line_renders_and_builds_a_wavetable_program() {
    let root = directory("cli");
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("waves.aud"), WAVES).unwrap();
    let source = root.join("waves.aud");
    let source = source.to_str().unwrap();
    let out = |name: &str| root.join(name).to_str().unwrap().to_owned();
    let mut wavs = Vec::new();
    for opt in ["3", "0"] {
        let directory = out(&format!("render-O{opt}"));
        let (ok, text) = audioc(&["render", source, "--llvm-opt", opt, "--out", &directory, "--seconds", "0.25"]);
        assert!(ok && text.contains("via llvm (no fallback)") && text.contains("12000 frames x 2 channels"), "O{opt}: {text}");
        wavs.push(fs::read(Path::new(&directory).join("llvm.wav")).unwrap());
        assert!(fs::read_to_string(Path::new(&directory).join("llvm.metadata.json")).unwrap().contains("\"tables\": 3"));
    }
    assert_eq!(wavs[0], wavs[1], "the two optimization levels render the same file");
    let (ok, text) = audioc(&["build", source, "--out", &out("build")]);
    assert!(ok && text.contains("via llvm (no fallback)"), "{text}");
    // Still refused for a program with tables, by name. CL19: the public ABI with SSA storage and the lanes backend
    // build tables now (tests/cl19_tables_lanes_public.rs); the public ABI with its default storage names the route.
    for (arguments, message) in [
        (vec!["build", source, "--abi", "public", "--out"], "a public module with tables is built by --backend llvm or llvm-lanes with --public-storage ssa"),
        (vec!["render", source, "--backend", "native", "--out"], "table-bearing machine emission is unsupported in C028"),
        (vec!["render", source, "--llvm-interval-divisions", "first-frame", "--out"], "first-frame interval divisions"),
    ] {
        let refused = out("refused");
        let mut arguments = arguments.clone();
        arguments.push(&refused);
        let (ok, text) = audioc(&arguments);
        assert!(!ok && text.contains(message), "{arguments:?}: {text}");
    }
    let (ok, text) = audioc(&["--help"]);
    assert!(ok && text.contains("Tables (CL16)"), "{text}");
}
