mod voice_router;

use musicalqlang::{
    accounting, compile,
    host::{write_wav, Module},
};
use std::{env, path::PathBuf};
use voice_router::{render_score, Action, Handle, Router};

#[global_allocator]
static ALLOCATOR: accounting::TrackingAllocator = accounting::TrackingAllocator;

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args == ["--help"] {
        println!("poly-demo DLL OUTPUT.wav [BLOCK=64]\nRender the fixed MusicalQLang polyphonic score at 48000 Hz from a DLL built from examples/musical/polyphonic.aud.");
        return Ok(());
    }
    if !(2..=3).contains(&args.len()) {
        return Err("expected DLL OUTPUT.wav [BLOCK]".into());
    }
    let library = PathBuf::from(&args[0]);
    let output = PathBuf::from(&args[1]);
    if library == output
        || (output.exists() && library.canonicalize().ok() == output.canonicalize().ok())
    {
        return Err("output must differ from the DLL".into());
    }
    let block = args.get(2).map_or(Ok(64), |x| {
        x.parse::<usize>().map_err(|_| "invalid block size")
    })?;
    if !(1..=4096).contains(&block) {
        return Err("block size must be 1..4096".into());
    }
    let source = include_str!("../examples/musical/polyphonic.aud");
    let program =
        compile(source, Some("Polyphonic")).map_err(|e| e.diagnostic("polyphonic.aud", source))?;
    let mut router = Router::<4>::from_program(&program, "Polyphonic.notes")
        .map_err(|e| format!("voice layout: {e:?}"))?;
    let module = unsafe { Module::load(&library) }?;
    let mut instance = module.instance(48000.0, 4096)?;
    instance.check_identity(&program, &library)?;
    let score = [
        (
            0,
            Action::On {
                id: 1,
                pitch: 60.0,
                velocity: 0.75,
            },
        ),
        (
            2400,
            Action::On {
                id: 2,
                pitch: 64.0,
                velocity: 0.625,
            },
        ),
        (
            4800,
            Action::On {
                id: 3,
                pitch: 67.0,
                velocity: 0.5,
            },
        ),
        (
            7200,
            Action::On {
                id: 4,
                pitch: 72.0,
                velocity: 0.5,
            },
        ),
        (9600, Action::Off { id: 1 }),
        (
            10000,
            Action::On {
                id: 5,
                pitch: 76.0,
                velocity: 0.75,
            },
        ),
        (
            12000,
            Action::On {
                id: 6,
                pitch: 79.0,
                velocity: 0.5,
            },
        ),
        (13000, Action::Off { id: 2 }),
        (
            14000,
            Action::Finished(Handle {
                voice: 0,
                id: 1,
                token: 1,
            }),
        ),
        (18000, Action::Off { id: 3 }),
        (24000, Action::Off { id: 4 }),
        (30000, Action::Off { id: 5 }),
        (
            33000,
            Action::On {
                id: 7,
                pitch: 67.0,
                velocity: 0.75,
            },
        ),
        (36000, Action::Off { id: 6 }),
        (42000, Action::Off { id: 7 }),
        (
            48000,
            Action::On {
                id: 8,
                pitch: 72.0,
                velocity: 0.625,
            },
        ),
        (66000, Action::Off { id: 8 }),
        (
            67000,
            Action::Finished(Handle {
                voice: 3,
                id: 8,
                token: 2,
            }),
        ),
        (
            67200,
            Action::On {
                id: 9,
                pitch: 76.0,
                velocity: 0.5,
            },
        ),
        (84000, Action::Off { id: 9 }),
    ];
    let mut samples = vec![0.0; 96000];
    let clear = router.clear();
    let events: Vec<_> = clear.into_iter().flatten().collect();
    for event in events {
        let status = instance.set_param(event.index, event.value);
        if status != 0 {
            return Err(format!("initial notes: status {status}"));
        }
    }
    accounting::begin();
    let result = render_score(&mut instance, &mut router, &score, &mut samples, block);
    let (allocations, frees) = accounting::end();
    result.map_err(|e| format!("score: {e:?}"))?;
    if allocations != 0 || frees != 0 {
        return Err(format!(
            "routing/processing allocated: {allocations}/{frees}"
        ));
    }
    if !samples.iter().all(|x| x.is_finite()) || !samples.iter().any(|x| *x != 0.0) {
        return Err("score must produce finite, nonzero audio".into());
    }
    write_wav(&output, &samples, 48000)?;
    println!("rendered {} frames with block {block}; routing/processing Rust allocations/frees {allocations}/{frees}; {}", samples.len(), output.display());
    Ok(())
}
