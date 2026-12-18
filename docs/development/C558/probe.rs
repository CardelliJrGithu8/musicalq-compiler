use musicalqcompiler::{module, plan::Plan, public, reference::Evaluator};
use musicalqlang::{ir::Program, table_resource::sha256};
use std::{fmt::Write, fs, path::Path};

const STEPS: [f32; 4] = [-0.0, 0.5, -0.25, 0.75];
const TAIL: [f32; 3] = [-0.0, 0.25, -0.5];
const PHASE: [f32; 8] = [0.0, -0.125, 0.125, 0.5, 0.875, 1.0, 1.25, -0.5];

fn source(inputs: usize, outputs: usize) -> String {
    let mut source = String::from("table Steps: f32[4] = [-0.0, 0.5, -0.25, 0.75];\n\
        table Tail: f32[3] = [-0.0, 0.25, -0.5];\nprocessor TableCompletion {\n");
    for lane in 0..inputs { writeln!(source, "    input x{lane}: sample;").unwrap(); }
    for lane in 0..outputs { writeln!(source, "    output y{lane}: sample;").unwrap(); }
    source.push_str("    state cursor: i32 = -3;\n    state gate: bool = true;\n    state held: f32 = 0.0;\n\
        param phase: f32 = 0.125;\n    param on_id: f32 = 1.0;\n    param off_id: f32 = 2.0;\n    process {\n");
    let mix = (0..inputs).map(|lane| format!("x{lane}")).collect::<Vec<_>>().join(" + ");
    writeln!(source, "        let mixed = {};", if inputs == 0 { "0.0" } else { &mix }).unwrap();
    source.push_str("        let clamped = table_read(Tail, cursor);\n\
        let wrapped = table_read_wrap(Steps, cursor);\n\
        let blend = table_lerp_wrap(Steps, cursor, phase);\n\
        let cycle = table_cycle(Tail, phase);\n\
        let observed = (wrapped + blend) + (clamped + cycle);\n");
    for lane in 0..outputs {
        writeln!(source, "        y{lane} = ((mixed + observed) + held) + {:.2};", lane as f32 * 0.25).unwrap();
    }
    source.push_str("        cursor <- cursor + 1;\n        gate <- !gate;\n        held <- clamped;\n\
        completion observed > 0.5 && gate, on_id, off_id using on_id, off_id;\n    }\n}\n");
    source
}

fn compile(text: &str) -> Program {
    musicalqlang::compile(text, None).unwrap_or_else(|error| panic!("{error}\n{text}"))
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    if t <= 0.0 { a } else if t >= 1.0 { b } else { a + (b - a) * t }
}

fn measure(plan: &Plan, inputs: usize, outputs: usize) -> (usize, usize, usize) {
    let mut words = 0;
    let mut positives = 0;
    let mut negative_zero_writes = 0;
    for start in [-9i32, -3, 1, i32::MAX - 2, i32::MIN] {
        let mut seed = plan.clone();
        seed.state_initial[0] = start as u32;
        let mut model = Evaluator::new(&seed);
        let (mut cursor, mut gate, mut held) = (start, true, 0.0f32);
        assert_eq!(model.completion().words(), [0; 4]);
        for frame in 0..128 {
            let mut input = [0.0f32; 8];
            let mut actual = [0.0f32; 8];
            for (lane, value) in input[..inputs].iter_mut().enumerate() {
                *value = (((frame * (lane + 3) + 2 * lane) % 11) as i32 - 5) as f32 * 0.25;
            }
            let mixed = input[..inputs].iter().copied().reduce(|a, b| a + b).unwrap_or(0.0);
            let phase = PHASE[(frame / 3) % PHASE.len()];
            let tokens = if frame < 64 { [1.0f32, 2.0] } else { [4.0, -3.0] };
            model.parameters_mut().copy_from_slice(&[phase, tokens[0], tokens[1]]);
            let clamped = TAIL[cursor.clamp(0, 2) as usize];
            let i = cursor.rem_euclid(4) as usize;
            let wrapped = STEPS[i];
            let blend = lerp(wrapped, STEPS[(i + 1) % 4], phase);
            let t = (phase - phase.floor()) * 3.0;
            let cell = t.floor() as usize;
            let turn = lerp(TAIL[cell], TAIL[(cell + 1) % 3], t - cell as f32);
            let observed = (wrapped + blend) + (clamped + turn);
            let flags = 1 + 2 * u32::from(observed > 0.5 && gate);
            model.tick_channels(&seed, &input[..inputs], 48_000.0, &mut actual[..outputs]);
            for (lane, sample) in actual[..outputs].iter().enumerate() {
                let expected = ((mixed + observed) + held) + lane as f32 * 0.25;
                assert_eq!(sample.to_bits(), expected.to_bits(), "{inputs}x{outputs} start {start} frame {frame} lane {lane}");
            }
            assert_eq!(model.completion().words(), [flags, tokens[0].to_bits(), tokens[1].to_bits(), 0]);
            cursor = cursor.wrapping_add(1);
            gate = !gate;
            held = clamped;
            assert_eq!(model.state().iter().map(|value| value.to_bits()).collect::<Vec<_>>(),
                       [cursor as u32, u32::from(gate), held.to_bits()]);
            words += outputs;
            positives += usize::from(flags == 3);
            negative_zero_writes += usize::from(held.to_bits() == 0x80000000);
        }
    }
    (words, positives, negative_zero_writes)
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let mut inventory = String::new();
    for inputs in 0..=8 {
        for outputs in 1..=8 {
            if inputs <= 1 && outputs == 1 { continue; }
            let text = source(inputs, outputs);
            let program = compile(&text);
            let plan = Plan::lower_planar_table_completion(&program).unwrap();
            let planes = plan.channels.as_ref().unwrap();
            assert_eq!((planes.inputs as usize, planes.outputs.len()), (inputs, outputs));
            assert_eq!(plan.tables, [STEPS.map(f32::to_bits).to_vec(), TAIL.map(f32::to_bits).to_vec()]);
            assert!(plan.delays.is_empty());
            assert!(Plan::lower(&program).is_err() && Plan::lower_planar_completion(&program).is_err());
            assert!(public::lower(&program).is_err());
            for events in [false, true] {
                assert!(musicalqcompiler::emit_llvm_planar_completion(&program, events).is_err());
                assert!(musicalqcompiler::emit_native_planar_completion(&program, events).is_err());
            }
            let descriptor = module::descriptor(&plan).unwrap();
            assert_eq!(module::identity_version(&plan), 10);
            assert!(module::llvm_query(&descriptor).is_err());
            let mut previous = Vec::new();
            assert!(module::append_native_query(&mut previous, &descriptor).is_err() && previous.is_empty());
            let (words, reports, zeroes) = measure(&plan, inputs, outputs);
            writeln!(inventory, "{inputs}\t{outputs}\t{words}\t{reports}\t{zeroes}\t{}", sha256(&descriptor)).unwrap();
            if (inputs, outputs) == (3, 2) {
                let altered = compile(&text.replace("0.25, -0.5]", "0.25, -0.375]"));
                let other = Plan::lower_planar_table_completion(&altered).unwrap();
                assert_eq!(plan.channels, other.channels);
                assert_ne!(module::descriptor(&other).unwrap(), descriptor);
                let delay = text.replace("    process {", "    delay history: f32[3];\n    process {")
                    .replace("cursor <-", "history <- mixed;\n        cursor <-");
                assert!(Plan::lower_planar_table_completion(&compile(&delay)).is_err());
                fs::write(out.join("sidechain-table.aud"), text).unwrap();
                fs::write(out.join("sidechain-table.descriptor"), descriptor).unwrap();
            }
        }
    }
    assert!(Plan::lower_planar_table_completion(&compile(&source(1, 1))).is_err());
    fs::write(out.join("coverage.tsv"), inventory).unwrap();
}
