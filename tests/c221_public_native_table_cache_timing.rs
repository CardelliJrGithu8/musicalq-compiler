//! A bounded compiler workflow comparison. Generated DSP is never loaded.
#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{artifact::Backend, cache::{self, Cache, Factory, Identity, Request, Status}, public};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{env, fs, io::{BufWriter, Write}, path::{Path, PathBuf}, time::Instant};

const SMALL: &str = include_str!("../docs/development/C209/public_tables.aud");
const MAXIMUM: &str = include_str!("../docs/development/C217/boundary.aud");
const PAYLOAD: [&str; 5] = ["public-native.obj", "public-native.dll", "public-native.map",
    "public-native.descriptor.bin", "public-native.metadata.json"];
const PAIRS: usize = 12;
const COLD: usize = 4;

fn program(maximum: bool) -> Program {
    let mut program = musicalqlang::compile(if maximum { MAXIMUM } else { SMALL }, None).unwrap();
    if maximum {
        program.tables[1].elements = (-32768..32768).map(|value| (value as f32).to_bits()).collect();
    }
    program
}

fn pair(index: usize) -> [(&'static str, usize); 2] {
    if index % 2 == 0 { [("direct", 0), ("warm", 1)] }
    else { [("warm", 0), ("direct", 1)] }
}

fn snapshot(path: &Path) -> [Vec<u8>; PAYLOAD.len()] {
    PAYLOAD.map(|name| fs::read(path.join(name)).unwrap())
}

struct Fixture<'a> {
    name: &'static str,
    root: &'a Path,
    request: Request<'a>,
    expected: [Vec<u8>; PAYLOAD.len()],
}

impl Fixture<'_> {
    fn measure(&self, route: &str, sample: usize, position: usize, cache: Option<&Cache>, trace: &mut impl Write) {
        let label = format!("{}/{route}-{sample:02}", self.name);
        let out = self.root.join(&label);
        let _discard = cache::take_phases();
        if cache.is_some() { eprintln!("C221_PHASE_BEGIN {label}"); }
        let start = Instant::now();
        let outcome = match cache {
            Some(cache) => Some(cache.build(&self.request, &out).unwrap()),
            None => {
                cache::dispatch(&self.request, &out).unwrap();
                None
            }
        };
        let elapsed = start.elapsed().as_nanos();
        if cache.is_some() { eprintln!("C221_PHASE_END {label}"); }
        let status = match outcome {
            Some(outcome) if route == "warm" => {
                assert_eq!(outcome.status, Status::Hit, "{}", outcome.summary());
                "hit"
            }
            Some(outcome) => {
                assert_eq!(route, "cold");
                assert_eq!(outcome.status, Status::Miss("no entry".into()), "{}", outcome.summary());
                assert!(outcome.stored.starts_with("stored "), "{}", outcome.summary());
                "miss"
            }
            None => "direct",
        };
        let payload = snapshot(&out);
        assert!(payload == self.expected, "{label}: generated data drifted");
        writeln!(trace, "{},{sample},{route},{position},{elapsed},{status},{},{}", self.name,
            sha256(&payload[0]), sha256(&payload[1])).unwrap();
    }
}

#[test]
fn native_table_cache_timing_schedule_has_equal_pair_orders() {
    assert_eq!((0..PAIRS).filter(|&i| pair(i)[0].0 == "direct").count(), PAIRS / 2);
    assert_eq!((0..PAIRS).filter(|&i| pair(i)[0].0 == "warm").count(), PAIRS / 2);
    assert_eq!(program(false).tables[1].elements.len(), 2);
    assert_eq!(program(true).tables[1].elements.len(), 65_536);
}

#[test]
#[ignore = "Requires the bounded, reviewed timing plan and exclusive evidence directory"]
fn time_direct_cold_and_warm_native_table_builds() {
    let root = PathBuf::from(env::var_os("C221_TIMING_ROOT").expect("timing output root"));
    assert!(root.is_absolute() && env::var_os(cache::PHASES_SWITCH).is_some());
    fs::create_dir(&root).unwrap();
    let mut trace = BufWriter::new(fs::File::create(root.join("timings.csv")).unwrap());
    writeln!(&mut trace, "profile,sample,route,position,ns,status,object_sha256,image_sha256").unwrap();

    for (name, maximum, image_sha) in [
        ("small", false, "6c593ccddddba628587685192d9f66c6bd5272a2eeb91b7432503f9104d9ce25"),
        ("maximum", true, "ff440fd84695d1cbbd5ae9287d8780b299589ed0c6119105db22d73aec5c1c3d"),
    ] {
        let program = program(maximum);
        let request = Request::Public { program: &program, backend: Backend::Native, opt: 3, events: true,
            storage: public::Storage::Legacy, options: public::LlvmOptions::default(), factory: Factory::NativeTables };
        let base = root.join(name);
        let witness = base.join("witness");
        let identity = Identity::current().unwrap();
        let warm = Cache::open(&base.join("cache"), identity.clone()).unwrap();
        cache::dispatch(&request, &witness).unwrap();
        let seed = warm.build(&request, &base.join("seed")).unwrap();
        assert_eq!(seed.status, Status::Miss("no entry".into()));
        assert!(seed.stored.starts_with("stored "));
        let prewarm = warm.build(&request, &base.join("prewarm")).unwrap();
        assert_eq!(prewarm.status, Status::Hit);
        let expected = snapshot(&witness);
        assert!(expected == snapshot(&prewarm.directory));
        assert_eq!(sha256(&expected[1]), image_sha);
        let fixture = Fixture { name, root: &root, request, expected };

        for sample in 0..PAIRS {
            for (route, position) in pair(sample) {
                fixture.measure(route, sample, position, (route == "warm").then_some(&warm), &mut trace);
            }
        }
        for sample in 0..COLD {
            let cold = Cache::open(&base.join(format!("empty-cache-{sample:02}")), identity.clone()).unwrap();
            fixture.measure("cold", sample, 0, Some(&cold), &mut trace);
        }
        trace.flush().unwrap();
    }
}
