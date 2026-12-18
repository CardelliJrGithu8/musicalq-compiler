//! Read-only object inspection; never invokes a compiler, linker, or DLL.
use std::{env, fs, path::Path};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() != 4 { return Err("usage: inspect_public_object <object> <disassembly> <context-bookkeeping-bytes> <report>".into()); }
    let destination = Path::new(&args[3]);
    let report = musicalqcompiler::public::object_diagnostics(&fs::read(&args[0])?, &fs::read_to_string(&args[1])?, args[2].parse()?);
    use std::io::Write;
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(destination)?;
    file.write_all(report.as_bytes())?;
    println!("{}", destination.display()); Ok(())
}
