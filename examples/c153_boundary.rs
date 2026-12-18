#[path = "../tests/support/c153_boundary.rs"]
mod boundary;

use musicalqcompiler::{artifact::{self, Backend}, host::{ExecutionMode, Instance}, llvm,
    module, Result, LANGUAGE_REVISION};
use musicalqlang::table_resource::sha256;
use std::{env, fs::{self, OpenOptions}, io::Write, path::{Path, PathBuf}};

const MANIFEST: &str = "boundary-manifest.tsv";
const ROUTES: &[u8] = b"native\topt=3;exact;no-fallback\nllvm\topt=3;literals=interned;tick_noimplicitfloat=true;interval_divisions=legacy;no-fallback\n";
const HELPER_SOURCE: &[u8] = include_bytes!("c153_boundary.rs");
const FIXTURE_SOURCE: &[u8] = include_bytes!("../tests/support/c153_boundary.rs");

fn save(path: &Path, data: &[u8]) -> Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| e.to_string())?;
    file.write_all(data).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}

fn files(root: &Path, dir: &Path, found: &mut Vec<PathBuf>) -> Result<()> {
    for item in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = item.map_err(|e| e.to_string())?.path();
        let info = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if info.file_type().is_symlink() { return Err("artifact indirection refused".into()); }
        #[cfg(windows)]
        { use std::os::windows::fs::MetadataExt; if info.file_attributes() & 0x400 != 0 { return Err("artifact reparse point refused".into()); } }
        if info.is_dir() { files(root, &path, found)?; }
        else if info.is_file() { if path != root.join(MANIFEST) { found.push(path); } }
        else { return Err("unsupported artifact entry".into()); }
    }
    Ok(())
}

fn manifest(root: &Path) -> Result<Vec<u8>> {
    let mut paths = Vec::new();
    files(root, root, &mut paths)?;
    paths.sort();
    let root_text = root.to_str().ok_or("artifact root must be UTF-8")?;
    if root_text.contains(['\t', '\r', '\n']) { return Err("unsupported artifact root spelling".into()); }
    let mut text = format!("c153-boundary-artifacts-v1\nroot\t{root_text}\nfrontend\t{LANGUAGE_REVISION}\nvalues\t65536\n");
    for path in paths {
        let relative = path.strip_prefix(root).map_err(|e| e.to_string())?.to_str().ok_or("artifact path must be UTF-8")?.replace('\\', "/");
        if relative.contains(['\t', '\r', '\n']) { return Err("unsupported artifact path spelling".into()); }
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        text.push_str(&format!("file\t{relative}\t{}\t{}\n", bytes.len(), sha256(&bytes)));
    }
    Ok(text.into_bytes())
}

fn tools() -> Result<Vec<u8>> {
    let mut result = String::new();
    for name in ["clang", "lld-link", "llvm-objdump", "llvm-readobj"] {
        let path = fs::canonicalize(artifact::tool(name)).map_err(|e| e.to_string())?;
        let data = fs::read(&path).map_err(|e| e.to_string())?;
        result.push_str(&format!("{name}\t{}\t{}\n", path.display(), sha256(&data)));
    }
    Ok(result.into_bytes())
}

fn helper_identity() -> Result<Vec<u8>> {
    let path = fs::canonicalize(env::current_exe().map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let text = path.to_str().ok_or("helper executable path must be UTF-8")?;
    if text.contains(['\t', '\r', '\n']) { return Err("unsupported helper path spelling".into()); }
    let bytes = fs::read(&path).map_err(|e| e.to_string())?;
    Ok(format!("executable\t{text}\t{}\n", sha256(&bytes)).into_bytes())
}

fn binding(root: &Path, source: &str, plan: &musicalqcompiler::plan::Plan) -> Result<()> {
    for (name, expected) in [("source.aud", source.as_bytes().to_vec()), ("plan.txt", plan.dump().into_bytes()),
        ("descriptor.bin", module::descriptor(plan)?), ("routes.tsv", ROUTES.to_vec()),
        ("helper-identity.tsv", helper_identity()?), ("helper-source.rs", HELPER_SOURCE.to_vec()),
        ("fixture-source.rs", FIXTURE_SOURCE.to_vec())] {
        if fs::read(root.join(name)).map_err(|e| e.to_string())? != expected { return Err(format!("fixture binding differs: {name}")); }
    }
    for backend in ["llvm", "native"] {
        for suffix in ["dll", "obj", "plan", "descriptor.bin", "metadata.json", "disassembly.txt", "headers.txt", "commands.txt"] {
            let path = root.join(backend).join(format!("{backend}.{suffix}"));
            if fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?.is_empty() { return Err("empty required artifact".into()); }
        }
        let descriptor = fs::read(root.join(backend).join(format!("{backend}.descriptor.bin"))).map_err(|e| e.to_string())?;
        if descriptor != module::descriptor(plan)? { return Err("route descriptor differs".into()); }
        let metadata = fs::read_to_string(root.join(backend).join(format!("{backend}.metadata.json"))).map_err(|e| e.to_string())?;
        if !metadata.contains(&format!("\"backend\": \"{backend}\"")) || !metadata.contains("\"fallback\": false")
            || !metadata.contains("\"llvm_opt\": 3") || !metadata.contains("\"plan_values\": 65536") {
            return Err("route metadata differs".into());
        }
    }
    Ok(())
}

fn construct(out: &Path) -> Result<()> {
    let (source, _, plan) = boundary::fixture(boundary::FRONTIER)?;
    fs::create_dir(out).map_err(|e| e.to_string())?;
    let root = fs::canonicalize(out).map_err(|e| e.to_string())?;
    save(&root.join("source.aud"), source.as_bytes())?;
    save(&root.join("plan.txt"), plan.dump().as_bytes())?;
    save(&root.join("descriptor.bin"), &module::descriptor(&plan)?)?;
    save(&root.join("helper-identity.tsv"), &helper_identity()?)?;
    save(&root.join("helper-source.rs"), HELPER_SOURCE)?;
    save(&root.join("fixture-source.rs"), FIXTURE_SOURCE)?;
    let tool_bytes = tools()?;
    save(&root.join("tools.tsv"), &tool_bytes)?;
    save(&root.join("routes.tsv"), ROUTES)?;
    let native = artifact::build_exact(&plan, Backend::Native, &root.join("native"), 3)?;
    let llvm = artifact::build_with_llvm_options(&plan, Backend::Llvm, &root.join("llvm"), 3,
        llvm::Options { literals: llvm::Literals::Interned, tick_noimplicitfloat: true })?;
    if native.backend != Backend::Native || llvm.backend != Backend::Llvm { return Err("unexpected backend or fallback".into()); }
    if tools()? != tool_bytes { return Err("tool identity changed during construction".into()); }
    binding(&root, &source, &plan)?;
    save(&root.join("construction.json"), b"{\"existing_internal_factory_checks_returned_success\":true,\"rich_public_instruction_certificate\":false,\"independent_actual_artifact_review\":\"pending\",\"modules_loaded\":false,\"generated_DSP_executions\":0}\n")?;
    let bytes = manifest(&root)?;
    save(&root.join(MANIFEST), &bytes)?;
    println!("constructed values=65536 manifest_sha256={} generated_DSP_executions=0", sha256(&bytes));
    Ok(())
}

fn replay(out: &Path, expected: &str) -> Result<()> {
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err("a reviewed full lowercase manifest SHA-256 is required".into());
    }
    let root = fs::canonicalize(out).map_err(|e| e.to_string())?;
    let bytes = fs::read(root.join(MANIFEST)).map_err(|e| e.to_string())?;
    if sha256(&bytes) != expected || manifest(&root)? != bytes { return Err("retained artifact manifest or bound file differs".into()); }
    let (source, _, plan) = boundary::fixture(boundary::FRONTIER)?;
    binding(&root, &source, &plan)?;
    let mut timelines = 0;
    for backend in ["native", "llvm"] {
        let dll = root.join(backend).join(format!("{backend}.dll"));
        let mut instance = unsafe { Instance::load_prepared(&dll, &plan, 48000.0, 4)? };
        for mode in [ExecutionMode::Block, ExecutionMode::Tick] { for (step, expected) in boundary::ORACLES {
            for chunks in [&[4usize][..], &[1usize, 3][..]] {
                instance.reprepare(48000.0, 4)?;
                instance.set_execution_mode(mode);
                instance.parameters_mut()[0] = f32::from_bits(step);
                let mut input = [f32::from_bits(0x7fc0_5315); 6];
                let mut output = [f32::from_bits(0x7fc0_5315); 6];
                for (cell, word) in input[1..5].iter_mut().zip(boundary::INPUT_WORDS) { *cell = f32::from_bits(word); }
                let original: Vec<u32> = input.iter().map(|v| v.to_bits()).collect();
                let mut at = 0;
                for count in chunks {
                    instance.process(&input[1 + at..1 + at + count], &mut output[1 + at..1 + at + count]).map_err(|e| e.to_string())?;
                    at += count;
                }
                let input_words: Vec<u32> = input.iter().map(|v| v.to_bits()).collect();
                let output_words: Vec<u32> = output.iter().map(|v| v.to_bits()).collect();
                let parameters: Vec<u32> = instance.parameters().iter().map(|v| v.to_bits()).collect();
                let state = instance.state();
                let passed = at == 4 && output_words[1..5] == expected
                    && [output_words[0], output_words[5]] == [0x7fc0_5315; 2]
                    && input_words == original && parameters == [step] && state.is_empty();
                println!("{{\"kind\":\"c153-finite-case\",\"backend\":\"{backend}\",\"mode\":\"{mode:?}\",\"step_bits\":{step},\"chunks\":{chunks:?},\"input_words\":{input_words:?},\"output_words\":{output_words:?},\"expected_output_words\":{expected:?},\"parameter_words\":{parameters:?},\"state_words\":{state:?},\"passed\":{passed}}}");
                if !passed {
                    return Err(format!("finite literal oracle or buffer guard failed: {backend} {mode:?} step={step:08x}"));
                }
                timelines += 1;
            }
        }}
    }
    if manifest(&root)? != bytes { return Err("artifact packet changed during replay".into()); }
    println!("replayed values=65536 timelines={timelines} samples={} backends=native,llvm modes=block,tick literal_oracles=2", timelines * 4);
    Ok(())
}

fn run() -> Result<()> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments.as_slice() {
        [phase, out] if phase == "construct" => construct(Path::new(out)),
        [phase, out, digest] if phase == "replay" => replay(Path::new(out), digest),
        _ => Err("usage: c153_boundary construct FRESH_DIRECTORY | replay RETAINED_DIRECTORY REVIEWED_MANIFEST_SHA256".into()),
    }
}

fn main() { if let Err(error) = run() { eprintln!("{error}"); std::process::exit(1); } }
