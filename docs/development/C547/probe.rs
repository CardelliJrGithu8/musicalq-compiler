use std::{fmt::Write, fs, path::Path};

use musicalqcompiler::{
    completion::{Report, EMISSION_UNSUPPORTED},
    emit_native_completion_ring_delay_effect, llvm, module, native,
    plan::{DelayPolicy, Plan}, public::Layout, reference::Evaluator,
};
use musicalqlang::{ir::Program, table_resource::sha256};

fn source(inputs: usize, outputs: usize, rings: bool) -> String {
    let mut source = String::from("processor PlanarCompletion {\n");
    for i in 0..inputs {
        writeln!(source, "    input x{i}: sample;").unwrap();
    }
    for i in 0..outputs {
        writeln!(source, "    output y{i}: sample;").unwrap();
    }
    source.push_str("    state gate: bool = true;\n    param distance: f32 = 3.5;\n");
    source.push_str("    param on_id: f32 = 1.0;\n    param off_id: f32 = 2.0;\n");
    if rings {
        source.push_str("    delay recent: f32[3];\n    delay history: f32[7];\n");
    }
    let mixed = if inputs == 0 {
        "select(gate, 1.0, -1.0)".into()
    } else {
        (0..inputs).map(|i| format!("x{i}")).collect::<Vec<_>>().join(" + ")
    };
    writeln!(source, "    process {{\n        let mixed = {mixed};").unwrap();
    if rings {
        source.push_str("        let prior = tap(recent, 1);\n        let older = tap(history, distance);\n");
    } else {
        source.push_str("        let prior = 0.0;\n        let older = mixed;\n");
    }
    for i in 0..outputs {
        writeln!(source, "        y{i} = ((mixed + older) - prior) + {:.2};", i as f32 * 0.25).unwrap();
    }
    source.push_str("        gate <- !gate;\n");
    if rings {
        source.push_str("        recent <- mixed;\n        history <- prior;\n");
    }
    source.push_str("        completion older > 0.5 && gate, on_id, off_id using on_id, off_id;\n");
    source.push_str("    }\n}\n");
    source
}

fn compile(source: &str) -> Program {
    musicalqlang::compile(source, None).unwrap_or_else(|err| panic!("{err}\n{source}"))
}

fn descriptor(plan: &Plan, rings: bool) -> Vec<u8> {
    let descriptor = module::descriptor(plan).unwrap();
    let words: Vec<u32> = descriptor[module::HEADER_BYTES..].chunks_exact(4)
        .map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect();
    assert_eq!(words[0], 10);
    let channels = plan.channels.as_ref().unwrap();
    let at = 7 + 4 * plan.values.len() + 2 * plan.state_initial.len()
        + plan.parameter_initial.len() + 2 * plan.writes.len();
    let mut tail = vec![1, channels.inputs, channels.outputs.len() as u32];
    tail.extend(channels.outputs.iter().map(|value| *value as u32));
    tail.push(u32::from(rings) * 2);
    for delay in &plan.delays {
        tail.extend([delay.capacity, delay.write.unwrap() as u32]);
    }
    let report = plan.completion.unwrap();
    tail.extend([0, 1, report.complete as u32, report.on_token as u32, report.off_token as u32,
        report.on_parameter as u32, report.off_parameter as u32]);
    assert_eq!(&words[at..], tail);
    assert_eq!(module::llvm_query(&descriptor).unwrap_err(), EMISSION_UNSUPPORTED);
    let mut code = vec![0x90, 0xc3];
    assert_eq!(module::append_native_query(&mut code, &descriptor).unwrap_err(), EMISSION_UNSUPPORTED);
    assert_eq!(code, [0x90, 0xc3]);
    descriptor
}

fn witness(plan: &Plan, inputs: usize, outputs: usize, rings: bool, frames: usize) -> (usize, usize) {
    const DISTANCES: [(f32, usize); 8] = [(3.5, 4), (3.25, 3), (0., 1), (-1., 1), (17., 7), (4.5, 4), (1., 1), (7., 7)];
    let mut actual = Evaluator::new(plan);
    assert_eq!(actual.completion(), Report::default());
    let (mut recent, mut history) = ([0.0f32; 3], [0.0f32; 7]);
    let (mut a, mut b) = (0, 0);
    let mut gate = true;
    let mut token = [1.0f32, 2.0];
    let mut source = [0.0f32; 8];
    let mut destination = [0.0f32; 8];
    let mut positives = 0;
    for frame in 0..frames {
        for (channel, value) in source[..inputs].iter_mut().enumerate() {
            *value = (((frame * (channel + 3) + 2 * channel) % 11) as i32 - 5) as f32 * 0.25;
        }
        let mixed = source[..inputs].iter().copied().reduce(|a, b| a + b)
            .unwrap_or_else(|| if gate { 1.0 } else { -1.0 });
        let (distance, back) = DISTANCES[(frame / 7) % DISTANCES.len()];
        actual.parameters_mut()[0] = distance;
        if frame == 6 {
            actual.parameters_mut()[1] = 4.0; // overwritten by the final write at this frame
            token = [5.0, -3.0];
        } else if frame == 64 {
            token = [-0.0, 8.0];
        } else if frame == frames - 1 {
            token = [7.0, 2.0];
        }
        actual.parameters_mut()[1..].copy_from_slice(&token);
        let (prior, older) = if rings { (recent[(a + 2) % 3], history[(b + 7 - back) % 7]) } else { (0.0, mixed) };
        let flags = 1 | (u32::from(older > 0.5 && gate) << 1);
        actual.tick_channels(plan, &source[..inputs], 48_000.0, &mut destination[..outputs]);
        for (channel, value) in destination[..outputs].iter().enumerate() {
            let expected = ((mixed + older) - prior) + channel as f32 * 0.25;
            assert_eq!(value.to_bits(), expected.to_bits(), "{inputs}->{outputs} ring={rings} frame {frame} plane {channel}");
        }
        assert_eq!(actual.completion().words(), [flags, token[0].to_bits(), token[1].to_bits(), 0]);
        gate = !gate;
        assert_eq!(actual.state()[0].to_bits(), u32::from(gate));
        positives += usize::from(flags == 3);
        if rings {
            recent[a] = mixed;
            history[b] = prior;
            a = (a + 1) % recent.len();
            b = (b + 1) % history.len();
            let mut words = [0; 12];
            words[0] = a as u32;
            words[1..4].copy_from_slice(&recent.map(f32::to_bits));
            words[4] = b as u32;
            words[5..].copy_from_slice(&history.map(f32::to_bits));
            assert_eq!(actual.rings(), words);
        }
    }
    (frames * outputs, positives)
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let mut report = String::new();
    for inputs in 0..=8 {
        for outputs in 1..=8 {
            if inputs <= 1 && outputs == 1 {
                continue;
            }
            for rings in [false, true] {
                let text = source(inputs, outputs, rings);
                let program = compile(&text);
                assert_eq!((program.inputs.len(), program.outputs.len()), (inputs, outputs));
                assert_eq!(program.state_bytes(), if rings { 100 } else { 48 });
                let plan = Plan::lower_planar_completion(&program).unwrap();
                assert_eq!(plan.channels.as_ref().unwrap().inputs as usize, inputs);
                assert_eq!(plan.channels.as_ref().unwrap().outputs.len(), outputs);
                assert_eq!(plan.delays.len(), usize::from(rings) * 2);
                let error = Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap_err();
                assert!(error.contains(if rings { "delay" } else { "channels cannot accompany" }));
                assert_eq!(llvm::emit(&plan).unwrap_err(), EMISSION_UNSUPPORTED);
                assert_eq!(native::encode_f32_ring(&plan).err().unwrap(), EMISSION_UNSUPPORTED);
                assert!(Layout::for_ring_delay_completion(&program).is_err());
                let packet = descriptor(&plan, rings);
                let frames = if matches!((inputs, outputs), (0, 2) | (1, 2) | (2, 1) | (3, 2) | (8, 8)) { 4096 } else { 257 };
                let (pcm, positives) = witness(&plan, inputs, outputs, rings, frames);
                writeln!(report, "{inputs}\t{outputs}\t{}\t{frames}\t{pcm}\t{positives}\t{}",
                         u8::from(rings), sha256(&packet)).unwrap();
                if (inputs, outputs, rings) == (3, 2, true) {
                    let mut invalid = plan.clone();
                    invalid.completion.as_mut().unwrap().complete = plan.output;
                    assert!(invalid.verify().unwrap_err().contains("completion roots"));
                    invalid = plan.clone();
                    invalid.completion.as_mut().unwrap().off_parameter = invalid.completion.unwrap().on_parameter;
                    assert!(invalid.verify().unwrap_err().contains("completion controls"));
                    let changed = compile(&text.replace("tap(history, distance)", "tap(history, distance + 0.5)"));
                    assert_ne!(packet, module::descriptor(&Plan::lower_planar_completion(&changed).unwrap()).unwrap());
                    let mut plain = program.clone();
                    plain.completion = None;
                    assert!(Plan::lower_planar_completion(&plain).is_err());
                    let mut table = program.clone();
                    table.tables.push(musicalqlang::ir::TableResource {
                        id: 0, name: "unused".into(), elements: vec![0],
                    });
                    assert!(Plan::lower_planar_completion(&table).unwrap_err().contains("table-free"));
                    let ordinary = Plan::lower_with_delays(&plain, DelayPolicy::RingAlways).unwrap();
                    assert_eq!(module::identity_version(&ordinary), 7);
                    module::llvm_query(&module::descriptor(&ordinary).unwrap()).unwrap();
                    fs::write(out.join("sidechain-ring.aud"), text).unwrap();
                    fs::write(out.join("sidechain-ring.descriptor"), packet).unwrap();
                }
            }
        }
    }
    let mono = compile(include_str!("ring-effect.aud"));
    assert!(Plan::lower_planar_completion(&mono).is_err());
    for (events, expected) in [
        (false, "ba6289c358f3e11a2f5ac6d19aff11555b72bdb24539f58e81c40b43758363c8"),
        (true, "902ae38b00f58ad4598ef5a283401af163f87a546370f868af9a9933e465c999"),
    ] {
        assert_eq!(sha256(&emit_native_completion_ring_delay_effect(&mono, events).unwrap().object), expected);
    }
    fs::write(out.join("coverage.tsv"), report).unwrap();
}
