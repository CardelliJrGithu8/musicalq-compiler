//! Measure validation after the canonical bytes and manifest digest are known.
use super::{parse_fields, validate_key_record, Factory, Identity, Key, Request};
use crate::{artifact::Backend, public, Result};
use musicalqlang::table_resource::sha256;
use std::{env, fs, hint::black_box, io::{BufWriter, Write}, path::PathBuf, time::Instant};

const SMALL: &str = include_str!("../../docs/development/C209/public_tables.aud");
const MAXIMUM: &str = include_str!("../../docs/development/C217/boundary.aud");
const PAIRS: usize = 24;
type Validate = fn(&Key, &str, &[u8]) -> Result<()>;

fn prior(key: &Key, canonical: &str, bytes: &[u8]) -> Result<()> {
    let stored = std::str::from_utf8(bytes).map_err(|_| "key.json is not UTF-8")?;
    let fields = parse_fields(stored).ok_or("key.json cannot be read")?;
    if let Some(reason) = key.differs(&fields) { return Err(reason); }
    if stored != canonical { return Err("key.json is not in its canonical form".into()); }
    Ok(())
}

fn measure(check: Validate, key: &Key, canonical: &str, stored: &[u8], repetitions: usize) -> u128 {
    let check = black_box(check);
    let started = Instant::now();
    for _ in 0..repetitions {
        assert!(black_box(check(black_box(key), black_box(canonical), black_box(stored))).is_ok());
    }
    started.elapsed().as_nanos()
}

#[test]
#[ignore = "Requires the reviewed, bounded key validation timing plan"]
fn isolated_canonical_key_validation_cost() {
    let out = PathBuf::from(env::var_os("C224_TIMING_ROOT").expect("exclusive timing root"));
    assert!(out.is_absolute());
    fs::create_dir(&out).unwrap();
    let mut trace = BufWriter::new(fs::File::create(out.join("timings.csv")).unwrap());
    writeln!(trace, "profile,key_bytes,key_sha256,pair,method,position,repetitions,elapsed_ns").unwrap();
    let identity = Identity::current().unwrap();
    let choices: [(&str, Validate); 2] = [("prior", prior), ("current", validate_key_record)];
    for (profile, source, repetitions) in [("small", SMALL, 256), ("maximum", MAXIMUM, 24)] {
        let mut program = musicalqlang::compile(source, None).unwrap();
        if profile == "maximum" {
            program.tables[1].elements = (-32768..32768).map(|value| (value as f32).to_bits()).collect();
        }
        let request = Request::Public { program: &program, backend: Backend::Native, opt: 3, events: true,
            storage: public::Storage::Legacy, options: public::LlvmOptions::default(), factory: Factory::NativeTables };
        let key = Key::new(&request, &identity).unwrap();
        let canonical = key.json();
        // Separate storage models the two buffers held by the lookup.
        let stored = canonical.as_bytes().to_vec();
        let digest = sha256(&stored);
        fs::write(out.join(format!("{profile}-key.json")), &stored).unwrap();
        for (_, check) in choices { measure(check, &key, &canonical, &stored, repetitions); }
        for pair in 0..PAIRS {
            for position in 0..2 {
                let (method, check) = choices[(pair + position) % choices.len()];
                let elapsed = measure(check, &key, &canonical, &stored, repetitions);
                writeln!(trace, "{profile},{},{digest},{pair},{method},{position},{repetitions},{elapsed}", stored.len()).unwrap();
            }
        }
    }
    trace.flush().unwrap();
}
