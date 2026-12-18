use std::{env, fs, process::Command};

fn configured_rustflags(config: &str) -> Vec<String> {
    let Some(start) = config.find("rustflags") else {
        return Vec::new();
    };
    let list = &config[start..];
    let (Some(open), Some(close)) = (list.find('['), list.find(']')) else {
        return Vec::new();
    };
    list[open + 1..close]
        .split('"')
        .skip(1)
        .step_by(2)
        .map(String::from)
        .collect()
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=.cargo/config.toml");
    for name in [
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_BUILD_RUSTFLAGS",
        "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS",
        "RUSTC",
    ] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let flags = env::var("CARGO_ENCODED_RUSTFLAGS").unwrap_or_default();
    let configured = fs::read_to_string(".cargo/config.toml")
        .map(|config| configured_rustflags(&config))
        .unwrap_or_default();
    println!("cargo:rustc-env=MUSICALQLANG_RUSTFLAGS={flags}");
    println!(
        "cargo:rustc-env=MUSICALQLANG_CONFIGURED_RUSTFLAGS={}",
        configured.join("\u{1f}")
    );
    let rustc = env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    let verbose = Command::new(rustc)
        .arg("-vV")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    for (key, name) in [
        ("release:", "MUSICALQLANG_RUSTC_RELEASE"),
        ("commit-hash:", "MUSICALQLANG_RUSTC_COMMIT"),
        ("LLVM version:", "MUSICALQLANG_RUSTC_LLVM"),
    ] {
        let value = verbose
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .map_or("unknown", str::trim);
        println!("cargo:rustc-env={name}={value}");
    }
}
