#[allow(dead_code)]
mod automation_store;
#[allow(dead_code)]
mod parameter_map;
#[allow(dead_code)]
mod preset_store;

use automation_store::{decimal, Migration, Timeline};
use parameter_map::ParameterMap;
use std::{env, fs::File, io::Read, path::Path};

fn read_program(path: &str, entry: Option<&str>) -> Result<musicalqlang::ir::Program, String> {
    let file = File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > 1000000 {
        return Err("source must be a regular file within 1000000 bytes".into());
    }
    let mut bytes = Vec::new();
    file.take(1000001)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 1000000 {
        return Err("source exceeds 1000000 bytes".into());
    }
    let text =
        std::str::from_utf8(&bytes).map_err(|e| format!("{path}: source is not UTF-8: {e}"))?;
    musicalqlang::compile(text, entry).map_err(|e| e.diagnostic(path, text))
}

fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        println!("audioautomation capture SOURCE.aud --out NEW.audautomation [--processor NAME] [--event FRAME:ID=VALUE] [--normalized FRAME:ID=POSITION]\naudioautomation check FILE.audautomation --source SOURCE.aud [--processor NAME]\naudioautomation migrate OLD.audautomation --from-source OLD.aud --source NEW.aud --out NEW.audautomation [--from-processor NAME] [--processor NAME] [--map OLD=NEW] [--drop OLD] [--add NEW]\nSave absolute sample-frame automation by complete stable IDs, outside processing. Equal-frame events preserve argument/file order. Normalized values require finite declared ranges. Migration preserves raw words, frames and retained ties; additions declare IDs without inserting events or initializing controls. Existing files are never replaced.");
        return Ok(());
    }
    if args.len() < 2 || !matches!(args[0].as_str(), "capture" | "check" | "migrate") {
        return Err("expected capture|check|migrate and input path".into());
    }
    let mut source = None;
    let mut out = None;
    let mut entry = None;
    let mut from_source = None;
    let mut from_entry = None;
    let mut migration = Migration::default();
    let mut requests = Vec::new();
    let mut i = 2;
    while i < args.len() {
        let value = args
            .get(i + 1)
            .ok_or_else(|| format!("{} needs a value", args[i]))?;
        if args[0] == "migrate"
            && matches!(args[i].as_str(), "--map" | "--drop" | "--add")
            && migration.mappings.len() + migration.dropped.len() + migration.added.len()
                == automation_store::MAX_ACTIONS
        {
            return Err(format!(
                "migration exceeds {} actions",
                automation_store::MAX_ACTIONS
            ));
        }
        match args[i].as_str() {
            "--source" if matches!(args[0].as_str(), "check" | "migrate") && source.is_none() => {
                source = Some(value.as_str())
            }
            "--out" if matches!(args[0].as_str(), "capture" | "migrate") && out.is_none() => {
                out = Some(value.as_str())
            }
            "--processor" if entry.is_none() => entry = Some(value.as_str()),
            "--from-source" if args[0] == "migrate" && from_source.is_none() => {
                from_source = Some(value.as_str())
            }
            "--from-processor" if args[0] == "migrate" && from_entry.is_none() => {
                from_entry = Some(value.as_str())
            }
            "--map" if args[0] == "migrate" => {
                let (from, to) = value.split_once('=').ok_or("mapping requires OLD=NEW")?;
                migration.mappings.push((
                    decimal(from, i32::MAX as u32)?,
                    decimal(to, i32::MAX as u32)?,
                ));
            }
            "--drop" if args[0] == "migrate" => {
                migration.dropped.push(decimal(value, i32::MAX as u32)?)
            }
            "--add" if args[0] == "migrate" => {
                migration.added.push(decimal(value, i32::MAX as u32)?)
            }
            "--event" | "--normalized" if args[0] == "capture" => {
                if requests.len() == automation_store::MAX_EVENTS {
                    return Err(format!(
                        "automation exceeds {} events",
                        automation_store::MAX_EVENTS
                    ));
                }
                let (frame, assignment) = value
                    .split_once(':')
                    .ok_or("event requires FRAME:ID=VALUE")?;
                let (id, raw) = assignment
                    .split_once('=')
                    .ok_or("event requires FRAME:ID=VALUE")?;
                requests.push((
                    decimal(frame, u32::MAX)?,
                    decimal(id, i32::MAX as u32)?,
                    raw,
                    args[i] == "--normalized",
                ));
            }
            _ => return Err(format!("unsupported or duplicate option {}", args[i])),
        }
        i += 2;
    }
    if args[0] == "migrate" {
        let old_path = from_source.ok_or("migration requires --from-source OLD.aud")?;
        let new_path = source.ok_or("migration requires --source NEW.aud")?;
        let output = out.ok_or("migration requires --out NEW.audautomation")?;
        let old = read_program(old_path, from_entry)?;
        let new = read_program(new_path, entry)?;
        let timeline = Timeline::load(Path::new(&args[1]))?.migrate(&old, &new, &migration)?;
        timeline.write_new(Path::new(output))?;
        println!("migrated {output}: processor {}, {} stable parameters, {} sample-frame events; added IDs have no events or inferred initial values", new.name, new.params.len(), timeline.records().len());
        return Ok(());
    }
    let path = if args[0] == "capture" {
        args[1].as_str()
    } else {
        source.ok_or("check requires --source SOURCE.aud")?
    };
    if args[0] == "capture" && out.is_none() {
        return Err("capture requires --out NEW.audautomation".into());
    }
    let program = read_program(path, entry)?;
    let timeline = if args[0] == "capture" {
        let mapping = ParameterMap::new(&program)?;
        let mut records = Vec::new();
        for (frame, id, raw, normalized) in requests {
            let bits = if normalized {
                mapping
                    .from_normalized(
                        id,
                        raw.parse::<f64>()
                            .map_err(|_| "invalid binary64 normalized position")?,
                    )?
                    .plain
                    .to_bits()
            } else {
                raw.parse::<f32>()
                    .map_err(|_| "invalid f32 event value")?
                    .to_bits()
            };
            records.push((frame, id, bits));
        }
        let timeline = Timeline::capture(&program, &records)?;
        timeline.write_new(Path::new(out.unwrap()))?;
        timeline
    } else {
        Timeline::load(Path::new(&args[1]))?
    };
    let resolved = timeline.resolve(&program)?;
    println!(
        "{} {}: processor {}, {} stable parameters, {} sample-frame events",
        if args[0] == "capture" {
            "captured"
        } else {
            "checked"
        },
        if args[0] == "capture" {
            out.unwrap()
        } else {
            &args[1]
        },
        program.name,
        program.params.len(),
        resolved.len()
    );
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
