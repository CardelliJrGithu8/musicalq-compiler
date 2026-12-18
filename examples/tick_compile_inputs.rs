use musicalqcompiler::{compile, llvm::{self, Literals, Options}, module};
use std::{fs, path::PathBuf};

fn main() {
    let out = PathBuf::from(std::env::args_os().nth(1).expect("output directory required"));
    let poly = include_str!("../docs/development/C013/poly.aud");
    assert_eq!(poly.matches("voices v: Voice[8];").count(), 1);
    let poly16 = poly.replace("voices v: Voice[8];", "voices v: Voice[16];");
    for (name, source, entry) in [
        ("short", include_str!("../docs/development/C014/held-out.aud"), None),
        ("poly8", poly, Some("Poly")), ("poly16", poly16.as_str(), Some("Poly")),
    ] {
        let dir = out.join(name); fs::create_dir_all(&dir).unwrap();
        let plan = compile(source, entry).unwrap();
        fs::write(dir.join("source.aud"), source).unwrap();
        fs::write(dir.join("plan.txt"), plan.dump()).unwrap();
        let descriptor = module::descriptor(&plan).unwrap();
        fs::write(dir.join("descriptor.bin"), &descriptor).unwrap();
        for (label, enabled) in [("off", false), ("on", true)] {
            let ir = llvm::emit_with_options(&plan, Options { literals: Literals::Legacy, tick_noimplicitfloat: enabled }).unwrap();
            let start = ir.find("define float @mq_tick_v1").unwrap();
            let end = ir[start..].find("\n}\n").unwrap() + start + 3;
            let tick = format!("{}{}", &ir[..start], &ir[start..end]);
            fs::write(dir.join(format!("tick-{label}.ll")), tick).unwrap();
            fs::write(dir.join(format!("{label}.ll")), ir + &module::llvm_query(&descriptor).unwrap()).unwrap();
        }
        fs::write(dir.join("shape.json"), format!("{{\"values\":{},\"states\":{},\"parameters\":{},\"literal_policy\":\"legacy\"}}\n",
            plan.values.len(), plan.state_initial.len(), plan.parameter_initial.len())).unwrap();
    }
}
