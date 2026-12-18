//! Independent assembler, complete text and unwind checks for compact public storage.
use musicalqcompiler::{artifact, native_public, plan::Plan, public::Layout};
use std::{fs, path::{Path, PathBuf}, process::Command};

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C013"))
        .join("native-public-compact-encoding").join(name)
}
fn u16_at(bytes: &[u8], offset: usize) -> u16 { u16::from_le_bytes(bytes[offset..offset + 2].try_into().unwrap()) }
fn u32_at(bytes: &[u8], offset: usize) -> u32 { u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) }
fn name(bytes: &[u8]) -> String {
    String::from_utf8(bytes[..bytes.iter().position(|v| *v == 0).unwrap_or(bytes.len())].to_vec()).unwrap()
}
struct Section<'a> { name: String, bytes: &'a [u8], relocations: &'a [u8] }
struct Coff<'a> { sections: Vec<Section<'a>>, symbols: Vec<Option<(String, u32, i16, u16, u8)>> }
impl<'a> Coff<'a> {
    fn parse(bytes: &'a [u8]) -> Self {
        assert_eq!(u16_at(bytes, 0), 0x8664); assert_eq!(u16_at(bytes, 16), 0);
        let symbol_start = u32_at(bytes, 8) as usize; let symbol_count = u32_at(bytes, 12) as usize;
        let string_start = symbol_start + symbol_count * 18; let string_len = u32_at(bytes, string_start) as usize;
        let strings = &bytes[string_start..string_start + string_len];
        let mut sections = Vec::new();
        for i in 0..u16_at(bytes, 2) as usize {
            let at = 20 + i * 40; let len = u32_at(bytes, at + 16) as usize; let start = u32_at(bytes, at + 20) as usize;
            let relocation_start = u32_at(bytes, at + 24) as usize; let relocation_len = u16_at(bytes, at + 32) as usize * 10;
            sections.push(Section { name: name(&bytes[at..at + 8]), bytes: &bytes[start..start + len],
                relocations: &bytes[relocation_start..relocation_start + relocation_len] });
        }
        let mut symbols = vec![None; symbol_count]; let mut i = 0;
        while i < symbol_count {
            let at = symbol_start + i * 18;
            let symbol_name = if u32_at(bytes, at) == 0 { name(&strings[u32_at(bytes, at + 4) as usize..]) } else { name(&bytes[at..at + 8]) };
            symbols[i] = Some((symbol_name, u32_at(bytes, at + 8), u16_at(bytes, at + 12) as i16,
                u16_at(bytes, at + 14), bytes[at + 16]));
            i += usize::from(bytes[at + 17]) + 1;
        }
        Self { sections, symbols }
    }
    fn section(&self, name: &str) -> &Section<'a> { self.sections.iter().find(|section| section.name == name).unwrap() }
    fn normalized_pdata(&self) -> Vec<(u32, String, u32, u16)> {
        let pdata = self.section(".pdata");
        assert_eq!(pdata.bytes.len(), 24); assert_eq!(pdata.relocations.len(), 60);
        let mut result = Vec::new();
        for relocation in pdata.relocations.chunks_exact(10) {
            let offset = u32_at(relocation, 0); let index = u32_at(relocation, 4) as usize; let kind = u16_at(relocation, 8);
            let (_, value, section, _, _) = self.symbols[index].as_ref().unwrap(); assert!(*section > 0);
            result.push((offset, self.sections[*section as usize - 1].name.clone(), value.checked_add(u32_at(pdata.bytes, offset as usize)).unwrap(), kind));
        }
        result.sort(); result
    }
}
fn run(name: &str, args: &[String], log: &mut String, path: &Path) -> String {
    let tool = artifact::tool(name); let mut command = Command::new(&tool); command.args(args);
    for key in ["CCC_OVERRIDE_OPTIONS", "LINK", "_LINK_"] { command.env_remove(key); }
    log.push_str(&format!("{} {args:?}\n", tool.display())); fs::write(path, &*log).unwrap();
    let result = command.output().unwrap_or_else(|error| {
        log.push_str(&format!("spawn failed: {error}\n")); fs::write(path, &*log).unwrap(); panic!("{name}: {error}");
    });
    let output = format!("{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
    log.push_str(&format!("status={}\n{output}\n", result.status)); fs::write(path, &*log).unwrap();
    assert!(result.status.success(), "{name}: {output}"); output
}

#[test]
fn compact_public_context_matches_clang_text_and_both_resolved_unwind_records() {
    let cases = [
        ("tiny", "processor CompactTiny { output y:f32; process { y = 0.0; } }"),
        ("effect", include_str!("../examples/cooperation_effect.aud")),
        ("fresh", include_str!("../docs/development/C013/held-out.aud")),
        ("poly", include_str!("../docs/development/C013/poly.aud")),
    ];
    let mut seen_short = false; let mut seen_long = false;
    for (label, source) in cases {
        let program = musicalqlang::compile(source, None).unwrap(); let plan = Plan::lower(&program).unwrap();
        let layout = Layout::new_compact(&program, &plan).unwrap();
        let context = layout.compact.as_ref().unwrap(); context.verify(&plan).unwrap();
        assert_eq!(context.descriptor, musicalqcompiler::module::descriptor(&plan).unwrap());
        let default = native_public::encode(&plan, &layout).unwrap();
        let encoding = native_public::encode_with_events(&plan, &layout).unwrap();
        assert_eq!(default.functions.len(), 6);
        assert_eq!(&encoding.bytes[..default.bytes.len()], default.bytes, "{label}: compact ordinary prefix remains exact");
        for (old, current) in default.functions.iter().zip(&encoding.functions) {
            assert_eq!((old.name, old.start, old.end, old.prolog_bytes, old.stack_bytes, old.epilog_start),
                (current.name, current.start, current.end, current.prolog_bytes, current.stack_bytes, current.epilog_start));
        }
        assert_eq!(encoding.stack_bytes, ((context.context_words(&plan) * 4 + 15) & !15) + 104);
        assert_eq!(layout.frame_bytes, ((context.context_words(&plan) * 4 + 15) & !15) + 72);
        assert!(encoding.stack_bytes < 4096); assert_eq!(encoding.stack_bytes % 16, 8);
        let expected_names = ["aud_query", "aud_prepare", "aud_reset", "aud_release", "aud_set_param", "aud_process",
            "aud_query_events", "aud_process_events"];
        assert_eq!(encoding.functions.iter().map(|f| f.name).collect::<Vec<_>>(), expected_names);
        let mut previous = 0;
        for function in &encoding.functions {
            assert_eq!(function.start, previous); assert!(function.end > function.start);
            if !matches!(function.name, "aud_process" | "aud_process_events") {
                assert_eq!((function.prolog_bytes, function.stack_bytes), (0, 0)); assert!(function.epilog_start.is_none());
            }
            previous = function.end;
        }
        assert_eq!(previous as usize, encoding.bytes.len());
        let original = Coff::parse(&encoding.object);
        assert_eq!(original.sections.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), [".text", ".pdata", ".xdata"]);
        assert_eq!(original.section(".text").bytes, encoding.bytes);
        assert!(original.section(".text").relocations.is_empty());
        let xdata = original.section(".xdata").bytes; assert_eq!(xdata.len(), 16);
        let processes = [&encoding.functions[5], &encoding.functions[7]];
        let mut expected_pdata = Vec::new();
        for (ordinal, process) in processes.into_iter().enumerate() {
            assert_eq!(process.stack_bytes, layout.frame_bytes + ordinal * 32);
            let expected_prolog = if process.stack_bytes <= 127 { 4 } else { 7 };
            assert_eq!(process.prolog_bytes, expected_prolog);
            let process_text = &encoding.bytes[process.start as usize..process.end as usize];
            assert_eq!(&process_text[..3], if expected_prolog == 4 { &[0x48, 0x83, 0xec] } else { &[0x48, 0x81, 0xec] });
            let encoded_frame = if expected_prolog == 4 { usize::from(process_text[3]) } else { u32_at(process_text, 3) as usize };
            assert_eq!(encoded_frame, process.stack_bytes);
            let epilog = process.epilog_start.unwrap() as usize;
            assert_eq!(&encoding.bytes[epilog..epilog + 3], if expected_prolog == 4 { &[0x48, 0x83, 0xc4] } else { &[0x48, 0x81, 0xc4] });
            let restored_frame = if expected_prolog == 4 { usize::from(encoding.bytes[epilog + 3]) } else { u32_at(&encoding.bytes, epilog + 3) as usize };
            assert_eq!(restored_frame, process.stack_bytes);
            assert_eq!(epilog + expected_prolog as usize + 1, process.end as usize);
            assert_eq!(encoding.bytes[process.end as usize - 1], 0xc3);
            seen_short |= expected_prolog == 4; seen_long |= expected_prolog == 7;
            let unwind = &xdata[ordinal * 8..ordinal * 8 + 8];
            assert_eq!(unwind[0], 1); assert_eq!(unwind[1], expected_prolog); assert_eq!(unwind[3], 0); assert_eq!(unwind[4], expected_prolog);
            let described_frame = if process.stack_bytes <= 128 {
                assert_eq!(unwind[2], 1); assert_eq!(unwind[5] & 15, 2); assert_eq!(&unwind[6..], &[0, 0]);
                usize::from(unwind[5] >> 4) * 8 + 8
            } else {
                assert_eq!(unwind[2], 2); assert_eq!(unwind[5], 1); usize::from(u16_at(unwind, 6)) * 8
            };
            assert_eq!(described_frame, process.stack_bytes);
            let at = ordinal as u32 * 12;
            expected_pdata.extend([(at, ".text".into(), process.start, 3), (at + 4, ".text".into(), process.end, 3),
                (at + 8, ".xdata".into(), ordinal as u32 * 8, 3)]);
        }
        assert_eq!(original.normalized_pdata(), expected_pdata);
        for function in &encoding.functions {
            assert!(original.symbols.iter().flatten().any(|(name, value, section, kind, storage)|
                name == function.name && *value == function.start && *section == 1 && *kind == 0x20 && *storage == 2));
        }
        let mut malformed = encoding.functions.clone(); malformed[7].stack_bytes += 16;
        assert!(native_public::coff(&encoding.bytes, &malformed).is_err());
        let mut malformed = encoding.functions.clone(); malformed[7].epilog_start = Some(malformed[7].start);
        assert!(native_public::coff(&encoding.bytes, &malformed).is_err());
        let dir = directory(label); fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("compact.txt"), context.report(&plan).unwrap()).unwrap();
        fs::write(dir.join("descriptor.bin"), &context.descriptor).unwrap();
        fs::write(dir.join("ordinary.obj"), &default.object).unwrap();
        fs::write(dir.join("ordinary.bin"), &default.bytes).unwrap();
        let original_layout = Layout::new(&program, &plan);
        if matches!(label, "tiny" | "effect") {
            let original_layout = original_layout.unwrap(); assert!(original_layout.compact.is_none());
            let original = native_public::encode(&plan, &original_layout).unwrap();
            assert_eq!(original.stack_bytes, ((plan.context_words() * 4 + 15) & !15) + 72);
            // Private storage selection never changes public lifecycle functions.
            let leaf_end = original.functions[4].end as usize;
            assert_eq!(&original.bytes[..leaf_end], &default.bytes[..leaf_end]);
            fs::write(dir.join("default.obj"), &original.object).unwrap();
            fs::write(dir.join("default.bin"), &original.bytes).unwrap();
        } else {
            assert!(original_layout.unwrap_err().contains("public stack frame"));
            assert!(context.context_words(&plan) < plan.context_words());
        }
        let listing = dir.join("original.s"); let own_object = dir.join("original.obj"); let assembled = dir.join("trusted.obj");
        fs::write(&listing, &encoding.assembly).unwrap(); fs::write(&own_object, &encoding.object).unwrap();
        fs::write(dir.join("original.bin"), &encoding.bytes).unwrap(); fs::write(dir.join("source.aud"), source).unwrap();
        let mut log = String::new(); let command_log = dir.join("commands.txt");
        let version = run("clang", &["--version".into()], &mut log, &command_log); assert!(version.lines().next().unwrap().contains("22.1.8"));
        run("clang", &["--target=x86_64-pc-windows-msvc".into(), "-c".into(), "-x".into(), "assembler".into(),
            listing.display().to_string(), "-o".into(), assembled.display().to_string()], &mut log, &command_log);
        let trusted_bytes = fs::read(&assembled).unwrap(); let trusted = Coff::parse(&trusted_bytes);
        assert_eq!(trusted.section(".text").bytes, encoding.bytes, "{label}: exact original instruction bytes");
        assert_eq!(trusted.section(".xdata").bytes, xdata, "{label}: exact unwind bytes");
        assert_eq!(trusted.normalized_pdata(), original.normalized_pdata(), "{label}: all six relocation meanings");
        let decoded = run("llvm-objdump", &["-d".into(), "--x86-asm-syntax=intel".into(), own_object.display().to_string()], &mut log, &command_log);
        assert!(!decoded.lines().any(|line| line.split_whitespace().any(|word| matches!(word, "call" | "callq"))), "{label}: unsupported call");
        assert_eq!(decoded.matches("stmxcsr").count(), 2); assert_eq!(decoded.matches("ldmxcsr").count(), 4);
        let unwind = run("llvm-readobj", &["--unwind".into(), own_object.display().to_string()], &mut log, &command_log);
        fs::write(dir.join("commands.txt"), log).unwrap(); fs::write(dir.join("disassembly.txt"), decoded).unwrap();
        fs::write(dir.join("unwind.txt"), unwind).unwrap();
    }
    assert!(seen_short && seen_long, "both fixed allocation forms must be independently assembled");
}
