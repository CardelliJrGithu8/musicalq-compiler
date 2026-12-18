mod json;
mod stats;

use json::Json;
use std::collections::BTreeMap;

struct Series {
    variant: String,
    rounds: Vec<f64>,
}

type Key = (String, String, u64, u64);

fn caller(m: &Json) -> String {
    m.get("caller_mode").and_then(Json::text).unwrap_or("ieee").to_string()
}

fn load(path: &str) -> Result<(String, BTreeMap<Key, Vec<Series>>), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let json = Json::parse(&text).map_err(|e| format!("{path}: {e}"))?;
    let schema = json.get("schema").and_then(Json::number).unwrap_or(0.0);
    let mut cells = BTreeMap::new();
    for row in json.get("results").ok_or(format!("{path}: no results"))?.array() {
        let cell = row.get("cell").and_then(Json::text).unwrap_or("steady").to_string();
        let pattern = row.get("pattern").and_then(Json::text).unwrap_or("none").to_string();
        let rate = row.get("sample_rate").and_then(Json::number).unwrap_or(0.0) as u64;
        let frames = row.get("frames").and_then(Json::number).unwrap_or(0.0) as u64;
        let mut by_mode: BTreeMap<String, Vec<Series>> = BTreeMap::new();
        for m in row.get("measurements").map(Json::array).unwrap_or(&[]) {
            let rounds: Vec<f64> = m.get("round_ns_per_frame").map(Json::array).unwrap_or(&[]).iter().filter_map(Json::number).collect();
            let variant = m.get("variant").and_then(Json::text).unwrap_or("?").to_string();
            by_mode.entry(caller(m)).or_default().push(Series { variant, rounds });
        }
        for (mode, series) in by_mode {
            if series.len() >= 2 {
                cells.insert((cell.clone(), format!("{pattern}/{mode}"), rate, frames), series);
            }
        }
    }
    Ok((format!("schema {schema}"), cells))
}

fn main() {
    let mut threshold = 0.02f64;
    let mut files = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--threshold" {
            threshold = args.next().and_then(|v| v.parse().ok()).unwrap_or_else(|| {
                eprintln!("--threshold needs a number (a practical effect as |ln(A/B)|)");
                std::process::exit(2)
            });
        } else {
            files.push(arg);
        }
    }
    if files.is_empty() {
        eprintln!("usage: bench-compare [--threshold LN_RATIO] LAUNCH.json...\nEach file is one launch of `audioc bench`. A is the first measurement of each caller mode in a cell, B the second.");
        std::process::exit(2);
    }
    let mut launches = Vec::new();
    for file in &files {
        match load(file) {
            Ok(launch) => launches.push(launch),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
    println!("bench-compare: {} launches ({}); pre-registered threshold |ln(A/B)| > {threshold}; decision by the exact two-sided sign test over launches at p < 0.05, Wilcoxon signed-rank reported beside it", launches.len(), launches.iter().map(|l| l.0.as_str()).collect::<Vec<_>>().join(", "));
    let keys: Vec<Key> = launches[0].1.keys().cloned().collect();
    let mut pooled: BTreeMap<(String, String, u64), (usize, usize)> = BTreeMap::new();
    for key in &keys {
        let (cell, pattern, rate, frames) = key;
        let mut wins = 0usize;
        let mut total = 0usize;
        let mut ratios = Vec::new();
        let mut effects = Vec::new();
        let mut names = (String::new(), String::new());
        for (_, cells) in &launches {
            let Some(series) = cells.get(key) else { continue };
            let (a, b) = (&series[0], &series[1]);
            names = (a.variant.clone(), b.variant.clone());
            for (x, y) in a.rounds.iter().zip(&b.rounds) {
                total += 1;
                if x < y {
                    wins += 1;
                }
            }
            let (ma, mb) = (stats::median(&a.rounds), stats::median(&b.rounds));
            ratios.push((ma / mb).ln());
            effects.push((ma - mb) * *frames as f64);
        }
        let entry = pooled.entry((cell.clone(), pattern.clone(), *frames)).or_default();
        entry.0 += wins;
        entry.1 += total;
        let positive = ratios.iter().filter(|r| **r > 0.0).count();
        let nonzero = ratios.iter().filter(|r| **r != 0.0).count();
        let sign = stats::sign_test(positive, nonzero);
        let rank = stats::wilcoxon(&ratios);
        let effect = stats::median(&ratios);
        let ns = stats::median(&effects);
        let budget = if *rate > 0 { ns / (*frames as f64 / *rate as f64 * 1e9) } else { f64::NAN };
        let verdict = if sign < 0.05 && effect.abs() > threshold {
            if effect > 0.0 { "B faster" } else { "A faster" }
        } else {
            "not distinguishable"
        };
        println!(
            "cell {cell} {pattern} sr {rate} frames {frames}: A={} B={}; rounds A<B {wins}/{total}; launches A slower in {positive}/{nonzero}, sign p={sign:.4}, Wilcoxon p={rank:.4}; median ln(A/B)={effect:.4}; A-B {ns:.2} ns/call ({:.2e} of the block budget); {verdict}",
            names.0, names.1, budget
        );
    }
    for ((cell, pattern, frames), (wins, total)) in &pooled {
        let shown = if pattern == "none/ieee" { String::new() } else { format!(" {pattern}") };
        println!("{cell}{shown} frames {frames} pooled: A<B in {wins}/{total} rounds");
    }
    let mut fits: BTreeMap<(&str, u64, String), Vec<(f64, f64)>> = BTreeMap::new();
    for (launch, (_, cells)) in launches.iter().enumerate() {
        let mut points: BTreeMap<(&str, u64, String), Vec<(f64, f64)>> = BTreeMap::new();
        for ((cell, pattern, rate, frames), series) in cells {
            let prefix = match (cell.as_str(), pattern.as_str()) {
                ("steady", "none/ieee") => "",
                ("events", "none/ieee") => "events ",
                _ => continue,
            };
            for s in series {
                if !s.rounds.is_empty() {
                    points.entry((prefix, *rate, s.variant.clone())).or_default().push((*frames as f64, stats::median(&s.rounds) * *frames as f64));
                }
            }
        }
        for ((prefix, rate, variant), p) in points {
            if p.len() >= 2 {
                let (intercept, slope, residual) = stats::fit(&p);
                println!("fit {prefix}{rate} {variant} intercept {intercept:.2} ns/call slope {slope:.3} ns/frame max|resid| {residual:.2} ns over {} block sizes up to {} frames (launch {})", p.len(), p.iter().map(|q| q.0).fold(0.0, f64::max), launch + 1);
                fits.entry((prefix, rate, variant)).or_default().push((intercept, slope));
            }
        }
    }
    for ((prefix, rate, variant), values) in fits {
        let intercepts: Vec<f64> = values.iter().map(|v| v.0).collect();
        let slopes: Vec<f64> = values.iter().map(|v| v.1).collect();
        println!("fit {prefix}{rate} {variant} median over {} launches: intercept {:.2} ns/call slope {:.3} ns/frame", values.len(), stats::median(&intercepts), stats::median(&slopes));
    }
}
