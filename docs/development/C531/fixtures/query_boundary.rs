use std::{fs, path::Path};

use musicalqcompiler::{module, plan::Plan};

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 3);
    let mode = &args[1];
    assert!(mode == "before" || mode == "after");
    let output = Path::new(&args[2]);
    let incoming = include_str!("incoming.aud");
    let table = include_str!("table_effect.aud");
    let v9 = table.replace("x + cell + held", "abs(x + cell + held)");
    assert_ne!(table, v9);
    for (revision, source) in [(5, incoming), (8, table), (9, v9.as_str())] {
        let program = musicalqlang::compile(source, None).unwrap();
        for completion in [true, false] {
            let mut program = program.clone();
            if !completion {
                program.completion = None;
            }
            let plan = Plan::lower(&program).unwrap();
            let version = module::identity_version(&plan);
            if completion || revision != 5 {
                assert_eq!(version, revision);
            }
            let descriptor = module::descriptor(&plan).unwrap();
            let llvm = module::llvm_query(&descriptor);
            let mut bytes = vec![0x90, 0x90, 0xc3];
            let native = module::append_native_query(&mut bytes, &descriptor);
            let refuse = completion && (revision == 5 || mode == "after");
            if refuse {
                assert_eq!(llvm.err().as_deref(), Some(musicalqcompiler::completion::EMISSION_UNSUPPORTED));
                assert_eq!(native.err().as_deref(), Some(musicalqcompiler::completion::EMISSION_UNSUPPORTED));
                assert_eq!(bytes, [0x90, 0x90, 0xc3]);
            } else {
                assert!(llvm.is_ok());
                let at = native.unwrap() as usize;
                assert_eq!(&bytes[at+8..], descriptor.as_slice());
                fs::write(output.join(format!("v{revision}-{completion}.ll")), llvm.unwrap()).unwrap();
                fs::write(output.join(format!("v{revision}-{completion}.bin")), bytes).unwrap();
            }
            fs::write(output.join(format!("v{revision}-{completion}.descriptor")), descriptor).unwrap();
            println!("{version} completion={completion}: {}", if refuse { "refused" } else { "accepted" });
        }
    }
}
