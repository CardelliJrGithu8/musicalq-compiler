use super::*;
use std::io::{BufWriter, Write};

const GAIN: &str = include_str!("../../examples/gain.aud");

// The C306 constructor sequence, using the same observation implementation and
// executable as the revised sequence so the timed difference is the extra read.
fn prior(root: &Path) -> Result<Cache> {
    fs::create_dir_all(root).map_err(|e| format!("cache: cannot create {}: {e}", root.display()))?;
    plain_directory(root)?;
    let canonical = fs::canonicalize(root).map_err(|e| format!("cache: {}: {e}", root.display()))?;
    let live = LiveToolInputs::capture()?;
    let memo_off = std::env::var_os(MEMO_SWITCH).is_some_and(|value| value.eq_ignore_ascii_case("off"));
    let identity = if memo_off { Identity::current()? } else { Identity::current_memoized(&canonical)? };
    if LiveToolInputs::capture()? != live {
        return Err("cache: tool inputs changed during identity capture".into());
    }
    let mut cache = Cache::open(&canonical, identity)?;
    cache.live = Some(live);
    Ok(cache)
}

#[test]
#[ignore = "Requires the bounded C307 measurement plan"]
fn paired_prior_and_observed_cache_constructor() {
    let out = PathBuf::from(std::env::var_os("MUSICALQ_C307_OUT").expect("exclusive C307 output root"));
    assert!(out.is_absolute());
    fs::create_dir(&out).unwrap();
    let root = out.join("cache");
    fs::create_dir(&root).unwrap();
    let root = fs::canonicalize(root).unwrap();
    assert_eq!(std::env::var(MEMO_SWITCH).as_deref(), Ok("on"));
    assert!(std::env::var_os(PHASES_SWITCH).is_none());

    let compiled = crate::compile(GAIN, None).unwrap();
    let request = Request::Internal {
        plan: &compiled, backend: Backend::Native, opt: 3, delays: DelayPolicy::Fixed,
        options: llvm::Options::default(), divisions: llvm::IntervalDivisions::Legacy, factory: Factory::Plain,
    };
    let seeded = Cache::current(&root).unwrap();
    let key = seeded.key(&request).unwrap();
    let memo = fs::read(root.join(MEMO)).unwrap();
    let verify = |cache: Cache| {
        assert_eq!(cache.identity().tool_source, "tool identities: 4 of 4 from the memo (read)");
        assert_eq!(cache.key(&request).unwrap(), key);
    };

    let mut trace = BufWriter::new(fs::File::create(out.join("timings.csv")).unwrap());
    writeln!(trace, "scope,pair,position,arm,elapsed_ns").unwrap();
    for (scope, pairs, control) in [("constructor", 48, false), ("constructor-control", 16, true)] {
        verify(prior(&root).unwrap());
        verify(Cache::current(&root).unwrap());
        for pair in 0..pairs {
            for position in 0..2 {
                let second_arm = (pair + position) % 2 != 0;
                let arm = match (second_arm, control) {
                    (false, _) => "prior",
                    (true, true) => "prior-b",
                    (true, false) => "current",
                };
                let start = Instant::now();
                let opened = if second_arm && !control { Cache::current(&root) } else { prior(&root) };
                let elapsed = start.elapsed().as_nanos();
                verify(opened.unwrap());
                writeln!(trace, "{scope},{pair},{position},{arm},{elapsed}").unwrap();
            }
        }
    }
    trace.flush().unwrap();
    assert_eq!(fs::read(root.join(MEMO)).unwrap(), memo);
    fs::write(out.join("qualified-key.json"), key.json()).unwrap();
}
