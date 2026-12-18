//! Alternate the two request paths against the same retained artifact payload.
use super::{audit_native_tables, bind, bind_public, Factory, Identity, Key, NativeTablePreparation,
    Payload, PreparedRequest, Request};
use crate::{artifact::Backend, module, public, Result};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{env, fs, hint::black_box, io::{BufWriter, Write}, path::PathBuf, time::Instant};

const SMALL: &str = include_str!("../../docs/development/C209/public_tables.aud");
const MAXIMUM: &str = include_str!("../../docs/development/C217/boundary.aud");
const PAIRS: usize = 24;

struct Case<'a> {
    program: &'a Program,
    request: Request<'a>,
    identity: &'a Identity,
    payload: Payload<'a>,
    map: &'a [u8],
}

impl Case<'_> {
    // C224 lowered and bound the Program separately for each of these three call sites.
    fn prior_preparation(&self) -> Result<()> {
        for _ in 0..3 {
            let plan = public::lower(self.program)?;
            let layout = public::Layout::new(self.program, &plan)?;
            black_box((plan, layout));
        }
        Ok(())
    }

    fn shared_preparation(&self) -> Result<()> {
        black_box(PreparedRequest::new(self.request)?);
        Ok(())
    }

    fn prior_admission(&self) -> Result<String> {
        let key = Key::new(&self.request, self.identity)?.json();
        bind(&self.request, &self.payload)?;
        let plan = public::lower(self.program)?;
        let layout = public::Layout::new(self.program, &plan)?;
        audit_native_tables(&NativeTablePreparation { program: self.program, plan, layout, events: true, opt: 3 }, &self.payload, self.map)?;
        Ok(key)
    }

    fn shared_admission(&self) -> Result<String> {
        let prepared = PreparedRequest::new(self.request)?;
        let key = Key::with_preparation(&prepared.request, self.identity, prepared.native_tables.as_ref())?.json();
        let native = prepared.native_tables.as_ref().unwrap();
        bind_public(&native.layout, &self.payload)?;
        audit_native_tables(native, &self.payload, self.map)?;
        Ok(key)
    }
}

fn measure<'a, T>(run: fn(&Case<'a>) -> Result<T>, case: &Case<'a>, repetitions: usize) -> u128 {
    let run = black_box(run);
    let clock = Instant::now();
    for _ in 0..repetitions {
        black_box(run(black_box(case)).unwrap());
    }
    clock.elapsed().as_nanos()
}

#[test]
#[ignore = "Requires the reviewed, bounded timing plan and retained C225 payloads"]
fn paired_native_cache_request_preparation_and_admission() {
    let out = PathBuf::from(env::var_os("C226_TIMING_OUT").expect("exclusive timing directory"));
    let inputs = PathBuf::from(env::var_os("C226_PAYLOAD_ROOT").expect("retained C225 directory"));
    assert!(out.is_absolute() && inputs.is_absolute());
    fs::create_dir(&out).unwrap();
    let mut trace = BufWriter::new(fs::File::create(out.join("timings.csv")).unwrap());
    writeln!(trace, "profile,scope,image_sha256,key_sha256,pair,variant,position,repetitions,elapsed_ns").unwrap();
    let identity = Identity::current().unwrap();

    for (profile, source, directory, preparation_reps, admission_reps, expected_image) in [
        ("small", SMALL, "small-event-warm", 96, 8, "6c593ccddddba628587685192d9f66c6bd5272a2eeb91b7432503f9104d9ce25"),
        ("maximum", MAXIMUM, "maximum-warm", 16, 3, "ff440fd84695d1cbbd5ae9287d8780b299589ed0c6119105db22d73aec5c1c3d"),
    ] {
        let mut program = musicalqlang::compile(source, None).unwrap();
        if profile == "maximum" {
            program.tables[1].elements = (-32768..32768).map(|value| (value as f32).to_bits()).collect();
        }
        let read = |extension| fs::read(inputs.join(directory).join(format!("public-native.{extension}"))).unwrap();
        let (object, image, map, descriptor, metadata) = (read("obj"), read("dll"), read("map"), read("descriptor.bin"), read("metadata.json"));
        assert_eq!(sha256(&image), expected_image);
        let request = Request::Public {
            program: &program, backend: Backend::Native, opt: 3, events: true, storage: public::Storage::Legacy,
            options: public::LlvmOptions::default(), factory: Factory::NativeTables,
        };
        let case = Case { program: &program, request, identity: &identity,
            payload: Payload { descriptor: &descriptor, image: &image, object: &object, metadata: &metadata }, map: &map };
        let prepared = PreparedRequest::new(request).unwrap().native_tables.unwrap();
        assert!(module::descriptor(&prepared.plan).unwrap() == descriptor);
        let key = case.prior_admission().unwrap();
        assert!(key == case.shared_admission().unwrap());
        let key_digest = sha256(key.as_bytes());
        fs::write(out.join(format!("{profile}-key.json")), key).unwrap();

        measure(Case::prior_preparation, &case, preparation_reps);
        measure(Case::shared_preparation, &case, preparation_reps);
        measure(Case::prior_admission, &case, admission_reps);
        measure(Case::shared_admission, &case, admission_reps);
        let mut record = |scope, pair, variant, position, repetitions, elapsed| {
            writeln!(trace, "{profile},{scope},{expected_image},{key_digest},{pair},{variant},{position},{repetitions},{elapsed}").unwrap();
        };
        for pair in 0..PAIRS {
            for position in 0..2 {
                let (elapsed, variant) = if (pair + position) % 2 == 0 {
                    (measure(Case::prior_preparation, &case, preparation_reps), "prior")
                } else {
                    (measure(Case::shared_preparation, &case, preparation_reps), "shared")
                };
                record("preparation", pair, variant, position, preparation_reps, elapsed);
            }
            for position in 0..2 {
                let (elapsed, variant) = if (pair + position) % 2 == 0 {
                    (measure(Case::prior_admission, &case, admission_reps), "prior")
                } else {
                    (measure(Case::shared_admission, &case, admission_reps), "shared")
                };
                record("in-memory-admission", pair, variant, position, admission_reps, elapsed);
            }
        }
    }
    trace.flush().unwrap();
}
