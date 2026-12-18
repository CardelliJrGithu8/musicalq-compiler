//! C055: one private ordinary Native completion composition, compile-only.
//!
//! The existing C053 source/backend-input and C054 exact arithmetic oracle remain
//! frozen. These tests never link, load, or execute generated arithmetic. The
//! trusted assembler compares original code bytes; it does not select the
//! compiler backend's instructions. Broader machine/image admission is separate.

use crate::{
    artifact::{self, Backend}, completion_queries, module,
    native, native_public::{self, Function, PublicEncoding},
    plan::Plan, public::{self, Layout},
};
use std::{fmt::Write as _, fs::{self, OpenOptions}, io::Write as _,
          path::{Path, PathBuf}, process::Command};

const SOURCE: &str = include_str!("../../docs/development/C053/fixtures/dyadic.aud");
const ORDINARY_EXPORTS: [&str; 8] = [
    "aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param",
    "aud_process", "aud_completion_info_v1", "aud_completion_read_v1",
];
const BODY_FIXTURES: [(&str, &str); 3] = [
    ("incoming", include_str!("../../docs/development/C035/fixtures/incoming.aud")),
    ("computed", include_str!("../../docs/development/C035/fixtures/computed.aud")),
    ("latched", include_str!("../../docs/development/C035/fixtures/latched.aud")),
];

fn fixture(source: &str) -> (musicalqlang::ir::Program, Plan, Layout) {
    let program = musicalqlang::compile(source, None).expect("frozen source frontend");
    let plan = Plan::lower(&program).expect("source-derived Plan");
    let layout = Layout::new(&program, &plan).expect("certified Legacy layout");
    (program, plan, layout)
}

fn root(name: &str) -> PathBuf {
    let parent = PathBuf::from(std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT")
        .expect("root-owned C055 artifact parent required"));
    assert!(parent.is_dir(), "root must provision the output parent");
    let result = parent.join(name);
    fs::create_dir(&result).expect("fresh C055 test output directory");
    result
}

fn external_root(variable: &str) -> PathBuf {
    let result = PathBuf::from(std::env::var_os(variable)
        .unwrap_or_else(|| panic!("root-pinned external input {variable} required")));
    assert!(result.is_absolute() && result.is_dir(), "absolute retained input directory");
    result
}

fn save(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) {
    let mut output = OpenOptions::new().write(true).create_new(true).open(path)
        .expect("preserve existing C055 artifact bytes");
    output.write_all(bytes.as_ref()).expect("write C055 artifact");
}

fn function<'a>(encoding: &'a PublicEncoding, name: &str) -> &'a Function {
    encoding.functions.iter().find(|item| item.name == name)
        .unwrap_or_else(|| panic!("function {name} missing"))
}

#[test]
fn c055_exact_source_layout_and_canonical_query_leaf_composition() {
    let (_, plan, layout) = fixture(SOURCE);
    assert_eq!(plan.state_initial, [0x3f00_0000, 0xbe80_0000]);
    assert_eq!(plan.parameter_initial, [0x3f80_0000, 0x4000_0000]);
    assert_eq!((layout.state_bytes, layout.parameter_offset, layout.fingerprint),
               (48, 24, 13_551_907));
    assert_eq!(layout.completion_offset(&plan), Some(32));
    assert_eq!(plan.report_offset(), Some(60));
    assert_eq!((plan.saved_mode_offset(), plan.mode_offset()), (52, 56));
    assert_eq!((layout.context_words(&plan), layout.frame_bytes), (19, 152));
    let encoding = native_public::encode_completion_legacy(&plan, &layout)
        .expect("private certified ordinary Native composition");
    assert_eq!(encoding.stack_bytes, 152);
    assert!(encoding.stack_bytes < 4096 && encoding.stack_bytes % 16 == 8);
    assert_eq!(encoding.functions.iter().map(|item| item.name).collect::<Vec<_>>(), ORDINARY_EXPORTS);
    let mut frontier = 0;
    for item in &encoding.functions {
        assert_eq!(item.start, frontier, "contiguous complete function partition");
        assert!(item.end > item.start);
        if item.name == "aud_process" {
            assert_eq!((item.stack_bytes, item.prolog_bytes), (152, 7));
            let at = item.start as usize;
            assert_eq!(&encoding.bytes[at..at + 3], &[0x48, 0x81, 0xec]);
            assert_eq!(u32_at(&encoding.bytes, at + 3), 152);
            let epilog = item.epilog_start.expect("single declared framed epilog") as usize;
            assert_eq!(&encoding.bytes[epilog..epilog + 3], &[0x48, 0x81, 0xc4]);
            assert_eq!(u32_at(&encoding.bytes, epilog + 3), 152);
        } else {
            assert_eq!((item.stack_bytes, item.prolog_bytes), (0, 0));
            assert!(item.epilog_start.is_none());
        }
        frontier = item.end;
    }
    assert_eq!(frontier as usize, encoding.bytes.len());
    let queries = completion_queries::native(&plan, &layout).expect("unchanged canonical query pair");
    assert_eq!(queries.functions.len(), 2);
    let query_start = function(&encoding, "aud_completion_info_v1").start as usize;
    assert_eq!(&encoding.bytes[query_start..], queries.bytes.as_slice(),
               "append the complete unchanged query instruction stream");
    for leaf in &queries.functions {
        let composed = function(&encoding, leaf.name);
        assert_eq!(&encoding.bytes[composed.start as usize..composed.end as usize],
                   &queries.bytes[leaf.start..leaf.end], "canonical query leaf {}", leaf.name);
    }

    let old = external_root("C055_C053_IR_ROOT");
    let descriptor = module::descriptor(&plan).unwrap();
    assert_eq!(descriptor, fs::read(old.join("descriptor.bin")).unwrap(),
               "exact previously qualified shared backend identity");
    assert_eq!(plan.dump().as_bytes(), fs::read(old.join("plan.txt")).unwrap());
    let declared_layout = "{\"state_bytes\":48,\"parameter_offset\":24,\"report_offset\":32,\"fingerprint\":13551907,\"context_words\":19,\"private_report_offset\":60,\"generated_native_executions\":0}\n";
    assert_eq!(declared_layout.as_bytes(), fs::read(old.join("layout.json")).unwrap());
    let output = root("c055-layout");
    save(output.join("source.aud"), SOURCE);
    save(output.join("descriptor.bin"), descriptor);
    save(output.join("plan.txt"), plan.dump());
    save(output.join("layout.json"), declared_layout);
    save(output.join("scope.json"),
         "{\"private_native_ordinary_only\":true,\"canonical_query_bytes_equal\":true,\"generated_native_executions\":0}\n");
}

#[test]
fn c055_private_certificate_refusals_and_historical_factories_stay_closed() {
    let (program, plan, layout) = fixture(SOURCE);
    for replacement in [Layout::new_compact(&program, &plan).unwrap(),
                        Layout::new_ssa(&program, &plan).unwrap()] {
        assert!(native_public::encode_completion_legacy(&plan, &replacement).is_err());
    }
    let mut refusals = 2;
    for field in 0..4 {
        let mut stale = layout.clone();
        match field {
            0 => stale.fingerprint ^= 1,
            1 => stale.state_bytes -= 4,
            2 => stale.parameter_offset += 4,
            3 => stale.frame_bytes += 16,
            _ => unreachable!(),
        }
        assert!(native_public::encode_completion_legacy(&plan, &stale).is_err());
        refusals += 1;
    }
    let mut stale_plan = plan.clone();
    let observation = stale_plan.completion.as_mut().unwrap();
    std::mem::swap(&mut observation.on_token, &mut observation.off_token);
    stale_plan.verify().unwrap();
    assert!(native_public::encode_completion_legacy(&stale_plan, &layout).is_err());
    refusals += 1;
    let mut invalid_control = plan.clone();
    invalid_control.completion.as_mut().unwrap().on_parameter = 1;
    assert!(native_public::encode_completion_legacy(&invalid_control, &layout).is_err());
    refusals += 1;
    let none = SOURCE.lines().filter(|line| !line.contains("completion ")).collect::<Vec<_>>().join("\n");
    let (_, none_plan, none_layout) = fixture(&none);
    assert!(none_plan.completion.is_none());
    assert!(native_public::encode_completion_legacy(&none_plan, &none_layout).is_err());
    refusals += 1;
    let input = SOURCE.replace("output y:sample;", "input x:sample; output y:sample;");
    assert_ne!(input, SOURCE, "input refusal must use a changed source");
    let (_, input_plan, input_layout) = fixture(&input);
    assert!(native_public::encode_completion_legacy(&input_plan, &input_layout).is_err());
    refusals += 1;
    let mut table_program = program.clone();
    table_program.tables.push(musicalqlang::ir::TableResource {
        id: 0, name: "unused".into(), elements: vec![0],
    });
    let table_plan = Plan::lower(&table_program).unwrap();
    let table_layout = Layout::new(&table_program, &table_plan).unwrap();
    assert!(native_public::encode_completion_legacy(&table_plan, &table_layout).is_err());
    refusals += 1;

    assert!(native_public::encode(&plan, &layout).is_err());
    assert!(native_public::encode_with_events(&plan, &layout).is_err());
    assert!(public::emit_llvm(&plan, &layout).is_err());
    assert!(native::encode(&plan).is_err());
    assert!(native::encode_block(&plan).is_err());
    refusals += 5;
    let output = root("c055-refusals");
    for backend in [Backend::Native, Backend::Llvm, Backend::NativeAllocated] {
        for kind in ["internal", "ordinary-public", "event-public"] {
            let destination = output.join(format!("{}-{kind}", backend.name()));
            let result = match kind {
                "internal" => artifact::build(&plan, backend, &destination, 3).map(|_| ()),
                "ordinary-public" => public::build(&program, backend, &destination, 3).map(|_| ()),
                "event-public" => public::build_with_events(&program, backend, &destination, 3).map(|_| ()),
                _ => unreachable!(),
            };
            assert!(result.is_err(), "historical {kind} factory must remain closed");
            assert!(!destination.exists(), "refuse before filesystem output or tools");
            refusals += 1;
        }
    }
    save(output.join("scope.json"), format!(
        "{{\"refusals\":{refusals},\"ordinary_factories_closed\":true,\"events_closed\":true,\"alternate_storage_closed\":true,\"generated_native_executions\":0}}\n"));
}

#[test]
fn c055_complete_none_and_private_body_bytes_are_unchanged() {
    let (_, plan, layout) = fixture(include_str!("../../examples/cooperation_effect.aud"));
    assert!(plan.completion.is_none());
    let ordinary = native_public::encode(&plan, &layout).unwrap();
    let events = native_public::encode_with_events(&plan, &layout).unwrap();
    for (name, encoding, variable) in [
        ("ordinary", ordinary, "C055_NONE_ORDINARY_ROOT"),
        ("events", events, "C055_NONE_EVENTS_ROOT"),
    ] {
        let baseline = external_root(variable);
        assert_eq!(encoding.bytes, fs::read(baseline.join("original.bin")).unwrap(), "{name} full code");
        assert_eq!(encoding.object, fs::read(baseline.join("original.obj")).unwrap(), "{name} full COFF");
        assert_eq!(encoding.assembly.as_bytes(), fs::read(baseline.join("original.s")).unwrap(), "{name} full assembly");
    }
    let baseline = external_root("C055_C035_OBJECTS_ROOT");
    for (name, source) in BODY_FIXTURES {
        let (_, plan, layout) = fixture(source);
        let encoded = native::encode_completion_body(&plan, &layout).unwrap();
        assert_eq!(encoded.bytes, fs::read(baseline.join(format!("{name}-native-3/body.bin"))).unwrap(),
                   "{name}: preserve complete original body after capture-helper extraction");
    }
    save(root("c055-none").join("scope.json"),
         "{\"complete_none_public_files_equal\":6,\"complete_body_files_equal\":3,\"normalization\":false,\"recompiled_or_linked_baselines\":false,\"old_models_replayed\":false,\"generated_native_executions\":0}\n");
}

fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}
fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
fn cstring(bytes: &[u8]) -> String {
    String::from_utf8(bytes[..bytes.iter().position(|value| *value == 0).unwrap_or(bytes.len())].to_vec()).unwrap()
}
struct Section<'a> { name: String, bytes: &'a [u8], relocations: &'a [u8] }
struct Symbol { name: String, value: u32, section: i16, kind: u16, storage: u8 }
struct Coff<'a> { sections: Vec<Section<'a>>, symbols: Vec<Option<Symbol>> }
impl<'a> Coff<'a> {
    fn parse(bytes: &'a [u8]) -> Self {
        assert_eq!(u16_at(bytes, 0), 0x8664);
        assert_eq!(u16_at(bytes, 16), 0);
        let symbol_start = u32_at(bytes, 8) as usize;
        let symbol_count = u32_at(bytes, 12) as usize;
        let strings_start = symbol_start + symbol_count * 18;
        let strings_len = u32_at(bytes, strings_start) as usize;
        let strings = &bytes[strings_start..strings_start + strings_len];
        let mut sections = Vec::new();
        for index in 0..u16_at(bytes, 2) as usize {
            let at = 20 + index * 40;
            let size = u32_at(bytes, at + 16) as usize;
            let start = u32_at(bytes, at + 20) as usize;
            let relocations = u32_at(bytes, at + 24) as usize;
            let count = u16_at(bytes, at + 32) as usize * 10;
            sections.push(Section { name: cstring(&bytes[at..at + 8]),
                bytes: &bytes[start..start + size], relocations: &bytes[relocations..relocations + count] });
        }
        let mut symbols: Vec<Option<Symbol>> = (0..symbol_count).map(|_| None).collect();
        let mut index = 0;
        while index < symbol_count {
            let at = symbol_start + index * 18;
            let name = if u32_at(bytes, at) == 0 { cstring(&strings[u32_at(bytes, at + 4) as usize..]) }
                else { cstring(&bytes[at..at + 8]) };
            symbols[index] = Some(Symbol { name, value: u32_at(bytes, at + 8),
                section: u16_at(bytes, at + 12) as i16, kind: u16_at(bytes, at + 14), storage: bytes[at + 16] });
            index += 1 + usize::from(bytes[at + 17]);
        }
        Self { sections, symbols }
    }
    fn section(&self, name: &str) -> &Section<'a> {
        self.sections.iter().find(|item| item.name == name).unwrap()
    }
    fn normalized_pdata(&self) -> Vec<(u32, String, u32, u16)> {
        let pdata = self.section(".pdata");
        assert_eq!((pdata.bytes.len(), pdata.relocations.len()), (12, 30));
        let mut result = Vec::new();
        for relocation in pdata.relocations.chunks_exact(10) {
            let offset = u32_at(relocation, 0);
            let symbol = self.symbols[u32_at(relocation, 4) as usize].as_ref().unwrap();
            assert!(symbol.section > 0);
            result.push((offset, self.sections[symbol.section as usize - 1].name.clone(),
                symbol.value.checked_add(u32_at(pdata.bytes, offset as usize)).unwrap(), u16_at(relocation, 8)));
        }
        result.sort();
        result
    }
}

fn tool(directory: &Path, stage: &str, name: &str, arguments: &[String]) -> Vec<u8> {
    let executable = artifact::tool(name);
    let mut record = format!("tool={executable:?}\n");
    for (index, argument) in arguments.iter().enumerate() {
        writeln!(record, "argv[{index}]={argument:?}").unwrap();
    }
    record.push_str("removed_env=CCC_OVERRIDE_OPTIONS,LINK,_LINK_\n");
    save(directory.join(format!("{stage}.command.txt")), record);
    let result = Command::new(&executable).args(arguments)
        .env_remove("CCC_OVERRIDE_OPTIONS").env_remove("LINK").env_remove("_LINK_")
        .output().expect("root-pinned tool execution");
    save(directory.join(format!("{stage}.stdout")), &result.stdout);
    save(directory.join(format!("{stage}.stderr")), &result.stderr);
    save(directory.join(format!("{stage}.status.txt")), format!("{}\n", result.status));
    assert!(result.status.success(), "{name}: {}", String::from_utf8_lossy(&result.stderr));
    result.stdout
}

#[test]
fn c055_one_original_object_matches_independent_assembler_without_link_or_execution() {
    let (_, plan, layout) = fixture(SOURCE);
    let encoded = native_public::encode_completion_legacy(&plan, &layout).unwrap();
    let own = Coff::parse(&encoded.object);
    assert_eq!(&encoded.object[4..8], &[0, 0, 0, 0]);
    assert_eq!(own.sections.iter().map(|item| item.name.as_str()).collect::<Vec<_>>(), [".text", ".pdata", ".xdata"]);
    assert_eq!(own.section(".text").bytes, encoded.bytes);
    assert!(own.section(".text").relocations.is_empty(), "original constants remain immediate/scratch words");
    let process = function(&encoded, "aud_process");
    let expected_pdata = vec![
        (0, ".text".into(), process.start, 3),
        (4, ".text".into(), process.end, 3),
        (8, ".xdata".into(), 0, 3),
    ];
    assert_eq!(own.normalized_pdata(), expected_pdata);
    let xdata = own.section(".xdata").bytes;
    assert_eq!(xdata, &[1, 7, 2, 0, 7, 1, 19, 0], "single 152-byte ALLOC_LARGE process frame");
    let mut globals: Vec<_> = own.symbols.iter().flatten().filter(|item| item.storage == 2)
        .map(|item| item.name.as_str()).collect();
    globals.sort();
    let mut expected_globals = ORDINARY_EXPORTS.to_vec();
    expected_globals.sort();
    assert_eq!(globals, expected_globals, "exactly eight external functions, no helper/import symbols");
    for item in &encoded.functions {
        assert!(own.symbols.iter().flatten().any(|symbol| symbol.name == item.name
            && symbol.value == item.start && symbol.section == 1 && symbol.kind == 0x20 && symbol.storage == 2));
    }

    let output = root("c055-object");
    let source = output.join("wrapper.s");
    let object = output.join("wrapper.obj");
    let trusted = output.join("trusted.obj");
    save(&source, &encoded.assembly);
    save(&object, &encoded.object);
    save(output.join("wrapper.bin"), &encoded.bytes);
    let version = tool(&output, "version", "clang", &["--version".into()]);
    assert!(String::from_utf8(version).unwrap().lines().next().unwrap().contains("22.1.8"));
    tool(&output, "assemble", "clang", &[
        "--target=x86_64-pc-windows-msvc".into(), "-march=x86-64".into(),
        "-mno-incremental-linker-compatible".into(), "-x".into(), "assembler".into(),
        "-c".into(), source.display().to_string(), "-o".into(), trusted.display().to_string(),
    ]);
    let trusted_bytes = fs::read(&trusted).unwrap();
    let independent = Coff::parse(&trusted_bytes);
    assert_eq!(independent.section(".text").bytes, encoded.bytes, "every original instruction byte");
    assert!(independent.section(".text").relocations.is_empty());
    assert_eq!(independent.section(".xdata").bytes, xdata, "all unwind bytes");
    assert_eq!(independent.normalized_pdata(), own.normalized_pdata(), "all relocation meanings");
    let listing = tool(&output, "disassembly", "llvm-objdump", &[
        "-d".into(), "--x86-asm-syntax=intel".into(), object.display().to_string(),
    ]);
    save(output.join("wrapper.disassembly.txt"), &listing);
    let disassembly = String::from_utf8(listing).unwrap();
    assert!(!disassembly.lines().any(|line| line.split_whitespace()
        .any(|word| matches!(word, "call" | "callq"))), "no helper calls in complete wrapper");
    assert_eq!(disassembly.matches("stmxcsr").count(), 1);
    assert_eq!(disassembly.matches("ldmxcsr").count(), 2);
    let unwind = tool(&output, "unwind-symbols", "llvm-readobj", &[
        "--unwind".into(), "--symbols".into(), object.display().to_string(),
    ]);
    save(output.join("wrapper.unwind-symbols.txt"), unwind);
    save(output.join("wrapper.diagnostics.json"), public::object_diagnostics(
        &encoded.object, &disassembly, layout.frame_bytes));
    save(output.join("scope.json"),
         "{\"original_backend_object\":true,\"trusted_assembly_comparators\":1,\"linked\":false,\"loaded\":false,\"generated_native_executions\":0,\"machine_admission\":false,\"linked_image_admission\":false}\n");
}
