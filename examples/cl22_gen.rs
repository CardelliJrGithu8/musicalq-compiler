#[path = "../tests/support/cl22_gen.rs"]
mod cl22_gen;

const USAGE: &str = "usage: cl22_gen SEED [SIZE] [--features]\n       cl22_gen --dir DIR FROM TO [SIZE]   (writes DIR\\SEED.aud for FROM <= SEED < TO, and DIR\\features.txt)";

fn number<T: std::str::FromStr>(text: &str) -> T {
    text.parse().unwrap_or_else(|_| { eprintln!("not a number: {text}\n{USAGE}"); std::process::exit(2) })
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--dir") {
        if args.len() < 4 { eprintln!("{USAGE}"); std::process::exit(2); }
        let dir = std::path::PathBuf::from(&args[1]);
        let (from, to): (u64, u64) = (number(&args[2]), number(&args[3]));
        let size: u32 = args.get(4).map_or(3, |text| number(text));
        std::fs::create_dir_all(&dir).expect("output folder");
        let mut features = String::new();
        for seed in from..to {
            let generated = cl22_gen::generate_with_features(seed, size);
            std::fs::write(dir.join(format!("{seed}.aud")), &generated.source).expect("write source");
            features.push_str(&format!("{seed} {}\n", generated.features.join(" ")));
        }
        std::fs::write(dir.join("features.txt"), features).expect("write features");
        return;
    }
    let numbers: Vec<&String> = args.iter().filter(|arg| !arg.starts_with("--")).collect();
    if numbers.is_empty() { eprintln!("{USAGE}"); std::process::exit(2); }
    let seed: u64 = number(numbers[0]);
    let size: u32 = numbers.get(1).map_or(3, |text| number(text));
    let generated = cl22_gen::generate_with_features(seed, size);
    if args.iter().any(|arg| arg == "--features") { println!("{}", generated.features.join(" ")); }
    else { print!("{}", generated.source); }
}
