//! C020: actual reused-output requests, with byte-exact retained prior bundles.
//! No generated module is loaded by these lifecycle controls.
use musicalqcompiler::{artifact::Backend, llvm::Literals, public::{self, LlvmOptions, Storage}};
use std::{collections::BTreeMap, fs, path::{Path, PathBuf}, process::{Command, Output}};

// Independent finite ownership list. Do not reuse the production list: these
// controls must notice a managed output that was accidentally left behind.
const SUFFIXES: &[&str] = &["dll", "plan", "program.txt", "descriptor.bin", "ll", "optimized.ll", "obj", "bin", "s",
    "disassembly.txt", "object-diagnostics.json", "headers.txt", "metadata.json", "commands.txt", "compact.txt",
    "allocation.txt", "allocation.json", "source.aud", "wav", "lib", "exp", "build-state.json"];
const POLY: &str = include_str!("../docs/development/C013/poly.aud");

fn directory(name: &str) -> PathBuf {
    std::env::var_os("MUSICALQ_TEST_ARTIFACT_ROOT").map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("artifacts/development-C020"))
        .join("artifact-reuse").join(name)
}
fn family(directory: &Path, stem: &str) -> BTreeMap<String, Vec<u8>> {
    SUFFIXES.iter().filter_map(|suffix| {
        let name = format!("{stem}.{suffix}"); let path = directory.join(&name);
        path.exists().then(|| { assert!(path.is_file(), "owned file is not a file: {}", path.display());
            (name, fs::read(path).unwrap()) })
    }).collect()
}
fn inventory(directory: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    fn visit(root: &Path, directory: &Path, rows: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path(); let kind = fs::symlink_metadata(&path).unwrap();
            assert!(!kind.file_type().is_symlink(), "test evidence contains a symlink");
            let name = path.strip_prefix(root).unwrap().to_owned();
            if kind.is_dir() { rows.insert(name, None); visit(root, &path, rows); }
            else { assert!(kind.is_file()); rows.insert(name, Some(fs::read(path).unwrap())); }
        }
    }
    let mut rows = BTreeMap::new(); visit(directory, directory, &mut rows); rows
}
fn attempt(directory: &Path, stem: &str, number: usize) -> PathBuf {
    directory.join(".musicalq-history").join(stem).join(format!("attempt-{number:06}"))
}

// A separate reader for the flat request-receipt contract. It rejects duplicate
// fields, malformed strings, missing commas, and trailing bytes.
#[derive(Debug, PartialEq)]
enum Scalar { Null, Bool(bool), Number(usize), String(String) }
struct Reader<'a> { bytes: &'a [u8], at: usize }
impl Reader<'_> {
    fn whitespace(&mut self) { while self.bytes.get(self.at).is_some_and(u8::is_ascii_whitespace) { self.at += 1; } }
    fn take(&mut self, byte: u8) { self.whitespace(); assert_eq!(self.bytes.get(self.at), Some(&byte)); self.at += 1; }
    fn string(&mut self) -> String {
        self.take(b'"'); let mut result = String::new();
        loop {
            let byte = *self.bytes.get(self.at).expect("unterminated receipt string"); self.at += 1;
            match byte {
                b'"' => return result,
                b'\\' => { let escape = *self.bytes.get(self.at).unwrap(); self.at += 1;
                    result.push(match escape {
                        b'"' => '"', b'\\' => '\\', b'/' => '/', b'b' => '\u{0008}', b'f' => '\u{000c}',
                        b'n' => '\n', b'r' => '\r', b't' => '\t',
                        b'u' => { let digits = std::str::from_utf8(self.bytes.get(self.at..self.at + 4).unwrap()).unwrap();
                            self.at += 4; char::from_u32(u32::from_str_radix(digits, 16).unwrap()).unwrap() },
                        _ => panic!("invalid receipt escape"),
                    });
                }
                0..=31 => panic!("unescaped receipt control character"),
                32..=127 => result.push(byte as char),
                _ => { self.at -= 1; let ch = std::str::from_utf8(&self.bytes[self.at..]).unwrap().chars().next().unwrap();
                    self.at += ch.len_utf8(); result.push(ch); }
            }
        }
    }
    fn value(&mut self) -> Scalar {
        self.whitespace(); match *self.bytes.get(self.at).expect("missing receipt value") {
            b'"' => Scalar::String(self.string()),
            b'n' => { assert_eq!(self.bytes.get(self.at..self.at + 4), Some(b"null".as_slice())); self.at += 4; Scalar::Null }
            b't' => { assert_eq!(self.bytes.get(self.at..self.at + 4), Some(b"true".as_slice())); self.at += 4; Scalar::Bool(true) }
            b'f' => { assert_eq!(self.bytes.get(self.at..self.at + 5), Some(b"false".as_slice())); self.at += 5; Scalar::Bool(false) }
            b'0'..=b'9' => { let start = self.at; while self.bytes.get(self.at).is_some_and(u8::is_ascii_digit) { self.at += 1; }
                let text = std::str::from_utf8(&self.bytes[start..self.at]).unwrap();
                assert!(text.len() == 1 || !text.starts_with('0')); Scalar::Number(text.parse().unwrap()) }
            _ => panic!("invalid receipt scalar"),
        }
    }
}
fn receipt(path: &Path, stem: &str, number: usize, status: &str) {
    let bytes = fs::read(path).unwrap(); let mut reader = Reader { bytes: &bytes, at: 0 };
    let mut fields = BTreeMap::new(); reader.take(b'{'); reader.whitespace();
    if reader.bytes.get(reader.at) != Some(&b'}') { loop {
        let key = reader.string(); reader.take(b':'); assert!(fields.insert(key, reader.value()).is_none()); reader.whitespace();
        if reader.bytes.get(reader.at) == Some(&b'}') { break; } reader.take(b',');
    }}
    reader.take(b'}'); reader.whitespace(); assert_eq!(reader.at, bytes.len());
    let text = |value: &str| Scalar::String(value.to_owned());
    assert_eq!(fields.get("schema"), Some(&Scalar::Number(1)));
    assert_eq!(fields.get("scope"), Some(&text("compiler-artifact")));
    assert_eq!(fields.get("stem"), Some(&text(stem))); assert_eq!(fields.get("attempt"), Some(&Scalar::Number(number)));
    assert_eq!(fields.get("status"), Some(&text(status)));
    assert_eq!(fields.get("cleanup_complete"), Some(&Scalar::Bool(true)));
    assert_eq!(fields.get("root_started"), Some(&Scalar::Bool(true)));
    assert!(matches!(fields.get("history"), Some(Scalar::String(history)) if !history.is_empty()));
    if status == "accepted" { assert_eq!(fields.get("error"), Some(&Scalar::Null)); }
    else { assert!(matches!(fields.get("error"), Some(Scalar::String(error)) if !error.is_empty())); }
}
fn check_request(directory: &Path, stem: &str, number: usize, status: &str) {
    let current = directory.join(format!("{stem}.build-state.json")); let retained = attempt(directory, stem, number).join("result.json");
    receipt(&current, stem, number, status); receipt(&retained, stem, number, status);
    assert_eq!(fs::read(current).unwrap(), fs::read(retained).unwrap());
    assert!(!directory.join(format!(".{stem}.build-lock")).exists());
}
fn unrelated(directory: &Path, stem: &str) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let rows = inventory(directory); rows.into_iter().filter(|(name, _)| {
        !name.starts_with(".musicalq-history") && name != Path::new(&format!(".{stem}.build-lock")) &&
            !SUFFIXES.iter().any(|suffix| name == Path::new(&format!("{stem}.{suffix}")))
    }).collect()
}
fn seed_unrelated(directory: &Path, stem: &str) {
    fs::create_dir_all(directory.join("user-notes/empty")).unwrap();
    fs::write(directory.join("user-notes/keep.bin"), [0, 255, 12, 34]).unwrap();
    fs::write(directory.join(format!("{stem}.notes.txt")), "this prefix does not grant ownership\n").unwrap();
    fs::write(directory.join("other-backend.dll"), "unrelated backend sentinel\n").unwrap();
}

#[test]
fn public_probe_failure_retires_stale_acceptance_and_preserves_every_prior_bundle() {
    let directory = directory("public-api"); assert!(!directory.exists()); fs::create_dir_all(&directory).unwrap();
    let stem = "public-llvm"; seed_unrelated(&directory, stem); let untouched = unrelated(&directory, stem);
    let program = musicalqlang::compile(POLY, Some("Poly")).unwrap();
    let build = |opt| public::build_with_literals(&program, Backend::Llvm, &directory, opt, false, Storage::Ssa, Literals::Interned);
    let first = build(3).unwrap(); assert_eq!(first.dll.file_name().unwrap(), "public-llvm.dll");
    check_request(&directory, stem, 1, "accepted"); let accepted = family(&directory, stem);
    assert!(accepted.contains_key("public-llvm.dll") && accepted.contains_key("public-llvm.metadata.json"));
    let first_history = inventory(&attempt(&directory, stem, 1)); let before = inventory(&directory);
    assert!(build(1).err().unwrap().contains("optimization"));
    let error = public::build_with_llvm_options(&program, Backend::Native, &directory, 3, false, Storage::Ssa,
        LlvmOptions { literals: Literals::Interned, recompute_copy_pointers: true }).err().unwrap();
    assert!(error.contains("recomputed")); assert_eq!(inventory(&directory), before, "API preflight does not begin a request");
    let error = build(0).err().unwrap(); assert!(error.contains("public module contains a helper call or stack probe"), "{error}");
    assert!(error.contains("__chkstk"), "genuine stack-probe evidence is retained: {error}");
    check_request(&directory, stem, 2, "rejected");
    assert_eq!(family(&attempt(&directory, stem, 2).join("previous"), stem), accepted);
    assert_eq!(inventory(&attempt(&directory, stem, 1)), first_history);
    for suffix in ["dll", "metadata.json", "source.aud", "wav"] { assert!(!directory.join(format!("{stem}.{suffix}")).exists()); }
    for suffix in ["obj", "ll", "disassembly.txt", "object-diagnostics.json", "commands.txt"] {
        assert!(directory.join(format!("{stem}.{suffix}")).is_file(), "failure retains {suffix}");
    }
    let commands = fs::read_to_string(directory.join("public-llvm.commands.txt")).unwrap();
    assert!(!commands.lines().any(|line| line.contains("lld-link") && line.contains("/dll")), "probe rejection precedes linking");
    let diagnostics = fs::read_to_string(directory.join("public-llvm.object-diagnostics.json")).unwrap();
    assert!(diagnostics.contains("\"stack_probe\"") && diagnostics.contains("__chkstk"));
    assert_eq!(unrelated(&directory, stem), untouched);
    let rejected = family(&directory, stem); let histories = inventory(&directory.join(".musicalq-history"));
    let recovered = build(3).unwrap(); assert_eq!(recovered.dll, first.dll);
    check_request(&directory, stem, 3, "accepted");
    assert_eq!(family(&attempt(&directory, stem, 3).join("previous"), stem), rejected);
    let recovered_histories = inventory(&directory.join(".musicalq-history"));
    for (path, bytes) in histories { assert_eq!(recovered_histories.get(&path), Some(&bytes)); }
    for suffix in ["dll", "ll", "descriptor.bin", "metadata.json"] {
        let name = format!("{stem}.{suffix}"); assert_eq!(&fs::read(directory.join(&name)).unwrap(), accepted.get(&name).unwrap(), "recovery retains exact {suffix}");
    }
    assert_eq!(unrelated(&directory, stem), untouched);
}

fn cli(source: &Path, directory: &Path, storage: &str, label: &str) -> Output {
    let saved = source.parent().unwrap().join("requests").join(label); assert!(!saved.exists()); fs::create_dir_all(&saved).unwrap();
    fs::write(saved.join("command.txt"), format!("{:?} build {:?} --abi public --backend native --public-storage {storage} --out {:?}\n",
        env!("CARGO_BIN_EXE_audioc"), source, directory)).unwrap();
    if source.is_file() { fs::write(saved.join("input.aud"), fs::read(source).unwrap()).unwrap(); }
    else { assert!(!source.exists()); fs::write(saved.join("source-absent.txt"), "input path absent before request\n").unwrap(); }
    let output = Command::new(env!("CARGO_BIN_EXE_audioc")).args(["build"]).arg(source)
        .args(["--abi", "public", "--backend", "native", "--public-storage", storage, "--out"])
        .arg(directory).output().unwrap();
    fs::write(saved.join("stdout.log"), &output.stdout).unwrap(); fs::write(saved.join("stderr.log"), &output.stderr).unwrap();
    fs::write(saved.join("status.txt"), format!("{}\n", output.status)).unwrap(); output
}

#[test]
fn reused_cli_sources_optional_reports_and_no_write_preflights_have_exact_provenance() {
    let root = directory("cli"); assert!(!root.exists()); let output = root.join("output"); fs::create_dir_all(&output).unwrap();
    let stem = "public-native"; seed_unrelated(&output, stem); let untouched = unrelated(&output, stem);
    let source = root.join("source.aud"); let first_source = "processor Reused { output y:f32; process { y=0.25; } }\n";
    fs::write(&source, first_source).unwrap(); let first = cli(&source, &output, "compact", "first-compact");
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr)); check_request(&output, stem, 1, "accepted");
    assert_eq!(fs::read(output.join("public-native.source.aud")).unwrap(), first_source.as_bytes());
    assert!(output.join("public-native.compact.txt").is_file()); let accepted = family(&output, stem); let before = inventory(&output);
    fs::write(&source, "processor malformed").unwrap(); let invalid_source = cli(&source, &output, "legacy", "invalid-source");
    assert!(!invalid_source.status.success()); assert_eq!(inventory(&output), before, "invalid source never starts emission");
    let missing = root.join("does-not-exist.aud"); let invalid_policy = cli(&missing, &output, "ssa", "invalid-policy");
    assert!(!invalid_policy.status.success()); let error = String::from_utf8_lossy(&invalid_policy.stderr);
    assert!(error.contains("SSA public storage requires llvm")); assert!(!error.contains("does-not-exist.aud"));
    assert_eq!(inventory(&output), before, "invalid policy precedes source read and output mutation");
    let second_source = "processor Reused { output y:f32; process { y=-0.5; } }\n";
    fs::write(&source, second_source).unwrap(); let second = cli(&source, &output, "legacy", "second-legacy");
    assert!(second.status.success(), "{}", String::from_utf8_lossy(&second.stderr)); check_request(&output, stem, 2, "accepted");
    assert_eq!(family(&attempt(&output, stem, 2).join("previous"), stem), accepted);
    assert!(!output.join("public-native.compact.txt").exists(), "legacy build retires the earlier optional compact report");
    assert_eq!(fs::read(output.join("public-native.source.aud")).unwrap(), second_source.as_bytes());
    assert_ne!(fs::read(output.join("public-native.descriptor.bin")).unwrap(), accepted["public-native.descriptor.bin"]);
    assert_ne!(fs::read(output.join("public-native.dll")).unwrap(), accepted["public-native.dll"]);
    assert_eq!(unrelated(&output, stem), untouched);
}
