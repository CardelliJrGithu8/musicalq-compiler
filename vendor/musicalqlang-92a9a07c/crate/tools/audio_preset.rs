#[allow(dead_code)]
mod preset_store;

mod parameter_map;

use parameter_map::ParameterMap;
use preset_store::{Migration, Preset};
use std::{env, fs::File, io::Read, path::Path};

enum Override {
    Raw(u32, u32),
    Normalized(u32, f64),
}

fn stable_id(text: &str) -> Result<u32, String> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err("stable id must be decimal in 0..2147483647".into());
    }
    text.parse::<u32>()
        .ok()
        .filter(|id| *id <= i32::MAX as u32)
        .ok_or_else(|| "stable id must be decimal in 0..2147483647".into())
}

fn override_value(text: &str) -> Result<(u32, u32), String> {
    let (id, raw) = text.split_once('=').ok_or("override requires ID=VALUE")?;
    let raw = raw
        .parse::<f32>()
        .map_err(|_| "invalid f32 override value")?;
    Ok((stable_id(id)?, raw.to_bits()))
}

fn read_program(path: &str, entry: Option<&str>) -> Result<musicalqlang::ir::Program, String> {
    let mut file = File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > 1_000_000 {
        return Err(format!(
            "{path}: source must be a regular file within 1000000 bytes"
        ));
    }
    let mut bytes = Vec::new();
    (&mut file)
        .take(1_000_001)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 1_000_000 {
        return Err("source exceeds 1000000 bytes".into());
    }
    let text =
        std::str::from_utf8(&bytes).map_err(|e| format!("{path}: source is not UTF-8: {e}"))?;
    musicalqlang::compile(text, entry).map_err(|e| e.diagnostic(path, text))
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        println!("audiopreset capture SOURCE.aud --out NEW.audpreset [--processor NAME] [--id ID=VALUE] [--normalized ID=POSITION]\naudiopreset map SOURCE.aud --id ID (--normalized POSITION | --plain VALUE) [--processor NAME]\naudiopreset check PRESET.audpreset --source SOURCE.aud [--processor NAME]\naudiopreset migrate OLD.audpreset --from-source OLD.aud --source NEW.aud --out NEW.audpreset [--from-processor NAME] [--processor NAME] [--map OLD=NEW] [--drop OLD] [--init NEW=VALUE] [--default NEW]\nCapture/migrate raw f32 values by stable ID, outside audio processing. Complete unique IDs are required. Normalized mapping requires a declared range and finite input. Migration never silently drops or initializes a parameter. Existing output files are never replaced.");
        return Ok(());
    }
    if args.len() < 2 || !matches!(args[0].as_str(), "capture" | "check" | "migrate" | "map") {
        return Err("expected capture|check|migrate|map and an input path".into());
    }
    let mut entry = None;
    let mut source = None;
    let mut output = None;
    let mut overrides = Vec::new();
    let mut from_source = None;
    let mut from_entry = None;
    let mut migration = Migration::default();
    let mut mapping_id = None;
    let mut normalized = None;
    let mut plain = None;
    let mut index = 2;
    while index < args.len() {
        let value = args
            .get(index + 1)
            .ok_or_else(|| format!("{} needs a value", args[index]))?;
        match args[index].as_str() {
            "--processor" if entry.is_none() => entry = Some(value.as_str()),
            "--out" if matches!(args[0].as_str(), "capture" | "migrate") && output.is_none() => {
                output = Some(value.as_str())
            }
            "--source" if matches!(args[0].as_str(), "check" | "migrate") && source.is_none() => {
                source = Some(value.as_str())
            }
            "--id" if args[0] == "capture" => {
                let (id, bits) = override_value(value)?;
                overrides.push(Override::Raw(id, bits));
            }
            "--normalized" if args[0] == "capture" => {
                let (id, position) = value
                    .split_once('=')
                    .ok_or("normalized override requires ID=POSITION")?;
                overrides.push(Override::Normalized(
                    stable_id(id)?,
                    position
                        .parse::<f64>()
                        .map_err(|_| "invalid binary64 normalized position")?,
                ));
            }
            "--id" if args[0] == "map" && mapping_id.is_none() => {
                mapping_id = Some(stable_id(value)?)
            }
            "--normalized" if args[0] == "map" && normalized.is_none() => {
                normalized = Some(
                    value
                        .parse::<f64>()
                        .map_err(|_| "invalid binary64 normalized position")?,
                )
            }
            "--plain" if args[0] == "map" && plain.is_none() => {
                plain = Some(
                    value
                        .parse::<f32>()
                        .map_err(|_| "invalid f32 plain value")?,
                )
            }
            "--from-source" if args[0] == "migrate" && from_source.is_none() => {
                from_source = Some(value.as_str())
            }
            "--from-processor" if args[0] == "migrate" && from_entry.is_none() => {
                from_entry = Some(value.as_str())
            }
            "--map" if args[0] == "migrate" => {
                let (from, to) = value.split_once('=').ok_or("mapping requires OLD=NEW")?;
                migration.mappings.push((stable_id(from)?, stable_id(to)?));
            }
            "--drop" if args[0] == "migrate" => migration.dropped.push(stable_id(value)?),
            "--init" if args[0] == "migrate" => migration.initialized.push(override_value(value)?),
            "--default" if args[0] == "migrate" => migration.defaults.push(stable_id(value)?),
            _ => return Err(format!("unsupported or duplicate option {}", args[index])),
        }
        index += 2;
    }
    let path = if matches!(args[0].as_str(), "capture" | "map") {
        if args[0] == "capture" && output.is_none() {
            return Err("capture requires --out NEW.audpreset".into());
        }
        &args[1]
    } else {
        source.ok_or("check/migrate requires --source SOURCE.aud")?
    };
    if args[0] == "migrate" && output.is_none() {
        return Err("migrate requires --out NEW.audpreset".into());
    }
    let old = if args[0] == "migrate" {
        Some(read_program(
            from_source.ok_or("migrate requires --from-source OLD.aud")?,
            from_entry,
        )?)
    } else {
        None
    };
    let program = read_program(path, entry)?;
    if args[0] == "map" {
        let id = mapping_id.ok_or("map requires --id ID")?;
        let mapper = ParameterMap::new(&program)?;
        let mapped = match (normalized, plain) {
            (Some(position), None) => mapper.from_normalized(id, position)?,
            (None, Some(value)) => mapper.from_plain(id, value)?,
            _ => {
                return Err(
                    "map requires exactly one of --normalized POSITION or --plain VALUE".into(),
                )
            }
        };
        println!(
            "id={id} normalized={} plain={} bits={:08x}",
            mapped.normalized,
            mapped.plain,
            mapped.plain.to_bits()
        );
        return Ok(());
    }
    let preset = if args[0] == "capture" {
        let mapper = ParameterMap::new(&program)?;
        let words = overrides
            .into_iter()
            .map(|value| match value {
                Override::Raw(id, bits) => Ok((id, bits)),
                Override::Normalized(id, position) => {
                    Ok((id, mapper.from_normalized(id, position)?.plain.to_bits()))
                }
            })
            .collect::<Result<Vec<_>, String>>()?;
        Preset::capture(&program, &words)?
    } else if let Some(old) = old {
        Preset::load(Path::new(&args[1]))?.migrate(&old, &program, &migration)?
    } else {
        Preset::load(Path::new(&args[1]))?
    };
    let resolved = preset.resolve(&program)?;
    if let Some(output) = output {
        preset.write_new(Path::new(output))?;
    }
    println!(
        "validated preset for {}: {} stable-ID parameter values{}",
        program.name,
        resolved.len(),
        output.map(|p| format!("; wrote {p}")).unwrap_or_default()
    );
    Ok(())
}
