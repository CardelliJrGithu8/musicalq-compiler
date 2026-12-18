use crate::{parameter_map::ParameterMap, preset_store::parameter_ids};
use musicalqlang::{
    backend::{self, json_string, MAX_FRAMES, TARGET},
    ir::{Program, Value},
    source_modules::ModuleCompilation,
    table_resource::sha256,
};
use std::{collections::BTreeMap, fmt};

pub const MAX_BYTES: usize = 65_536;
pub const MAX_LINE_BYTES: usize = 512;
pub const MAX_BINDINGS: usize = 1023;
pub const MAX_IMAGE_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_METADATA_BYTES: usize = 1024 * 1024;
pub const BYPASS_ID: &str = "keel.bypass";
pub const VST3_ID_MODULUS: u32 = 0x7F00_0000;
pub const SCHEMA: &str = "musicalqlang.plugin-contract/1";

const KEYS: [&str; 20] = [
    "purpose",
    "product-id",
    "product-name",
    "vendor",
    "product-version",
    "component-class",
    "object-model",
    "input-bus",
    "output-bus",
    "max-frames",
    "sample-rates",
    "backend",
    "target",
    "source-graph-sha256",
    "ir-sha256",
    "native-sha256",
    "metadata-sha256",
    "automation",
    "precision",
    "state",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub code: &'static str,
    pub stage: &'static str,
    pub message: String,
    pub line: Option<usize>,
}

impl Error {
    pub fn new(code: &'static str, stage: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            stage,
            message: message.into(),
            line: None,
        }
    }

    fn at(mut self, line: usize) -> Self {
        self.line = Some(line);
        self
    }

    pub fn json(&self) -> String {
        format!(
            "{{\"schema\":\"{SCHEMA}\",\"status\":\"error\",\"diagnostics\":[{{\"code\":{},\"stage\":{},\"message\":{},\"line\":{}}}],{},\"truncated\":false}}\n",
            json_string(self.code), json_string(self.stage), json_string(&self.message),
            self.line.map(|line| line.to_string()).unwrap_or_else(|| "null".into()), claims(),
        )
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(line) = self.line {
            write!(
                formatter,
                "{} [{}] line {line}: {}",
                self.code, self.stage, self.message
            )
        } else {
            write!(
                formatter,
                "{} [{}]: {}",
                self.code, self.stage, self.message
            )
        }
    }
}

impl std::error::Error for Error {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub stable_id: u32,
    pub native_index: u32,
    pub keel_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contract {
    pub purpose: String,
    pub product_id: String,
    pub product_name: String,
    pub vendor: String,
    pub product_version: String,
    pub component_class: String,
    pub object_model: String,
    pub input_bus: String,
    pub output_bus: String,
    pub max_frames: u32,
    pub minimum_sample_rate: u32,
    pub maximum_sample_rate: u32,
    pub backend: String,
    pub target: String,
    pub source_graph_sha256: String,
    pub ir_sha256: String,
    pub native_sha256: String,
    pub metadata_sha256: String,
    pub automation: String,
    pub precision: String,
    pub state: String,
    pub bindings: Vec<Binding>,
}

fn format_error(message: impl Into<String>) -> Error {
    Error::new("VP001_FORMAT", "contract", message)
}

fn decimal(text: &str, maximum: u32) -> Result<u32, Error> {
    let value = text
        .parse::<u32>()
        .map_err(|_| format_error("expected canonical unsigned decimal"))?;
    if value > maximum || value.to_string() != text {
        return Err(format_error(format!(
            "expected canonical unsigned decimal in 0..{maximum}"
        )));
    }
    Ok(value)
}

fn identifier(text: &str, maximum: usize) -> bool {
    !text.is_empty()
        && text.len() <= maximum
        && text.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
}

fn digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub fn fnv1a32(text: &str) -> u32 {
    text.bytes().fold(2_166_136_261, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    })
}

pub fn vst3_id(text: &str) -> u32 {
    fnv1a32(text) % VST3_ID_MODULUS
}

pub fn check_bindings(bindings: &[Binding]) -> Result<(), Error> {
    if bindings.len() > MAX_BINDINGS {
        return Err(Error::new("VP001_PARAMETER_CAPACITY", "bindings", "at most 1023 mapped parameters are supported; canonical automatic bypass occupies the 1024th slot"));
    }
    let mut stable = BTreeMap::new();
    let mut indices = BTreeMap::new();
    let mut text = BTreeMap::from([(BYPASS_ID, usize::MAX)]);
    let mut raw = BTreeMap::from([(fnv1a32(BYPASS_ID), BYPASS_ID)]);
    let mut folded = BTreeMap::from([(vst3_id(BYPASS_ID), BYPASS_ID)]);
    for (ordinal, binding) in bindings.iter().enumerate() {
        if binding.stable_id > i32::MAX as u32
            || binding.native_index >= 1024
            || !identifier(&binding.keel_id, 64)
        {
            return Err(Error::new("VP001_BINDING", "bindings", "binding requires stable ID 0..2147483647, native index 0..1023 and 1..64 non-whitespace printable ASCII ID bytes"));
        }
        if stable.insert(binding.stable_id, ordinal).is_some()
            || indices.insert(binding.native_index, ordinal).is_some()
            || text.insert(&binding.keel_id, ordinal).is_some()
        {
            return Err(Error::new("VP001_DUPLICATE_BINDING", "bindings", "stable IDs, native indices and KEEL text IDs must each be unique, including canonical automatic bypass"));
        }
        if let Some(other) = raw.insert(fnv1a32(&binding.keel_id), &binding.keel_id) {
            return Err(Error::new(
                "VP001_RAW_ID_COLLISION",
                "bindings",
                format!(
                    "raw FNV-1a32 collision between '{}' and '{}'",
                    other, binding.keel_id
                ),
            ));
        }
        if let Some(other) = folded.insert(vst3_id(&binding.keel_id), &binding.keel_id) {
            return Err(Error::new(
                "VP001_VST3_ID_COLLISION",
                "bindings",
                format!(
                    "folded VST3 ID collision between '{}' and '{}'",
                    other, binding.keel_id
                ),
            ));
        }
    }
    Ok(())
}

impl Contract {
    pub fn parse(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_BYTES {
            return Err(format_error("contract exceeds 65536 bytes"));
        }
        if text
            .chars()
            .any(|character| character.is_control() && character != '\r' && character != '\n')
        {
            return Err(format_error(
                "contract contains a forbidden control character",
            ));
        }
        for (index, byte) in text.bytes().enumerate() {
            if byte == b'\r' && text.as_bytes().get(index + 1) != Some(&b'\n') {
                return Err(format_error("bare carriage return is forbidden"));
            }
        }
        let mut lines: Vec<&str> = text
            .split('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .collect();
        if lines.last() == Some(&"") {
            lines.pop();
        }
        if lines.len() > KEYS.len() + 1 + MAX_BINDINGS {
            return Err(Error::new(
                "VP001_PARAMETER_CAPACITY",
                "contract",
                "contract exceeds its header and mapped-parameter line domain",
            ));
        }
        for (index, line) in lines.iter().enumerate() {
            if line.is_empty() || line.len() > MAX_LINE_BYTES {
                return Err(
                    format_error("empty or oversized line; maximum 512 bytes per line")
                        .at(index + 1),
                );
            }
        }
        if lines.first() != Some(&"musicalq-plugin 1") {
            return Err(format_error("expected musicalq-plugin 1").at(1));
        }
        if lines.len() < KEYS.len() + 1 {
            return Err(format_error("contract header is incomplete"));
        }
        let mut values = Vec::new();
        for (index, expected) in KEYS.iter().enumerate() {
            let line = lines[index + 1];
            let (key, value) = line
                .split_once(' ')
                .ok_or_else(|| format_error(format!("expected {expected} VALUE")).at(index + 2))?;
            if key != *expected || value.is_empty() || value.trim() != value {
                return Err(
                    format_error(format!("expected ordered unique field {expected}")).at(index + 2),
                );
            }
            values.push(value);
        }
        let rates: Vec<&str> = values[10].split(' ').collect();
        if rates.len() != 2 {
            return Err(format_error("sample-rates requires MINIMUM MAXIMUM").at(12));
        }
        let mut bindings = Vec::new();
        for (offset, line) in lines[KEYS.len() + 1..].iter().enumerate() {
            let fields: Vec<&str> = line.split(' ').collect();
            if fields.len() != 4 || fields[0] != "param" {
                return Err(
                    format_error("expected param STABLE_ID NATIVE_INDEX KEEL_TEXT")
                        .at(KEYS.len() + 2 + offset),
                );
            }
            bindings.push(Binding {
                stable_id: decimal(fields[1], i32::MAX as u32)?,
                native_index: decimal(fields[2], 1023)?,
                keel_id: fields[3].into(),
            });
        }
        let contract = Self {
            purpose: values[0].into(),
            product_id: values[1].into(),
            product_name: values[2].into(),
            vendor: values[3].into(),
            product_version: values[4].into(),
            component_class: values[5].into(),
            object_model: values[6].into(),
            input_bus: values[7].into(),
            output_bus: values[8].into(),
            max_frames: decimal(values[9], u32::MAX)?,
            minimum_sample_rate: decimal(rates[0], u32::MAX)?,
            maximum_sample_rate: decimal(rates[1], u32::MAX)?,
            backend: values[11].into(),
            target: values[12].into(),
            source_graph_sha256: values[13].into(),
            ir_sha256: values[14].into(),
            native_sha256: values[15].into(),
            metadata_sha256: values[16].into(),
            automation: values[17].into(),
            precision: values[18].into(),
            state: values[19].into(),
            bindings,
        };
        contract.validate()?;
        Ok(contract)
    }

    pub fn validate(&self) -> Result<(), Error> {
        let unsupported = |message: &str| Error::new("VP001_UNSUPPORTED", "contract", message);
        if self.purpose != "internal-conformance" || self.object_model != "combined" {
            return Err(unsupported("only internal-conformance purpose and combined component/controller object model are supported"));
        }
        if !identifier(&self.product_id, 128)
            || !self.product_id.contains('.')
            || !identifier(&self.product_version, 32)
            || self.product_name.is_empty()
            || self.product_name.len() > 128
            || self.vendor.is_empty()
            || self.vendor.len() > 128
            || self
                .product_name
                .chars()
                .chain(self.vendor.chars())
                .any(char::is_control)
            || self.product_name.trim() != self.product_name
            || self.vendor.trim() != self.vendor
        {
            return Err(format_error("product ID/version require bounded printable ASCII identifiers; product name/vendor require 1..128 UTF-8 bytes"));
        }
        if self.component_class.len() != 32
            || !self
                .component_class
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'A'..=b'F').contains(&byte))
            || self.component_class.bytes().all(|byte| byte == b'0')
        {
            return Err(format_error(
                "component-class requires 32 uppercase hexadecimal digits and must be nonzero",
            ));
        }
        if !matches!(self.input_bus.as_str(), "none" | "mono" | "stereo")
            || !matches!(self.output_bus.as_str(), "mono" | "stereo")
        {
            return Err(unsupported("only one main mono/stereo output bus and optional main mono/stereo input bus are supported"));
        }
        if self.max_frames != MAX_FRAMES
            || self.minimum_sample_rate != 8000
            || self.maximum_sample_rate != 192000
        {
            return Err(unsupported(
                "native limits must be max-frames 4096 and sample-rates 8000 192000",
            ));
        }
        if self.backend != "language-llvm" || self.target != TARGET {
            return Err(unsupported("this preflight supports only language-llvm and x86_64-pc-windows-msvc; other backends require their owning contract intake"));
        }
        for hash in [
            &self.source_graph_sha256,
            &self.ir_sha256,
            &self.native_sha256,
            &self.metadata_sha256,
        ] {
            if !digest(hash) {
                return Err(format_error(
                    "SHA-256 fields require exactly 64 lowercase hexadecimal digits",
                ));
            }
        }
        if self.automation != "vst3-linear-normalized"
            || self.precision != "normalized-f64-native-nearest-even-f32"
            || !matches!(
                self.state.as_str(),
                "parameters-reset" | "prepared-owner-snapshot"
            )
        {
            return Err(unsupported("declare general VST3 linear normalized automation, normalized-f64-native-nearest-even-f32 precision, and parameters-reset or prepared-owner-snapshot state policy"));
        }
        check_bindings(&self.bindings)
    }

    pub fn encode(&self) -> String {
        let mut text = format!(
            "musicalq-plugin 1\npurpose {}\nproduct-id {}\nproduct-name {}\nvendor {}\nproduct-version {}\ncomponent-class {}\nobject-model {}\ninput-bus {}\noutput-bus {}\nmax-frames {}\nsample-rates {} {}\nbackend {}\ntarget {}\nsource-graph-sha256 {}\nir-sha256 {}\nnative-sha256 {}\nmetadata-sha256 {}\nautomation {}\nprecision {}\nstate {}\n",
            self.purpose, self.product_id, self.product_name, self.vendor, self.product_version,
            self.component_class, self.object_model, self.input_bus, self.output_bus, self.max_frames,
            self.minimum_sample_rate, self.maximum_sample_rate, self.backend, self.target,
            self.source_graph_sha256, self.ir_sha256, self.native_sha256, self.metadata_sha256,
            self.automation, self.precision, self.state,
        );
        for binding in &self.bindings {
            text.push_str(&format!(
                "param {} {} {}\n",
                binding.stable_id, binding.native_index, binding.keel_id
            ));
        }
        text
    }
}

#[derive(Clone, Debug)]
pub struct ParameterBinding {
    pub stable_id: u32,
    pub native_index: u32,
    pub keel_id: String,
    pub fnv1a32: u32,
    pub vst3_id: u32,
    pub default_bits: u32,
    pub minimum_bits: u32,
    pub maximum_bits: u32,
    pub normalized_default_bits: u64,
    pub taper: &'static str,
    pub steps: Option<u32>,
}

pub fn validate_program(
    contract: &Contract,
    program: &Program,
) -> Result<Vec<ParameterBinding>, Error> {
    let fail = |message: String| Error::new("VP001_SOURCE_BINDING", "bindings", message);
    contract.validate()?;
    program
        .verify()
        .map_err(|_| fail("source Program verification failed".into()))?;
    backend::admit_native(program)
        .map_err(|_| fail("selected source shape cannot use the ordinary native ABI".into()))?;
    if program.completion.is_some() {
        return Err(fail("completion exports require their separately admitted owner and are unsupported by VP001".into()));
    }
    let input_count = match contract.input_bus.as_str() {
        "none" => 0,
        "mono" => 1,
        "stereo" => 2,
        _ => usize::MAX,
    };
    let output_count = match contract.output_bus.as_str() {
        "mono" => 1,
        "stereo" => 2,
        _ => usize::MAX,
    };
    if program.inputs.len() != input_count || program.outputs.len() != output_count {
        return Err(Error::new(
            "VP001_BUS_MISMATCH",
            "bindings",
            "main bus channel counts do not match the selected source's ordered native ports",
        ));
    }
    if program.params.len() != contract.bindings.len() {
        return Err(fail(
            "every source parameter must have exactly one explicit contract mapping".into(),
        ));
    }
    check_bindings(&contract.bindings)?;
    if program.params.is_empty() {
        return Ok(Vec::new());
    }
    let ids = parameter_ids(program).map_err(|_| {
        fail(
            "every parameter requires an explicit unique stable numeric ID in 0..2147483647".into(),
        )
    })?;
    let mapping = ParameterMap::new(program)
        .map_err(|_| fail("cannot prepare canonical offline parameter mapping".into()))?;
    let mut result = Vec::new();
    for binding in &contract.bindings {
        if ids.get(&binding.stable_id) != Some(&binding.native_index) {
            return Err(fail(format!(
                "stable ID {} does not select declared native index {}",
                binding.stable_id, binding.native_index
            )));
        }
        let index = binding.native_index as usize;
        let info = &program.param_info[&index];
        let (low, high) = info.range.ok_or_else(|| {
            Error::new(
                "VP001_PARAMETER_RANGE",
                "bindings",
                format!(
                    "stable ID {} needs an explicit range for normalized host mapping",
                    binding.stable_id
                ),
            )
        })?;
        let Value::F32(default) = program.params[index].initial else {
            return Err(fail(
                "host parameter mapping requires F32 source parameters".into(),
            ));
        };
        let default_mapping = mapping
            .from_plain(binding.stable_id, default)
            .map_err(|_| {
                Error::new(
                    "VP001_PARAMETER_RANGE",
                    "bindings",
                    format!(
                        "stable ID {} default cannot use its declared normalized mapping",
                        binding.stable_id
                    ),
                )
            })?;
        result.push(ParameterBinding {
            stable_id: binding.stable_id,
            native_index: binding.native_index,
            keel_id: binding.keel_id.clone(),
            fnv1a32: fnv1a32(&binding.keel_id),
            vst3_id: vst3_id(&binding.keel_id),
            default_bits: default.to_bits(),
            minimum_bits: low.to_bits(),
            maximum_bits: high.to_bits(),
            normalized_default_bits: default_mapping.normalized.to_bits(),
            taper: if info.log { "log" } else { "linear" },
            steps: info.steps,
        });
    }
    Ok(result)
}

pub fn ir_sha256(program: &Program) -> Result<String, Error> {
    let mut optimized = program.clone();
    optimized
        .eliminate_dead()
        .map_err(|_| Error::new("VP001_IR", "source", "source DCE/verification failed"))?;
    Ok(sha256(optimized.dump().as_bytes()))
}

fn claims() -> &'static str {
    "\"adapter_admitted\":false,\"native_build_verified\":false,\"native_execution_verified\":false,\"backend_identity_verified\":false,\"source_native_semantic_equivalence_verified\":false,\"canonical_keel_compatibility_verified\":false,\"registry_class_agreement_verified\":false,\"registered_product\":false,\"vst3_verified\":false,\"device_or_daw_verified\":false"
}

#[derive(Clone, Debug)]
pub struct Report {
    pub contract: Contract,
    pub processor: String,
    pub exports: Vec<String>,
    pub event_extension: bool,
    pub parameters: Vec<ParameterBinding>,
}

impl Report {
    pub fn json(&self) -> String {
        let parameters = self.parameters.iter().map(|parameter| format!(
            "{{\"stable_id\":{},\"native_index\":{},\"keel_id\":{},\"fnv1a32\":{},\"vst3_id\":{},\"default_f32_bits\":{},\"minimum_f32_bits\":{},\"maximum_f32_bits\":{},\"normalized_default_f64_bits\":{},\"taper\":{},\"steps\":{}}}",
            parameter.stable_id, parameter.native_index, json_string(&parameter.keel_id), parameter.fnv1a32, parameter.vst3_id,
            parameter.default_bits, parameter.minimum_bits, parameter.maximum_bits, json_string(&format!("{:016x}", parameter.normalized_default_bits)),
            json_string(parameter.taper), parameter.steps.map(|steps| steps.to_string()).unwrap_or_else(|| "null".into()),
        )).collect::<Vec<_>>().join(",");
        let exports = self
            .exports
            .iter()
            .map(|name| json_string(name))
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "{{\"schema\":\"{SCHEMA}\",\"status\":\"ok\",\"purpose\":\"internal-conformance\",\"product_id\":{},\"product_name\":{},\"vendor\":{},\"product_version\":{},\"declared_component_class\":{},\"object_model\":\"combined\",\"processor\":{},\"backend\":{},\"target\":{},\"input_bus\":{},\"output_bus\":{},\"max_frames\":{},\"minimum_sample_rate\":{},\"maximum_sample_rate\":{},\"source_graph_sha256\":{},\"ir_sha256\":{},\"native_sha256\":{},\"metadata_sha256\":{},\"static_pe_exports_verified\":true,\"metadata_hash_verified\":true,\"metadata_semantics_verified\":false,\"event_extension\":{},\"exports\":[{exports}],\"parameters\":[{parameters}],\"automatic_bypass\":{{\"keel_id\":{},\"fnv1a32\":{},\"vst3_id\":{},\"included_in_parameter_capacity\":true}},\"requested_policies\":{{\"automation\":{},\"precision\":{},\"state\":{}}},\"canonical_gaps\":[\"General VST3 linear curves and prior-block carry are not admitted by this point-target fixture.\",\"Canonical KEEL normalized-double narrowing and caller rounding are not proven equivalent to the declared precision requirement.\",\"The state policy needs serialized native ownership and an explicit control/audio handoff.\",\"Declared class identity needs canonical registry agreement before product admission.\"],{},\"diagnostics\":[],\"truncated\":false}}\n",
            json_string(&self.contract.product_id), json_string(&self.contract.product_name), json_string(&self.contract.vendor),
            json_string(&self.contract.product_version), json_string(&self.contract.component_class), json_string(&self.processor),
            json_string(&self.contract.backend), json_string(&self.contract.target), json_string(&self.contract.input_bus), json_string(&self.contract.output_bus),
            self.contract.max_frames, self.contract.minimum_sample_rate, self.contract.maximum_sample_rate,
            json_string(&self.contract.source_graph_sha256), json_string(&self.contract.ir_sha256), json_string(&self.contract.native_sha256), json_string(&self.contract.metadata_sha256),
            self.event_extension, json_string(BYPASS_ID), fnv1a32(BYPASS_ID), vst3_id(BYPASS_ID),
            json_string(&self.contract.automation), json_string(&self.contract.precision), json_string(&self.contract.state), claims(),
        )
    }

    pub fn text(&self) -> String {
        format!(
            "VP001 internal conformance contract checks passed: {} ({})\nProcessor: {}; backend: {}; target: {}\nMain buses: {} -> {}; {} mapped parameters plus canonical automatic bypass\nExact source graph, post-DCE IR, DLL and metadata hashes match; static PE export inventory matches.\nAutomation, precision and state policies are requirements; canonical KEEL gaps remain open.\nAdapter admission, native execution, source/native semantic equivalence, registered identity, VST3 and DAW qualification remain unverified.\n",
            self.contract.product_name, self.contract.product_id, self.processor, self.contract.backend, self.contract.target,
            self.contract.input_bus, self.contract.output_bus, self.parameters.len(),
        )
    }
}

pub fn check(
    contract: &Contract,
    compilation: &ModuleCompilation,
    image_bytes: &[u8],
    metadata_bytes: &[u8],
) -> Result<Report, Error> {
    Contract::parse(&contract.encode())?;
    compilation.validate_dependencies().map_err(|_| {
        Error::new(
            "VP001_SOURCE_GRAPH",
            "source",
            "source dependency report does not match retained source snapshots",
        )
    })?;
    if contract.source_graph_sha256 != compilation.dependencies.raw_graph_sha256 {
        return Err(Error::new(
            "VP001_SOURCE_GRAPH",
            "source",
            "raw source graph SHA-256 does not match the contract",
        ));
    }
    if contract.ir_sha256 != ir_sha256(&compilation.program)? {
        return Err(Error::new(
            "VP001_IR_HASH",
            "source",
            "post-DCE typed IR SHA-256 does not match the contract",
        ));
    }
    let parameters = validate_program(contract, &compilation.program)?;
    if image_bytes.len() > MAX_IMAGE_BYTES || metadata_bytes.len() > MAX_METADATA_BYTES {
        return Err(Error::new(
            "VP001_ARTIFACT_DOMAIN",
            "artifacts",
            "native image or metadata exceeds the contract reader's artifact domain",
        ));
    }
    if contract.native_sha256 != sha256(image_bytes) {
        return Err(Error::new(
            "VP001_NATIVE_HASH",
            "artifacts",
            "exact native DLL SHA-256 does not match the contract",
        ));
    }
    if contract.metadata_sha256 != sha256(metadata_bytes) {
        return Err(Error::new(
            "VP001_METADATA_HASH",
            "artifacts",
            "exact metadata SHA-256 does not match the contract",
        ));
    }
    let invalid_pe = |message: String| Error::new("VP001_PE", "artifacts", message);
    let pe = image_bytes
        .get(0x3c..0x40)
        .map(|bytes| u32::from_le_bytes(bytes.try_into().unwrap()) as usize)
        .ok_or_else(|| invalid_pe("truncated PE image".into()))?;
    if pe > image_bytes.len().saturating_sub(26) {
        return Err(invalid_pe("truncated PE header".into()));
    }
    let machine = pe.checked_add(4).and_then(|at| image_bytes.get(at..at + 2));
    let flags = pe
        .checked_add(22)
        .and_then(|at| image_bytes.get(at..at + 2));
    if machine != Some(&[0x64, 0x86][..])
        || flags.is_none_or(|flags| u16::from_le_bytes(flags.try_into().unwrap()) & 0x2000 == 0)
    {
        return Err(invalid_pe("native artifact must be an x64 PE DLL".into()));
    }
    let mut exports = backend::image_export_names(image_bytes)
        .map_err(|_| invalid_pe("native PE export table is malformed".into()))?;
    let events = exports.iter().any(|name| name == "aud_query_events");
    let mut expected: Vec<String> = backend::export_names(&compilation.program, events)
        .iter()
        .map(|name| (*name).into())
        .collect();
    exports.sort();
    expected.sort();
    if exports != expected {
        return Err(Error::new("VP001_EXPORTS", "artifacts", "native export inventory does not exactly match the selected source shape and ordinary event family"));
    }
    Ok(Report {
        contract: contract.clone(),
        processor: compilation.program.name.clone(),
        exports,
        event_extension: events,
        parameters,
    })
}

pub const PROFILED_SCHEMA: &str = "musicalqlang.plugin-contract/2";
pub const MAX_LLVM_IR_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_AUDIT_BYTES: usize = 1024 * 1024;

const PROFILED_KEYS: [&str; 23] = [
    "purpose", "product-id", "product-name", "vendor", "product-version", "component-class",
    "object-model", "input-bus", "output-bus", "max-frames", "sample-rates",
    "sample-rate-profile", "backend", "target", "source-graph-sha256", "ir-sha256",
    "llvm-ir-sha256", "native-sha256", "metadata-sha256", "audit-sha256", "automation",
    "precision", "state",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfiledContract {
    pub common: Contract,
    pub sample_rate_profile: musicalqlang::rate_profile::NativeRateProfile,
    pub llvm_ir_sha256: String,
    pub audit_sha256: String,
}

fn profiled_format(message: impl Into<String>) -> Error {
    Error::new("VP002D_FORMAT", "contract", message)
}

impl ProfiledContract {
    pub fn parse(text: &str) -> Result<Self, Error> {
        if text.len() > MAX_BYTES {
            return Err(profiled_format("contract exceeds 65536 bytes"));
        }
        if text.chars().any(|value| value.is_control() && value != '\r' && value != '\n') {
            return Err(profiled_format("contract contains a forbidden control character"));
        }
        for (at, byte) in text.bytes().enumerate() {
            if byte == b'\r' && text.as_bytes().get(at + 1) != Some(&b'\n') {
                return Err(profiled_format("bare carriage return is forbidden"));
            }
        }
        let mut lines: Vec<&str> = text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
        if lines.last() == Some(&"") { lines.pop(); }
        if lines.len() > PROFILED_KEYS.len() + 1 + MAX_BINDINGS {
            return Err(Error::new("VP002D_PARAMETER_CAPACITY", "contract", "contract exceeds its header and mapped-parameter line domain"));
        }
        for (at, line) in lines.iter().enumerate() {
            if line.is_empty() || line.len() > MAX_LINE_BYTES {
                return Err(profiled_format("empty or oversized line; maximum 512 bytes per line").at(at + 1));
            }
        }
        if lines.first() != Some(&"musicalq-plugin 2") {
            return Err(profiled_format("expected musicalq-plugin 2").at(1));
        }
        if lines.len() < PROFILED_KEYS.len() + 1 {
            return Err(profiled_format("contract header is incomplete"));
        }
        let mut values = Vec::new();
        for (at, key) in PROFILED_KEYS.iter().enumerate() {
            let (actual, value) = lines[at + 1].split_once(' ').ok_or_else(|| profiled_format(format!("expected {key} VALUE")).at(at + 2))?;
            if actual != *key || value.is_empty() || value.trim() != value {
                return Err(profiled_format(format!("expected ordered unique field {key}")).at(at + 2));
            }
            values.push(value);
        }
        let profile = musicalqlang::rate_profile::NativeRateProfile::from_id(values[11])
            .filter(|profile| *profile == musicalqlang::rate_profile::NativeRateProfile::Vst3WideV1)
            .ok_or_else(|| Error::new("VP002D_PROFILE", "contract", "version 2 requires explicit sample-rate-profile vst3-wide-v1").at(13))?;
        let rates: Vec<&str> = values[10].split(' ').collect();
        if rates.len() != 2 {
            return Err(profiled_format("sample-rates requires MINIMUM MAXIMUM").at(12));
        }
        let minimum = decimal(rates[0], u32::MAX).map_err(|error| profiled_format(error.message).at(12))?;
        let maximum = decimal(rates[1], u32::MAX).map_err(|error| profiled_format(error.message).at(12))?;
        let mut legacy = String::from("musicalq-plugin 1\n");
        for (at, key) in PROFILED_KEYS.iter().enumerate() {
            if [11, 16, 19].contains(&at) { continue; }
            legacy.push_str(key);
            legacy.push(' ');
            legacy.push_str(if at == 10 { "8000 192000" } else { values[at] });
            legacy.push('\n');
        }
        for line in &lines[PROFILED_KEYS.len() + 1..] {
            legacy.push_str(line);
            legacy.push('\n');
        }
        let mut common = Contract::parse(&legacy).map_err(|mut error| {
            if let Some(line) = error.line {
                error.line = Some(line + usize::from(line >= 13) + usize::from(line >= 17) + usize::from(line >= 19));
            }
            error
        })?;
        common.minimum_sample_rate = minimum;
        common.maximum_sample_rate = maximum;
        let contract = Self { common, sample_rate_profile: profile, llvm_ir_sha256: values[16].into(), audit_sha256: values[19].into() };
        contract.validate()?;
        Ok(contract)
    }

    fn legacy_projection(&self) -> Contract {
        let mut result = self.common.clone();
        result.minimum_sample_rate = 8000;
        result.maximum_sample_rate = 192000;
        result
    }

    pub fn validate(&self) -> Result<(), Error> {
        use musicalqlang::rate_profile::NativeRateProfile;
        if self.sample_rate_profile != NativeRateProfile::Vst3WideV1
            || self.common.minimum_sample_rate != self.sample_rate_profile.minimum_hz()
            || self.common.maximum_sample_rate != self.sample_rate_profile.maximum_hz()
        {
            return Err(Error::new("VP002D_PROFILE", "contract", "version 2 requires vst3-wide-v1 and its exact sample-rates 1000 1280000"));
        }
        if !digest(&self.llvm_ir_sha256) || !digest(&self.audit_sha256) {
            return Err(profiled_format("LLVM IR and audit SHA-256 require exactly 64 lowercase hexadecimal digits"));
        }
        self.legacy_projection().validate()
    }

    pub fn encode(&self) -> String {
        self.common.encode()
            .replacen("musicalq-plugin 1\n", "musicalq-plugin 2\n", 1)
            .replacen("\nbackend ", &format!("\nsample-rate-profile {}\nbackend ", self.sample_rate_profile.id()), 1)
            .replacen("\nnative-sha256 ", &format!("\nllvm-ir-sha256 {}\nnative-sha256 ", self.llvm_ir_sha256), 1)
            .replacen("\nautomation ", &format!("\naudit-sha256 {}\nautomation ", self.audit_sha256), 1)
    }
}

pub fn profiled_error_json(error: &Error) -> String {
    error.json().replacen(SCHEMA, PROFILED_SCHEMA, 1)
}

#[derive(Clone, Debug, PartialEq)]
enum ProfileJson {
    Null,
    Bool(bool),
    Number(String),
    Text(String),
    Array(Vec<Self>),
    Object(BTreeMap<String, Self>),
}

struct ProfileJsonParser<'a> { bytes: &'a [u8], at: usize }

impl ProfileJson {
    fn parse(bytes: &[u8]) -> Result<Self, String> {
        std::str::from_utf8(bytes).map_err(|_| "artifact JSON is not UTF-8")?;
        let mut parser = ProfileJsonParser { bytes, at: 0 };
        let result = parser.value(0)?;
        parser.space();
        if parser.at != bytes.len() { return Err("artifact JSON has trailing data".into()); }
        Ok(result)
    }

    fn get(&self, key: &str) -> Option<&Self> {
        match self { Self::Object(fields) => fields.get(key), _ => None }
    }

    fn text(&self) -> Option<&str> {
        match self { Self::Text(value) => Some(value), _ => None }
    }
}

impl ProfileJsonParser<'_> {
    fn space(&mut self) {
        while self.bytes.get(self.at).is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n')) { self.at += 1; }
    }

    fn take(&mut self, expected: u8) -> Result<(), String> {
        self.space();
        if self.bytes.get(self.at) != Some(&expected) { return Err("artifact JSON token differs".into()); }
        self.at += 1;
        Ok(())
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let bytes = self.bytes.get(self.at..self.at + 4).ok_or("short JSON Unicode escape")?;
        if !bytes.iter().all(u8::is_ascii_hexdigit) { return Err("invalid JSON Unicode escape".into()); }
        self.at += 4;
        u32::from_str_radix(std::str::from_utf8(bytes).unwrap(), 16).map_err(|_| "invalid JSON Unicode escape".into())
    }

    fn string(&mut self) -> Result<String, String> {
        self.take(b'"')?;
        let mut result = String::new();
        loop {
            let byte = *self.bytes.get(self.at).ok_or("unterminated JSON string")?;
            self.at += 1;
            match byte {
                b'"' => return Ok(result),
                0..=31 => return Err("raw JSON string control character".into()),
                b'\\' => {
                    let escaped = *self.bytes.get(self.at).ok_or("unterminated JSON escape")?;
                    self.at += 1;
                    match escaped {
                        b'"' => result.push('"'), b'\\' => result.push('\\'), b'/' => result.push('/'),
                        b'b' => result.push('\u{8}'), b'f' => result.push('\u{c}'), b'n' => result.push('\n'),
                        b'r' => result.push('\r'), b't' => result.push('\t'),
                        b'u' => {
                            let high = self.hex4()?;
                            let scalar = if (0xd800..=0xdbff).contains(&high) {
                                if self.bytes.get(self.at..self.at + 2) != Some(b"\\u") { return Err("unpaired JSON surrogate".into()); }
                                self.at += 2;
                                let low = self.hex4()?;
                                if !(0xdc00..=0xdfff).contains(&low) { return Err("unpaired JSON surrogate".into()); }
                                0x10000 + ((high - 0xd800) << 10) + low - 0xdc00
                            } else { high };
                            result.push(char::from_u32(scalar).ok_or("invalid JSON Unicode scalar")?);
                        }
                        _ => return Err("invalid JSON escape".into()),
                    }
                }
                _ => {
                    let start = self.at - 1;
                    while self.bytes.get(self.at).is_some_and(|value| !matches!(value, b'"' | b'\\' | 0..=31)) { self.at += 1; }
                    result.push_str(std::str::from_utf8(&self.bytes[start..self.at]).map_err(|_| "invalid JSON UTF-8")?);
                }
            }
        }
    }

    fn number(&mut self) -> Result<ProfileJson, String> {
        let start = self.at;
        if self.bytes.get(self.at) == Some(&b'-') { self.at += 1; }
        match self.bytes.get(self.at) {
            Some(b'0') => self.at += 1,
            Some(b'1'..=b'9') => { self.at += 1; while self.bytes.get(self.at).is_some_and(u8::is_ascii_digit) { self.at += 1; } }
            _ => return Err("invalid JSON number".into()),
        }
        if self.bytes.get(self.at) == Some(&b'.') {
            self.at += 1;
            let first = self.at;
            while self.bytes.get(self.at).is_some_and(u8::is_ascii_digit) { self.at += 1; }
            if self.at == first { return Err("invalid JSON fraction".into()); }
        }
        if self.bytes.get(self.at).is_some_and(|byte| matches!(byte, b'e' | b'E')) {
            self.at += 1;
            if self.bytes.get(self.at).is_some_and(|byte| matches!(byte, b'+' | b'-')) { self.at += 1; }
            let first = self.at;
            while self.bytes.get(self.at).is_some_and(u8::is_ascii_digit) { self.at += 1; }
            if self.at == first { return Err("invalid JSON exponent".into()); }
        }
        let text = std::str::from_utf8(&self.bytes[start..self.at]).unwrap();
        if !text.parse::<f64>().is_ok_and(f64::is_finite) { return Err("nonfinite JSON number".into()); }
        Ok(ProfileJson::Number(text.into()))
    }

    fn value(&mut self, depth: usize) -> Result<ProfileJson, String> {
        if depth > 64 { return Err("artifact JSON nesting exceeds 64".into()); }
        self.space();
        match self.bytes.get(self.at) {
            Some(b'"') => self.string().map(ProfileJson::Text),
            Some(b'{') => {
                self.at += 1; self.space();
                let mut fields = BTreeMap::new();
                if self.bytes.get(self.at) == Some(&b'}') { self.at += 1; return Ok(ProfileJson::Object(fields)); }
                loop {
                    let key = self.string()?;
                    self.take(b':')?;
                    let value = self.value(depth + 1)?;
                    if fields.insert(key, value).is_some() { return Err("duplicate artifact JSON key".into()); }
                    self.space();
                    match self.bytes.get(self.at) {
                        Some(b',') => self.at += 1,
                        Some(b'}') => { self.at += 1; return Ok(ProfileJson::Object(fields)); }
                        _ => return Err("invalid JSON object separator".into()),
                    }
                }
            }
            Some(b'[') => {
                self.at += 1; self.space();
                let mut values = Vec::new();
                if self.bytes.get(self.at) == Some(&b']') { self.at += 1; return Ok(ProfileJson::Array(values)); }
                loop {
                    values.push(self.value(depth + 1)?); self.space();
                    match self.bytes.get(self.at) {
                        Some(b',') => self.at += 1,
                        Some(b']') => { self.at += 1; return Ok(ProfileJson::Array(values)); }
                        _ => return Err("invalid JSON array separator".into()),
                    }
                }
            }
            Some(b'n' | b't' | b'f') => {
                for (word, value) in [("null", ProfileJson::Null), ("true", ProfileJson::Bool(true)), ("false", ProfileJson::Bool(false))] {
                    if self.bytes[self.at..].starts_with(word.as_bytes()) { self.at += word.len(); return Ok(value); }
                }
                Err("invalid JSON literal".into())
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => Err("invalid artifact JSON value".into()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct ProfiledReport {
    pub common: Report,
    pub contract: ProfiledContract,
    pub binding: musicalqlang::rate_profile::RateProfileBinding,
}

impl ProfiledReport {
    pub fn json(&self) -> String {
        let common = self.common.json().replacen(SCHEMA, PROFILED_SCHEMA, 1);
        format!("{},\"sample_rate_profile\":{},\"llvm_ir_sha256\":{},\"audit_sha256\":{},\"native_rate_profile\":{},\"static_profile_binding_verified\":true}}\n",
            common.strip_suffix("}\n").unwrap(), json_string(self.contract.sample_rate_profile.id()),
            json_string(&self.contract.llvm_ir_sha256), json_string(&self.contract.audit_sha256), self.binding.json())
    }

    pub fn text(&self) -> String {
        format!("VP002-D internal profiled contract checks passed: {} ({})\nProcessor: {}; profile: {}; sample rates: {} through {} Hz\nExact source graph, post-DCE IR, LLVM IR, DLL, metadata and audit hashes match; static PE exports and profile binding match.\nAdapter admission, native build/execution, source/native semantic equivalence, registered identity, VST3 and DAW qualification remain unverified.\n",
            self.contract.common.product_name, self.contract.common.product_id, self.common.processor,
            self.contract.sample_rate_profile.id(), self.contract.common.minimum_sample_rate, self.contract.common.maximum_sample_rate)
    }
}

pub fn check_profiled(
    contract: &ProfiledContract,
    compilation: &ModuleCompilation,
    image_bytes: &[u8],
    metadata_bytes: &[u8],
    llvm_ir_bytes: &[u8],
    audit_bytes: &[u8],
) -> Result<ProfiledReport, Error> {
    ProfiledContract::parse(&contract.encode())?;
    contract.validate()?;
    let mut common = check(&contract.legacy_projection(), compilation, image_bytes, metadata_bytes)?;
    if llvm_ir_bytes.len() > MAX_LLVM_IR_BYTES || audit_bytes.len() > MAX_AUDIT_BYTES {
        return Err(Error::new("VP002D_ARTIFACT_DOMAIN", "artifacts", "LLVM IR or audit exceeds the profiled artifact domain"));
    }
    if sha256(llvm_ir_bytes) != contract.llvm_ir_sha256 {
        return Err(Error::new("VP002D_LLVM_HASH", "artifacts", "exact emitted LLVM IR SHA-256 does not match the contract"));
    }
    if sha256(audit_bytes) != contract.audit_sha256 {
        return Err(Error::new("VP002D_AUDIT_HASH", "artifacts", "exact audit SHA-256 does not match the contract"));
    }
    let mut optimized = compilation.program.clone();
    optimized.eliminate_dead().map_err(|_| Error::new("VP002D_IR", "source", "source DCE/verification failed"))?;
    let binding = musicalqlang::rate_profile::binding(&optimized, contract.sample_rate_profile, llvm_ir_bytes)
        .map_err(|message| Error::new("VP002D_PROFILE_BINDING", "artifacts", message))?;
    let expected = ProfileJson::parse(binding.json().as_bytes()).map_err(|message| Error::new("VP002D_PROFILE_BINDING", "artifacts", message))?;
    let metadata = ProfileJson::parse(metadata_bytes).map_err(|message| Error::new("VP002D_METADATA", "artifacts", message))?;
    let audit = ProfileJson::parse(audit_bytes).map_err(|message| Error::new("VP002D_AUDIT", "artifacts", message))?;
    if metadata.get("native_rate_profile") != Some(&expected) || audit.get("native_rate_profile") != Some(&expected) {
        return Err(Error::new("VP002D_PROFILE_BINDING", "artifacts", "metadata and audit require the exact selected source/profile/requirements/LLVM binding"));
    }
    for (key, expected) in [
        ("abi_version", 1), ("metadata_version", 6), ("module_identity", u64::from(binding.module_identity)),
        ("state_bytes", optimized.state_bytes() as u64), ("state_alignment", 4), ("scratch_bytes", 0),
        ("input_channels", optimized.inputs.len() as u64), ("output_channels", optimized.outputs.len() as u64),
        ("max_frames", u64::from(MAX_FRAMES)), ("latency_frames", 0),
    ] {
        if metadata.get(key) != Some(&ProfileJson::Number(expected.to_string())) {
            return Err(Error::new("VP002D_METADATA", "artifacts", format!("metadata {key} does not match the selected source/profile")));
        }
    }
    let lowering = metadata.get("lowering").and_then(ProfileJson::text);
    if !matches!(lowering, Some("hoisted" | "per-frame"))
        || audit.get("lowering") != metadata.get("lowering")
        || metadata.get("target").and_then(ProfileJson::text) != Some(TARGET)
        || metadata.get("processor").and_then(ProfileJson::text) != Some(optimized.name.as_str())
        || metadata.get("event_extension") != Some(&ProfileJson::Bool(common.event_extension))
        || audit.get("event_extension") != metadata.get("event_extension")
        || audit.get("state_bytes") != metadata.get("state_bytes")
        || audit.get("scratch_bytes") != Some(&ProfileJson::Number("0".into()))
    {
        return Err(Error::new("VP002D_PROFILE_BINDING", "artifacts", "metadata/audit target, source geometry, lowering or ordinary event family disagree"));
    }
    common.contract = contract.common.clone();
    Ok(ProfiledReport { common, contract: contract.clone(), binding })
}
