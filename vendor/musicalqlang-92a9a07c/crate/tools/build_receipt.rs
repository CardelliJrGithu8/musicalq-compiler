#[path = "json.rs"]
mod json;

use musicalqlang::{
    backend::TARGET, ir::Program, rate_profile::NativeRateProfile, table_resource::sha256,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::Path,
};

use json::Json;

const SCHEMA: &str = "musicalqlang.ordinary-build-receipt/1";
const MAX_BYTES: usize = 4096;

pub struct BuildReceipt {
    pub source_graph_sha256: String,
    pub program_sha256: String,
    pub dll_sha256: String,
    pub compiler_sha256: String,
    pub profile: NativeRateProfile,
    pub event_extension: bool,
    pub lowering: String,
    pub llvm_opt: u8,
    pub dce: bool,
}

fn is_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub fn file_sha256(path: &Path) -> Result<String, String> {
    fs::read(path)
        .map(|bytes| sha256(&bytes))
        .map_err(|error| format!("{}: {error}", path.display()))
}

pub fn program_sha256(program: &Program) -> String {
    sha256(program.dump().as_bytes())
}

impl BuildReceipt {
    fn encode(&self) -> String {
        format!(
            concat!(
                "{{\"schema\":\"{schema}\",\"target\":\"{target}\",",
                "\"source_graph_sha256\":\"{source}\",\"program_sha256\":\"{program}\",",
                "\"dll_sha256\":\"{dll}\",\"compiler_sha256\":\"{compiler}\",",
                "\"sample_rate_profile\":\"{profile}\",\"event_extension\":{events},",
                "\"lowering\":\"{lowering}\",\"llvm_opt\":{opt},\"dce\":{dce}}}\n"
            ),
            schema = SCHEMA,
            target = TARGET,
            source = self.source_graph_sha256,
            program = self.program_sha256,
            dll = self.dll_sha256,
            compiler = self.compiler_sha256,
            profile = self.profile.id(),
            events = self.event_extension,
            lowering = self.lowering,
            opt = self.llvm_opt,
            dce = self.dce
        )
    }

    pub fn write_new(&self, path: &Path) -> Result<String, String> {
        let encoded = self.encode();
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|error| format!("cannot create build receipt {}: {error}", path.display()))?;
        file.write_all(encoded.as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(|error| format!("cannot publish build receipt {}: {error}", path.display()))?;
        Ok(sha256(encoded.as_bytes()))
    }

    pub fn load(path: &Path, expected: &str) -> Result<Self, String> {
        if !is_digest(expected) {
            return Err(
                "--build-receipt-sha256 requires 64 lowercase hexadecimal characters".into(),
            );
        }
        let file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let metadata = file.metadata().map_err(|error| error.to_string())?;
        if !metadata.is_file() || metadata.len() > MAX_BYTES as u64 {
            return Err("build receipt must be a bounded regular file".into());
        }
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        if bytes.len() > MAX_BYTES || sha256(&bytes) != expected {
            return Err("build receipt SHA-256 differs from the selected digest".into());
        }
        Self::decode(&bytes)
    }

    fn decode(bytes: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
        if !text.starts_with('{') || text[1..].contains(['{', '[']) {
            return Err("build receipt must be a flat JSON object".into());
        }
        let json =
            Json::parse(text).map_err(|error| format!("invalid build receipt JSON: {error}"))?;
        let field = |name: &str| {
            json.get(name)
                .and_then(Json::text)
                .ok_or_else(|| format!("missing or invalid build receipt {name}"))
        };
        let digest = |name: &str| {
            let value = field(name)?;
            if is_digest(value) {
                Ok(value.to_owned())
            } else {
                Err(format!("invalid build receipt {name}"))
            }
        };
        let boolean = |name: &str| match json.get(name) {
            Some(Json::Bool(value)) => Ok(*value),
            _ => Err(format!("missing or invalid build receipt {name}")),
        };
        if field("schema")? != SCHEMA || field("target")? != TARGET {
            return Err("unsupported build receipt schema or target".into());
        }
        let profile = NativeRateProfile::from_id(field("sample_rate_profile")?)
            .ok_or("unsupported build receipt rate profile")?;
        let lowering = field("lowering")?;
        if !matches!(lowering, "hoisted" | "per-frame") {
            return Err("unsupported build receipt lowering".into());
        }
        let llvm_opt = match json.get("llvm_opt").and_then(Json::number) {
            Some(0.0) => 0,
            Some(3.0) => 3,
            _ => return Err("unsupported build receipt LLVM optimization level".into()),
        };
        let receipt = Self {
            source_graph_sha256: digest("source_graph_sha256")?,
            program_sha256: digest("program_sha256")?,
            dll_sha256: digest("dll_sha256")?,
            compiler_sha256: digest("compiler_sha256")?,
            profile,
            event_extension: boolean("event_extension")?,
            lowering: lowering.to_owned(),
            llvm_opt,
            dce: boolean("dce")?,
        };
        if receipt.encode().as_bytes() != bytes {
            return Err("build receipt bytes are not in the canonical format".into());
        }
        Ok(receipt)
    }
}
