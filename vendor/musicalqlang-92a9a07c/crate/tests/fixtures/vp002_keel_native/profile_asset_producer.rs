#[path = "../../../tools/parameter_map.rs"]
#[allow(dead_code)]
mod parameter_map;
#[path = "../../../tools/plugin_contract.rs"]
#[allow(dead_code)]
mod plugin_contract;
#[path = "../../../tools/preset_store.rs"]
#[allow(dead_code)]
mod preset_store;

use musicalqlang::{
    backend::{self, json_string, Llvm},
    host::{Module, Requirements},
    ir::Value,
    rate_profile::{self, NativeRateProfile},
    source_modules::{load_module, DependencyReport, FilesystemProvider, ModuleCompilation, SourceProvider},
    table_resource::sha256,
};
use plugin_contract::{Binding, Contract, ProfiledContract};
use std::{error::Error, fs, io::Write, path::{Component, Path, PathBuf}, process::Command};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const CHECKER_SHA256: &str = "6a5c0bdbdaf4345830c9ac7d682fd2a0c96190d4fc4969f3e83ba99e76f662ad";
const PROFILE: NativeRateProfile = NativeRateProfile::Vst3WideV1;

struct Selection<'a> {
    variant: &'static str,
    source_leaf: &'static str,
    source_pin: SourcePin<'a>,
    explicit_entry: Option<&'a str>,
    processor: &'a str,
    parameters: &'a [(u32, u32, &'a str)],
    product: Option<Product<'a>>,
    infinite_tail: bool,
}

#[derive(Clone, Copy)]
struct Product<'a> {
    id: &'a str,
    name: &'a str,
    vendor: &'a str,
    class: &'a str,
}

impl<'a> Selection<'a> {
    fn entry(&self) -> &'a str {
        self.explicit_entry.unwrap_or(self.source_leaf)
    }

    fn selected_processor(&self) -> Option<&'a str> {
        self.explicit_entry.map(|_| self.processor)
    }
}

#[derive(Clone, Copy)]
enum SourcePin<'a> {
    Leaf(&'a str),
    Graph(&'a str),
}

struct SourceInput {
    compilation: ModuleCompilation,
    files: Vec<(String, Vec<u8>)>,
    graph_resource: Option<Vec<u8>>,
}

const SELECTIONS: [Selection<'static>; 3] = [
    Selection { variant: "gain", source_leaf: "gain.aud", source_pin: SourcePin::Leaf("0c2ed8695b6e564100fcf10932ce88a2db67728bb4d915301304dbb6f018af11"), explicit_entry: None, product: None, processor: "VP002StereoGain", parameters: &[(1, 0x3f800000, "musicalqlang.vp001.level")], infinite_tail: false },
    Selection { variant: "memory", source_leaf: "stereo-memory.aud", source_pin: SourcePin::Leaf("8424f91ebe8fdbaa05f284779d638f71426a74ade705621db8ebfc89c09741f0"), explicit_entry: None, product: None, processor: "ContractEffect", parameters: &[(1001, 0x3f000000, "musicalqlang.vp001.level"), (1002, 0, "musicalqlang.vp001.feedback")], infinite_tail: true },
    Selection { variant: "rate", source_leaf: "rate.aud", source_pin: SourcePin::Leaf("8a163d76d2ed421cf0c82f004916c04056a48aa5231989b3f5f60a1213b11148"), explicit_entry: None, product: None, processor: "VP002StereoRate", parameters: &[(1, 0x3f800000, "musicalqlang.vp001.level")], infinite_tail: true },
];

fn require(value: bool, message: impl Into<String>) -> Result<()> {
    if value { Ok(()) } else { Err(std::io::Error::other(message.into()).into()) }
}

fn path_text(path: &Path) -> Result<&str> {
    path.to_str().ok_or_else(|| std::io::Error::other("explicit paths must be Unicode").into())
}

fn checked(path: &Path, directory: bool) -> Result<()> {
    require(path.is_absolute(), format!("expected absolute path: {}", path.display()))?;
    require(!path.components().any(|part| matches!(part, Component::CurDir | Component::ParentDir)), "path must not contain dot components")?;
    for ancestor in path.ancestors() {
        let metadata = fs::symlink_metadata(ancestor)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            require(metadata.file_attributes() & 0x400 == 0, format!("reparse path refused: {}", ancestor.display()))?;
        }
        require(!metadata.file_type().is_symlink(), format!("symlink path refused: {}", ancestor.display()))?;
    }
    let metadata = fs::metadata(path)?;
    require(if directory { metadata.is_dir() } else { metadata.is_file() }, format!("unexpected path type: {}", path.display()))
}

fn hash_file(path: &Path) -> Result<String> {
    checked(path, false)?;
    Ok(sha256(&fs::read(path)?))
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    checked(path.parent().ok_or("output requires a parent")?, true)?;
    let mut stream = fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    stream.write_all(bytes)?;
    stream.sync_all()?;
    drop(stream);
    checked(path, false)?;
    require(fs::read(path)? == bytes, format!("output readback differs: {}", path.display()))
}

fn row(path: &Path) -> Result<String> {
    row_bytes(path, &fs::read(path)?)
}

fn row_bytes(path: &Path, bytes: &[u8]) -> Result<String> {
    Ok(format!("{{\"path\":{},\"bytes\":{},\"sha256\":{}}}", json_string(path_text(path)?), bytes.len(), json_string(&sha256(bytes))))
}

fn numbers<T: std::fmt::Display>(values: &[T]) -> String {
    values.iter().map(ToString::to_string).collect::<Vec<_>>().join(",")
}

fn requirement_words(value: Requirements) -> [u32; 12] {
    [value.abi_version, value.struct_size, value.state_bytes, value.state_align, value.parameter_count,
     value.input_count, value.output_count, value.max_frames, value.latency_frames, value.scratch_bytes,
     value.minimum_sample_rate, value.maximum_sample_rate]
}

fn source_files(source_root: &Path, report: &DependencyReport) -> Result<Vec<(String, Vec<u8>)>> {
    let provider = FilesystemProvider::new(source_root)?;
    report.units.iter().map(|unit| {
        checked(&source_root.join(&unit.id), false)?;
        let file = provider.read(&unit.id, unit.raw_bytes)?;
        require(file.canonical_id == unit.id && file.bytes.len() == unit.raw_bytes &&
            sha256(&file.bytes) == unit.raw_sha256, format!("source dependency changed: {}", unit.id))?;
        Ok((unit.id.clone(), file.bytes))
    }).collect()
}

fn source_resource(report: &DependencyReport, files: &[(String, Vec<u8>)], processor: Option<&str>) -> Result<Vec<u8>> {
    let mut modules = Vec::with_capacity(files.len());
    for (unit, (id, raw)) in report.units.iter().zip(files) {
        let imports: Vec<_> = unit.imports.iter().map(|edge| format!("{{\"alias\":{},\"target\":{}}}",
            json_string(&edge.alias), json_string(&edge.target_id))).collect();
        modules.push(format!("{{\"id\":{},\"compile_ordinal\":{},\"sha256\":{},\"imports\":[{}],\"source\":{}}}", json_string(id),
            unit.compile_ordinal, json_string(&unit.raw_sha256), imports.join(","), json_string(std::str::from_utf8(raw)?)));
    }
    let (version, selection) = match processor {
        Some(name) => (2, format!(",\"processor\":{}", json_string(name))),
        None => (1, String::new()),
    };
    let bytes = format!("{{\"schema\":\"musicalqlang.vp002-source-graph/{version}\",\"entry\":{}{selection},\"raw_graph_sha256\":{},\"modules\":[{}]}}\n",
        json_string(&report.root_id), json_string(&report.raw_graph_sha256), modules.join(",")).into_bytes();
    require(bytes.len() <= 1024 * 1024, "source graph sidecar exceeds the Model resource domain")?;
    Ok(bytes)
}

fn compilation(source_root: &Path, selection: &Selection<'_>) -> Result<SourceInput> {
    let entry = selection.entry();
    let source = source_root.join(entry);
    if selection.explicit_entry.is_some() { checked(&source, false)?; }
    if let SourcePin::Leaf(expected) = selection.source_pin {
        require(hash_file(&source)? == expected, format!("fixed {} source hash differs", selection.variant))?;
    }
    let provider = FilesystemProvider::new(source_root)?;
    let result = load_module(&provider, entry)?.compile(selection.selected_processor())?;
    result.validate_dependencies()?;
    let report = &result.dependencies;
    require(report.root_id == entry && report.entry_module_id == entry, "fixed source dependency shape differs")?;
    match selection.source_pin {
        SourcePin::Leaf(expected) => {
            require(report.units.len() == 1, "fixed source dependency shape differs")?;
            let unit = &report.units[0];
            require(unit.id == entry && unit.raw_sha256 == expected && unit.imports.is_empty(), "retained source dependency bytes differ")?;
        }
        SourcePin::Graph(expected) => require(report.raw_graph_sha256 == expected, "fixed memory source graph hash differs")?,
    }
    let program = &result.program;
    require(program.name == selection.processor && program.inputs.len() == 2 && program.outputs.len() == 2 && program.params.len() == selection.parameters.len() && program.completion.is_none(), "fixed Program geometry or selection differs")?;
    for (index, (stable, default, _)) in selection.parameters.iter().enumerate() {
        let info = program.param_info.get(&index).ok_or("missing fixed parameter metadata")?;
        require(info.id == Some(*stable) && info.range == Some((0.0, 1.0)) && !info.log && info.steps.is_none(), "fixed parameter ID/range/mapping differs")?;
        require(matches!(program.params[index].initial, Value::F32(value) if value.to_bits() == *default), "fixed parameter default differs")?;
    }
    let files = source_files(source_root, report)?;
    let graph_resource = matches!(selection.source_pin, SourcePin::Graph(_))
        .then(|| source_resource(report, &files, selection.selected_processor())).transpose()?;
    Ok(SourceInput { compilation: result, files, graph_resource })
}

fn produce(source_root: &Path, output: &Path, checker: &Path, producer_hash: &str, selection: &Selection<'_>, input: &SourceInput) -> Result<String> {
    let compilation = &input.compilation;
    let source_bytes = &input.files.iter().find(|(id, _)| id == selection.entry()).ok_or("missing retained entry source")?.1;
    let mut program = compilation.program.clone();
    program.eliminate_dead().map_err(std::io::Error::other)?;
    let variant = output.join(selection.variant);
    fs::create_dir(&variant)?;
    let build_root = variant.join("native-build");
    let artifacts = Llvm.with_rate_profile(PROFILE).with_event_extension(true)
        .build_requiring(&program, &build_root, selection.variant, 3, true, true)
        .map_err(std::io::Error::other)?;
    require(artifacts.event_extension && artifacts.lowering == "hoisted" && artifacts.fallback.is_empty(), "required hoisted event family fell back")?;
    let native = fs::read(artifacts.library.as_ref().ok_or("native DLL was not linked")?)?;
    let native_hash = sha256(&native);
    let native_leaf = format!("native-{native_hash}.dll");
    let llvm = fs::read(&artifacts.ir)?;
    let metadata_path = build_root.join(format!("{}.metadata.json", selection.variant));
    let audit_path = build_root.join(format!("{}.audit.json", selection.variant));
    let metadata = fs::read(&metadata_path)?;
    let audit = fs::read(&audit_path)?;
    let binding = rate_profile::binding(&program, PROFILE, &llvm).map_err(std::io::Error::other)?;
    let requirements = rate_profile::requirements_words(&program, PROFILE).map_err(std::io::Error::other)?;
    require(sha256(&requirements.into_iter().flat_map(u32::to_le_bytes).collect::<Vec<_>>()) == binding.requirements_sha256, "requirements digest differs from shared binding")?;
    let typed_ir = plugin_contract::ir_sha256(&program)?;
    let contract = ProfiledContract {
        common: Contract {
            purpose: "internal-conformance".into(),
            product_id: selection.product.map_or("musicalqlang.vp001.fixture", |value| value.id).into(),
            product_name: selection.product.map_or("MusicalQLang internal native effect fixture", |value| value.name).into(),
            vendor: selection.product.map_or("Internal conformance", |value| value.vendor).into(),
            product_version: if selection.product.is_some() { "0.2.0".into() } else { "0.0.0".into() },
            component_class: selection.product.map_or("51EF6E28B8B90B1489C27078144D84DC", |value| value.class).into(),
            object_model: "combined".into(), input_bus: "stereo".into(), output_bus: "stereo".into(),
            max_frames: 4096, minimum_sample_rate: PROFILE.minimum_hz(), maximum_sample_rate: PROFILE.maximum_hz(),
            backend: "language-llvm".into(), target: backend::TARGET.into(),
            source_graph_sha256: compilation.dependencies.raw_graph_sha256.clone(), ir_sha256: typed_ir.clone(),
            native_sha256: native_hash.clone(), metadata_sha256: sha256(&metadata),
            automation: "vst3-linear-normalized".into(), precision: "normalized-f64-native-nearest-even-f32".into(), state: "parameters-reset".into(),
            bindings: selection.parameters.iter().enumerate().map(|(index, (stable, _, text))| Binding { stable_id: *stable, native_index: index as u32, keel_id: (*text).into() }).collect(),
        },
        sample_rate_profile: PROFILE, llvm_ir_sha256: binding.llvm_ir_sha256.clone(), audit_sha256: sha256(&audit),
    };
    let contract_text = contract.encode();
    require(ProfiledContract::parse(&contract_text)? == contract, "profiled contract roundtrip differs")?;
    let static_report = plugin_contract::check_profiled(&contract, compilation, &native, &metadata, &llvm, &audit)?;
    require(static_report.binding == binding && static_report.common.event_extension, "static source/profile binding differs")?;
    let resources = variant.join("Resources"); fs::create_dir(&resources)?;
    let native_path = resources.join(&native_leaf); write_new(&native_path, &native)?;
    let llvm_leaf = format!("{}.ll", selection.variant);
    let metadata_leaf = format!("{}.metadata.json", selection.variant);
    let audit_leaf = format!("{}.audit.json", selection.variant);
    let contract_leaf = format!("{}.audplugin", selection.variant);
    let mut sidecars = vec![(selection.source_leaf.to_owned(), source_bytes.clone()), (llvm_leaf.clone(), llvm),
        (metadata_leaf.clone(), metadata), (audit_leaf.clone(), audit), (contract_leaf.clone(), contract_text.as_bytes().to_vec())];
    let checker_root = if let Some(graph) = &input.graph_resource {
        let staged = variant.join("Sources");
        fs::create_dir(&staged)?;
        for (id, raw) in &input.files {
            let target = staged.join(id);
            fs::create_dir_all(target.parent().ok_or("retained source requires a parent")?)?;
            write_new(&target, raw)?;
        }
        sidecars.push(("memory.sources.json".into(), graph.clone()));
        staged
    } else { resources.clone() };
    for (leaf, bytes) in &sidecars { write_new(&resources.join(leaf), bytes)?; }
    require(hash_file(checker)? == CHECKER_SHA256, "qualified checker changed before invocation")?;
    let contract_path = resources.join(contract_leaf);
    let mut check = Command::new(checker);
    check.arg("check").arg(&contract_path)
        .arg("--source").arg(checker_root.join(selection.entry())).arg("--source-root").arg(&checker_root);
    if let Some(processor) = selection.selected_processor() {
        check.arg("--processor").arg(processor);
    }
    let preflight = check
        .arg("--dll").arg(&native_path).arg("--metadata").arg(resources.join(metadata_leaf))
        .arg("--llvm-ir").arg(resources.join(llvm_leaf)).arg("--audit").arg(resources.join(audit_leaf))
        .arg("--json").current_dir(&variant).output()?;
    write_new(&variant.join("preflight.json"), &preflight.stdout)?;
    write_new(&variant.join("preflight.stderr.bin"), &preflight.stderr)?;
    require(hash_file(checker)? == CHECKER_SHA256, "qualified checker changed after invocation")?;
    require(preflight.status.success() && preflight.stderr.is_empty() && preflight.stdout == static_report.json().as_bytes(), format!("qualified v2 checker differs for {}: exit {:?}", selection.variant, preflight.status.code()))?;
    let prepared_state = {
        require(hash_file(&native_path)? == native_hash, "packaged DLL changed before native query")?;
        let module = unsafe { Module::load_with_rate_profile(&native_path, PROFILE) }.map_err(std::io::Error::other)?;
        require(module.rate_profile() == PROFILE && requirement_words(module.requirements()) == requirements, "actual native requirements differ from shared source/profile words")?;
        let events = module.event_requirements().ok_or("required event query absent")?;
        require(events.version == 1 && events.struct_size == backend::EVENT_REQUIREMENTS_BYTES && events.event_size == backend::EVENT_BYTES && events.event_align == 4 && events.capacity == backend::EVENT_CAPACITY, "actual native event query differs")?;
        let instance = module.instance(1000.0, 4096).map_err(std::io::Error::other)?;
        let words = instance.state_bits().to_vec();
        require(words.get(1) == Some(&4096) && words.get(2) == Some(&0x447a0000) && words.get(3) == Some(&binding.module_identity), "actual prepared rate/capacity/profile identity differs")?;
        for (index, (_, default, _)) in selection.parameters.iter().enumerate() {
            require(words.get(program.header_words() + program.states.len() + index) == Some(default), "actual prepared parameter default differs")?;
        }
        words
    };
    require(hash_file(&native_path)? == native_hash, "packaged native DLL changed after query/prepare")?;
    let parameter_rows: Vec<String> = static_report.common.parameters.iter().map(|parameter| format!("{{\"stable_id\":{},\"native_index\":{},\"keel_id\":{},\"name\":{},\"default_bits\":{},\"minimum_bits\":{},\"maximum_bits\":{}}}", parameter.stable_id, parameter.native_index, json_string(&parameter.keel_id), json_string(&program.params[parameter.native_index as usize].name), parameter.default_bits, parameter.minimum_bits, parameter.maximum_bits)).collect();
    let sidecar_rows = sidecars.iter().map(|(leaf, _)| row(&resources.join(leaf))).collect::<Result<Vec<_>>>()?;
    let binding_record = format!("{{\"schema\":\"musicalqlang.vp002-d-generated-admission/1\",\"variant\":{},\"source_graph_sha256\":{},\"ir_sha256\":{},\"native\":{},\"native_identity\":{},\"native_requirements_words\":[{}],\"event_mode\":1,\"profile_binding\":{},\"llvm_ir_sha256\":{},\"metadata_sha256\":{},\"audit_sha256\":{},\"contract_sha256\":{},\"parameters\":[{}],\"sidecars\":[{}],\"checker_sha256\":{},\"producer_sha256\":{},\"static_checker_adapter_admitted\":false,\"native_query_and_prepare_observed\":true,\"dsp_semantics_qualified\":false,\"model_or_vst3_qualified\":false,\"publisher_authenticated\":false}}\n",
        json_string(selection.variant), json_string(&contract.common.source_graph_sha256), json_string(&typed_ir), row(&native_path)?, binding.module_identity, numbers(&requirements), binding.json(), json_string(&contract.llvm_ir_sha256), json_string(&contract.common.metadata_sha256), json_string(&contract.audit_sha256), json_string(&sha256(contract_text.as_bytes())), parameter_rows.join(","), sidecar_rows.join(","), json_string(CHECKER_SHA256), json_string(producer_hash));
    write_new(&resources.join("binding.json"), binding_record.as_bytes())?;
    let mut embedded = sidecars;
    embedded.push(("binding.json".into(), binding_record.into_bytes()));
    require(embedded.iter().all(|(_, bytes)| !bytes.is_empty() && bytes.len() <= 1024 * 1024) && embedded.iter().map(|(_, bytes)| bytes.len()).sum::<usize>() <= 4 * 1024 * 1024, "resource sidecar domain exceeds unchanged Model admission")?;
    let mut header = String::from("#pragma once\n#include \"admission.hpp\"\n\nnamespace musicalqlang::vp002::generated {\n");
    for (index, (_, bytes)) in embedded.iter().enumerate() {
        header.push_str(&format!("inline constexpr std::array<std::uint8_t,{}> kResource{index} = {{{}}};\n", bytes.len(), numbers(bytes)));
    }
    header.push_str(&format!("inline constexpr std::array<ParameterAdmission,{}> kParameters = {{{{\n", selection.parameters.len()));
    for parameter in &static_report.common.parameters {
        header.push_str(&format!("{{{},{},keel::params::Id::of({}),{},{},{},{}}},\n", parameter.stable_id, parameter.native_index, json_string(&parameter.keel_id), json_string(&program.params[parameter.native_index as usize].name), parameter.default_bits, parameter.minimum_bits, parameter.maximum_bits));
    }
    header.push_str(&format!("}}}};\ninline constexpr std::array<ResourceAdmission,{}> kResources = {{{{\n", embedded.len()));
    for (index, (leaf, bytes)) in embedded.iter().enumerate() {
        require(fs::read(resources.join(leaf))? == *bytes, "embedded sidecar readback differs")?;
        header.push_str(&format!("{{{},kResource{index}}},\n", json_string(leaf)));
    }
    let digest_bytes = (0..32).map(|index| u8::from_str_radix(&native_hash[index * 2..index * 2 + 2], 16)).collect::<std::result::Result<Vec<_>, _>>()?;
    header.push_str(&format!("}}}};\ninline constexpr ProfiledNativeAdmission kAdmission = {{\n{{2,{},{},{},{},{{{}}},{},{},{{{}}},1,{},{},{},{},{},kParameters,kResources,{}}},\n1,{},{},{}\n}};\n}}\n",
        json_string(selection.variant), json_string(&format!("MusicalQLang VP002 Wide {} Fixture", selection.variant)), json_string(&format!("musicalqlang-vp002-{}-vst3-wide-v1", selection.variant)), json_string(&native_leaf), numbers(&digest_bytes), json_string(&native_hash), binding.module_identity, numbers(&requirements), json_string(&contract.common.source_graph_sha256), json_string(&typed_ir), json_string(&contract.common.metadata_sha256), json_string(&contract.audit_sha256), json_string(&sha256(contract_text.as_bytes())), selection.infinite_tail,
        json_string(&contract.llvm_ir_sha256), json_string(&binding.requirements_sha256), json_string(&binding.binding_sha256)));
    let header_path = variant.join("vp002_admission.hpp");
    write_new(&header_path, header.as_bytes())?;
    require(source_files(&checker_root, &compilation.dependencies)? == input.files, "packaged source snapshot changed before publication")?;
    require(source_files(source_root, &compilation.dependencies)? == input.files && hash_file(checker)? == CHECKER_SHA256, "source or checker changed before publication")?;
    let resource_rows = std::iter::once(row(&native_path)).chain(embedded.iter().map(|(leaf, _)| row(&resources.join(leaf)))).collect::<Result<Vec<_>>>()?;
    let build_rows = [&artifacts.ir, &artifacts.optimized_ir, &artifacts.assembly, &artifacts.object, artifacts.library.as_ref().unwrap(), &metadata_path, &audit_path, &build_root.join(format!("{}.commands.txt", selection.variant))].into_iter().map(|path| row(path)).collect::<Result<Vec<_>>>()?;
    let result = format!("{{\"schema\":\"musicalqlang.vp002-d-profiled-asset/1\",\"status\":\"BUILT_BOUND_QUERY_PREPARED_NOT_MODEL_QUALIFIED\",\"variant\":{},\"source\":{},\"source_graph_sha256\":{},\"ir_sha256\":{},\"profile_binding\":{},\"native_requirements_words\":[{}],\"prepared_state_words\":[{}],\"event_mode\":1,\"native_leaf\":{},\"native_sha256\":{},\"contract\":{},\"parameters\":[{}],\"header\":{},\"resource_directory\":{},\"resources\":[{}],\"native_build_directory\":{},\"build_files\":[{}],\"checker\":{},\"checker_exit\":0,\"preflight\":{},\"build_side_binding_verified\":true,\"native_query_and_prepare_observed\":true,\"dsp_semantics_qualified\":false,\"model_or_vst3_qualified\":false,\"daw_verified\":false,\"resource_or_usage_gate_enabled\":false}}\n",
        json_string(selection.variant), row_bytes(&source_root.join(selection.entry()), source_bytes)?, json_string(&contract.common.source_graph_sha256), json_string(&typed_ir), binding.json(), numbers(&requirements), numbers(&prepared_state), json_string(&native_leaf), json_string(&native_hash), row(&contract_path)?, parameter_rows.join(","), row(&header_path)?, json_string(path_text(&resources)?), resource_rows.join(","), json_string(path_text(&build_root)?), build_rows.join(","), row(checker)?, row(&variant.join("preflight.json"))?);
    write_new(&variant.join("producer-report.json"), result.as_bytes())?;
    Ok(result.trim_end().to_owned())
}

fn graph_hash(arg: &std::ffi::OsStr) -> Result<&str> {
    let hash = arg.to_str().ok_or("expected a lowercase source SHA-256")?;
    require(hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)), "expected a lowercase source SHA-256")?;
    Ok(hash)
}

fn run() -> Result<()> {
    require(cfg!(all(windows, target_arch = "x86_64")), "producer requires native Windows x64")?;
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (base, prefix, product) = match args.as_slice() {
        [base @ .., flag, prefix, id, name, vendor, class] if flag == "--memory-product" && base.len() == 9 => {
            let prefix = prefix.to_str().ok_or("expected a product parameter prefix")?;
            let stem = prefix.strip_suffix('.').ok_or("parameter prefix must end in a dot")?;
            let mut letters = stem.bytes();
            require(letters.next().is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) &&
                    letters.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                    "expected a canonical product parameter prefix")?;
            let product = Product {
                id: id.to_str().ok_or("expected a product id")?,
                name: name.to_str().ok_or("expected a product display name")?,
                vendor: vendor.to_str().ok_or("expected a product vendor")?,
                class: class.to_str().ok_or("expected a VST3 class id")?,
            };
            (base, Some(prefix), Some(product))
        }
        _ => (args.as_slice(), None, None),
    };
    let names = prefix.map(|prefix| (format!("{prefix}level"), format!("{prefix}feedback")));
    let product_parameters = names.as_ref().map(|(level, feedback)| [
        (1001, 0x3f000000, level.as_str()), (1002, 0, feedback.as_str()),
    ]);
    let custom = match base {
        [_, _, _] => None,
        [_, _, _, name, hash] if name == "--memory-source-sha256" || name == "--memory-graph-sha256" => {
            let hash = graph_hash(hash)?;
            let source_pin = if name == "--memory-source-sha256" { SourcePin::Leaf(hash) } else { SourcePin::Graph(hash) };
            Some([Selection { source_pin, ..SELECTIONS[1] }])
        }
        [_, _, _, entry_flag, entry, processor_flag, processor, graph_flag, hash]
            if entry_flag == "--memory-entry" && processor_flag == "--memory-processor" && graph_flag == "--memory-graph-sha256" =>
        {
            let entry = entry.to_str().ok_or("expected a canonical source entry")?;
            require(entry.len() <= 240 && entry.ends_with(".aud") && entry.is_ascii() && !entry.bytes().any(|b| {
                b.is_ascii_uppercase() || b < 0x20 || b == 0x7f || b"\\:*?\"<>|".contains(&b)
            }) && entry.split('/').all(|part| !part.is_empty() && !part.ends_with([' ', '.'])), "expected a canonical root-relative .aud entry")?;
            let processor = processor.to_str().ok_or("expected a processor identifier")?;
            let mut name = processor.bytes();
            require(name.next().is_some_and(|b| b.is_ascii_alphabetic() || b == b'_') && name.all(|b| b.is_ascii_alphanumeric() || b == b'_'), "expected a processor identifier")?;
            Some([Selection {
                explicit_entry: Some(entry), processor, source_pin: SourcePin::Graph(graph_hash(hash)?), product,
                parameters: product_parameters.as_ref().map_or(SELECTIONS[1].parameters, |list| list.as_slice()),
                ..SELECTIONS[1]
            }])
        }
        _ => return Err("usage: profile-asset-producer SOURCE_DIR FRESH_OUTPUT_DIR QUALIFIED_AUDIOPLUGIN_EXE [--memory-source-sha256 HEX | [--memory-entry ID --memory-processor NAME] --memory-graph-sha256 HEX [--memory-product PREFIX ID NAME VENDOR CLASS]]".into()),
    };
    let selections = custom.as_ref().map_or(SELECTIONS.as_slice(), |value| value.as_slice());
    let source = PathBuf::from(&args[0]); let output = PathBuf::from(&args[1]); let checker = PathBuf::from(&args[2]);
    checked(&source, true)?; checked(&checker, false)?;
    require(output.is_absolute() && !output.exists(), "output must be an absolute fresh nonexistent directory")?;
    let parent = output.parent().ok_or("output requires parent")?; checked(parent, true)?;
    let canonical_output = fs::canonicalize(parent)?.join(output.file_name().ok_or("output requires leaf")?);
    let canonical_source = fs::canonicalize(&source)?;
    require(!path_text(&canonical_output)?.to_lowercase().starts_with(&(path_text(&canonical_source)?.to_lowercase() + "\\")) && canonical_output != canonical_source, "output must be outside source directory")?;
    require(hash_file(&checker)? == CHECKER_SHA256, "qualified v2 checker identity differs")?;
    let inputs = selections.iter().map(|selected| compilation(&source, selected)).collect::<Result<Vec<_>>>()?;
    let producer = std::env::current_exe()?; let producer_hash = hash_file(&producer)?;
    fs::create_dir(&output)?;
    let mut records = Vec::new();
    for (selection, input) in selections.iter().zip(&inputs) {
        records.push(produce(&source, &output, &checker, &producer_hash, selection, input)?);
    }
    for input in &inputs {
        require(source_files(&source, &input.compilation.dependencies)? == input.files, "fixed source changed at final publication")?;
    }
    require(hash_file(&checker)? == CHECKER_SHA256 && hash_file(&producer)? == producer_hash, "checker or producer changed at final publication")?;
    let report = format!("{{\"schema\":\"musicalqlang.vp002-d-profiled-assets/1\",\"status\":\"BUILT_BOUND_QUERY_PREPARED_NOT_MODEL_QUALIFIED\",\"producer\":{},\"checker\":{},\"variants\":[{}],\"native_sets\":{},\"build_side_binding_verified\":true,\"native_query_and_prepare_observed\":true,\"dsp_semantics_qualified\":false,\"model_or_vst3_qualified\":false,\"daw_verified\":false,\"resource_or_usage_gate_enabled\":false}}\n", row(&producer)?, row(&checker)?, records.join(","), selections.len());
    write_new(&output.join("producer-report.json"), report.as_bytes())?;
    print!("{report}");
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("profile asset producer failed: {error}");
        std::process::exit(1);
    }
}
