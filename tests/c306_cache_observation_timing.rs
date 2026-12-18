#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

use musicalqcompiler::{
    artifact::Backend, cache::{self, Cache, Factory, Identity, Outcome, Request, Status},
    llvm, plan::DelayPolicy,
};
use musicalqlang::table_resource::sha256;
use std::{env, fs, io::{BufWriter, Write}, path::{Path, PathBuf}, time::Instant};

const PAIRS: usize = 24;
const PLACEBO_PAIRS: usize = 12;
const GAIN: &str = include_str!("../examples/gain.aud");
const GAIN_IMAGE: &str = "4a66756ccb9fc4efa6bcfb55e92db2c3492525e265f88f1bd7b5a99f5262a601";

fn fingerprints(request: &Request, outcome: &Outcome) -> Vec<(String, String)> {
    let folder = outcome.directory.to_str().unwrap();
    cache::expected_payload(request).into_iter().map(|suffix| {
        let name = format!("native.{suffix}");
        let bytes = fs::read(outcome.directory.join(&name)).unwrap();
        let canonical = if cache::REPORTS.contains(&suffix) {
            cache::template(&bytes, folder).unwrap()
        } else { bytes };
        (name, sha256(&canonical))
    }).collect()
}

#[test]
#[ignore = "Requires the bounded C306 measurement plan"]
fn paired_live_cache_constructor_and_warm_hit() {
    let out = PathBuf::from(env::var_os("MUSICALQ_C306_OUT").expect("exclusive C306 output root"));
    assert!(out.is_absolute());
    fs::create_dir(&out).unwrap();
    let cache_root = out.join("cache");
    fs::create_dir(&cache_root).unwrap();
    let cache_root = fs::canonicalize(cache_root).unwrap();
    assert!(!env::var_os(cache::MEMO_SWITCH).is_some_and(|value| value.eq_ignore_ascii_case("off")));
    assert!(env::var_os(cache::PHASES_SWITCH).is_none());

    let plan = musicalqcompiler::compile(GAIN, None).unwrap();
    let request = Request::Internal {
        plan: &plan, backend: Backend::Native, opt: 3, delays: DelayPolicy::Fixed,
        options: llvm::Options::default(), divisions: llvm::IntervalDivisions::Legacy, factory: Factory::Plain,
    };
    let explicit = || Cache::open(&cache_root, Identity::current_memoized(&cache_root).unwrap()).unwrap();
    let guarded = || Cache::current(&cache_root).unwrap();
    let live = guarded();
    let seed = live.build(&request, &out.join("seed")).unwrap();
    assert!(matches!(seed.status, Status::Miss(_)) && seed.stored.starts_with("stored "));
    let entry = seed.entry.as_ref().unwrap();
    let key = seed.key.as_ref().unwrap();
    let saved = fs::read(entry.join("digests.txt")).unwrap();
    let products = fingerprints(&request, &seed);
    assert_eq!(sha256(&fs::read(&seed.dll).unwrap()), GAIN_IMAGE);
    let fixed = explicit();
    assert_eq!(fixed.key(&request).unwrap(), *key);
    assert_eq!(live.key(&request).unwrap(), *key);

    let mut trace = BufWriter::new(fs::File::create(out.join("timings.csv")).unwrap());
    writeln!(trace, "scope,pair,position,arm,elapsed_ns").unwrap();
    for (scope, pairs) in [
        ("constructor", PAIRS), ("warm-hit", PAIRS),
        ("constructor-control", PLACEBO_PAIRS), ("warm-hit-control", PLACEBO_PAIRS),
    ] {
        let construction = scope.starts_with("constructor");
        let placebo = scope.ends_with("control");
        // Warm both paths in each phase before opening its measurement window.
        for (index, cache) in [&fixed, &live].into_iter().enumerate() {
            if construction {
                let checked = if index == 0 || placebo { explicit() } else { guarded() };
                assert_eq!(checked.key(&request).unwrap(), *key);
            } else {
                let cache = if placebo { &fixed } else { cache };
                let reply = cache.build(&request, &out.join(format!("{scope}-warm-{index}"))).unwrap();
                assert_eq!(reply.status, Status::Hit);
                assert_eq!(fingerprints(&request, &reply), products);
            }
        }
        for pair in 0..pairs {
            for position in 0..2 {
                let selected = (pair + position) % 2 != 0;
                let arm = if selected { if placebo { "explicit-b" } else { "live" } } else { "explicit" };
                let use_guard = selected && !placebo;
                let elapsed = if construction {
                    let start = Instant::now();
                    let opened = if use_guard { guarded() } else { explicit() };
                    let elapsed = start.elapsed().as_nanos();
                    assert_eq!(opened.identity().compiler_sha256, live.identity().compiler_sha256);
                    assert_eq!(opened.key(&request).unwrap(), *key);
                    assert!(opened.identity().tool_source.contains("4 of 4 from the memo"));
                    elapsed
                } else {
                    let dest = out.join(format!("{scope}-{pair:02}-{position}"));
                    let cache = if use_guard { &live } else { &fixed };
                    let start = Instant::now();
                    let reply = cache.build(&request, &dest).unwrap();
                    let elapsed = start.elapsed().as_nanos();
                    assert_eq!(reply.status, Status::Hit);
                    assert_eq!(reply.entry.as_ref(), Some(entry));
                    assert_eq!(reply.key.as_ref(), Some(key));
                    assert!(reply.quarantined.is_none());
                    assert_eq!(fingerprints(&request, &reply), products);
                    elapsed
                };
                writeln!(trace, "{scope},{pair},{position},{arm},{elapsed}").unwrap();
            }
        }
    }
    trace.flush().unwrap();
    assert_eq!(fs::read(entry.join("digests.txt")).unwrap(), saved);
    assert_eq!(fs::read_dir(&cache_root).unwrap().flatten().filter(|candidate| candidate.path().is_dir()).count(), 1);
    fs::write(out.join("qualified-key.json"), key.json()).unwrap();
    let mut manifest = fs::File::create(out.join("payload-sha256.txt")).unwrap();
    for (name, digest) in products { writeln!(manifest, "{digest} {name}").unwrap(); }
}
