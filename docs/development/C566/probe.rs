use musicalqcompiler::{module, plan::Plan, public, reference::Evaluator};
use musicalqlang::table_resource::sha256;
use std::{fmt::Write, fs, path::Path};

#[allow(dead_code)]
mod fixture {
    include!("reference-probe.rs");

    pub fn text(inputs: usize, outputs: usize) -> String {
        let mut text = source(inputs, outputs);
        let edits = [
            ("    process {", "    delay history: f32[7];\n    delay feedback: f32[4];\n    param distance: f32 = 3.5;\n    process {"),
            ("let observed = (wrapped + blend) + (clamped + cycle);",
             "let observed = (wrapped + blend) + (clamped + cycle);\n        let back = tap(history, distance);\n        let old_feedback = tap(feedback, 4);\n        let composed = (observed + back) - old_feedback;"),
            ("cursor <- cursor + 1;", "history <- clamped;\n        feedback <- back;\n        cursor <- cursor + 1;"),
            ("completion observed > 0.5", "completion composed > 0.5"),
        ];
        for (before, after) in edits {
            assert_eq!(text.matches(before).count(), 1);
            text = text.replace(before, after);
        }
        assert_eq!(text.matches("mixed + observed").count(), outputs);
        text.replace("mixed + observed", "mixed + composed")
    }

    pub fn table_only(inputs: usize, outputs: usize) -> String { source(inputs, outputs) }
}

const STEPS: [f32; 4] = [-0.0, 0.5, -0.25, 0.75];
const TAIL: [f32; 3] = [-0.0, 0.25, -0.5];
const AUTOMATION: [(f32, f32, usize); 8] = [
    (0.0, 0.0, 1), (-0.125, 1.5, 2), (0.125, 2.5, 2), (0.5, 3.5, 4),
    (0.875, 8.0, 7), (1.0, -3.0, 1), (1.25, 5.5, 6), (-0.5, 3.0, 3),
];

fn lerp(first: f32, second: f32, fraction: f32) -> f32 {
    if fraction <= 0.0 { first } else if fraction >= 1.0 { second }
    else { first + (second - first) * fraction }
}

#[derive(Default)]
struct Counts {
    pcm: usize,
    state: usize,
    ring: usize,
    report: usize,
    eligible: usize,
    signed_zero: usize,
}

fn compare(plan: &Plan, inputs: usize, outputs: usize, counts: &mut Counts) {
    for start in [-9i32, -3, 1, i32::MAX - 2, i32::MIN] {
        let mut seed = plan.clone();
        seed.state_initial[0] = start as u32;
        let mut eval = Evaluator::new(&seed);
        let (mut cursor, mut gate, mut held) = (start, true, 0.0f32);
        let (mut history, mut feedback) = ([0.0f32; 7], [0.0f32; 4]);
        let (mut head, mut feedback_head) = (0usize, 0usize);
        assert_eq!(eval.completion().words(), [0; 4]);
        for frame in 0..128 {
            let (phase, distance, back_count) = AUTOMATION[(frame / 3) % AUTOMATION.len()];
            let tokens = if frame < 64 { [1.0f32, 2.0f32] } else { [4.0f32, -3.0f32] };
            eval.parameters_mut().copy_from_slice(&[phase, tokens[0], tokens[1], distance]);
            let mut input = [0.0f32; 8];
            for (lane, value) in input[..inputs].iter_mut().enumerate() {
                *value = (((frame * (lane + 3) + 2 * lane) % 11) as i32 - 5) as f32 * 0.25;
            }
            let mixed = input[..inputs].iter().copied().reduce(|a, b| a + b).unwrap_or(0.0);
            let clamped = TAIL[cursor.clamp(0, 2) as usize];
            let at = cursor.rem_euclid(4) as usize;
            let wrapped = STEPS[at];
            let blend = lerp(wrapped, STEPS[(at + 1) % 4], phase);
            let position = (phase - phase.floor()) * 3.0;
            let cell = position as usize;
            let cycle = lerp(TAIL[cell], TAIL[(cell + 1) % 3], position - cell as f32);
            let back = history[(head + history.len() - back_count) % history.len()];
            let old_feedback = feedback[feedback_head];
            let composed = (((wrapped + blend) + (clamped + cycle)) + back) - old_feedback;
            let flags = 1 + 2 * u32::from(composed > 0.5 && gate);

            let mut actual = [0.0f32; 8];
            eval.tick_channels(&seed, &input[..inputs], 48_000.0, &mut actual[..outputs]);
            for (lane, sample) in actual[..outputs].iter().enumerate() {
                let expected = ((mixed + composed) + held) + lane as f32 * 0.25;
                assert_eq!(sample.to_bits(), expected.to_bits(), "{inputs}x{outputs} seed {start} frame {frame} lane {lane}");
            }
            assert_eq!(eval.completion().words(), [flags, tokens[0].to_bits(), tokens[1].to_bits(), 0]);
            cursor = cursor.wrapping_add(1);
            gate = !gate;
            held = clamped;
            history[head] = clamped;
            feedback[feedback_head] = back;
            head = (head + 1) % history.len();
            feedback_head = (feedback_head + 1) % feedback.len();
            assert_eq!(eval.state().iter().map(|word| word.to_bits()).collect::<Vec<_>>(),
                       [cursor as u32, u32::from(gate), held.to_bits()]);
            let ring = std::iter::once(head as u32).chain(history.map(f32::to_bits))
                .chain(std::iter::once(feedback_head as u32)).chain(feedback.map(f32::to_bits));
            assert!(eval.rings().into_iter().eq(ring), "{inputs}x{outputs} seed {start} frame {frame} ring state");
            counts.pcm += outputs;
            counts.state += 3;
            counts.ring += 13;
            counts.report += 4;
            counts.eligible += usize::from(flags == 3);
            counts.signed_zero += usize::from(clamped.to_bits() == 0x8000_0000);
        }
    }
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let mut inventory = String::new();
    let mut totals = Counts::default();
    for inputs in 0..=8 {
        for outputs in 1..=8 {
            if inputs <= 1 && outputs == 1 { continue; }
            let source = fixture::text(inputs, outputs);
            let program = musicalqlang::compile(&source, None).unwrap();
            let plan = Plan::lower_planar_table_ring_completion(&program).unwrap();
            let channels = plan.channels.as_ref().unwrap();
            assert_eq!((channels.inputs as usize, channels.outputs.len()), (inputs, outputs));
            assert_eq!(plan.tables, [STEPS.map(f32::to_bits).to_vec(), TAIL.map(f32::to_bits).to_vec()]);
            assert_eq!(plan.delays.iter().map(|delay| delay.capacity).collect::<Vec<_>>(), [7, 4]);
            assert!(plan.delays.iter().all(|delay| delay.write.is_some()));
            assert!(Plan::lower_planar_table_completion(&program).is_err());
            assert!(Plan::lower_planar_completion(&program).is_err() && public::lower(&program).is_err());
            for events in [false, true] {
                assert!(musicalqcompiler::emit_llvm_planar_table_completion(&program, events).is_err());
                assert!(musicalqcompiler::emit_native_planar_table_completion(&program, events).is_err());
            }
            let descriptor = module::descriptor(&plan).unwrap();
            assert_eq!(module::identity_version(&plan), 10);
            assert!(module::llvm_query(&descriptor).is_err());
            let mut counts = Counts::default();
            compare(&plan, inputs, outputs, &mut counts);
            assert!(counts.eligible > 0 && counts.signed_zero > 0);
            totals.pcm += counts.pcm;
            totals.state += counts.state;
            totals.ring += counts.ring;
            totals.report += counts.report;
            totals.eligible += counts.eligible;
            totals.signed_zero += counts.signed_zero;
            writeln!(inventory, "{inputs}\t{outputs}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                counts.pcm, counts.state, counts.ring, counts.report, counts.eligible, counts.signed_zero,
                sha256(&descriptor)).unwrap();
            if (inputs, outputs) == (3, 2) {
                fs::write(out.join("sidechain-table-ring.aud"), source).unwrap();
                fs::write(out.join("sidechain-table-ring.descriptor"), descriptor).unwrap();
            }
        }
    }
    let no_ring = musicalqlang::compile(&fixture::table_only(3, 2), None).unwrap();
    assert!(Plan::lower_planar_table_ring_completion(&no_ring).is_err());
    let mono = musicalqlang::compile(&fixture::text(1, 1), None).unwrap();
    assert!(Plan::lower_planar_table_ring_completion(&mono).is_err());
    assert_eq!((totals.pcm, totals.state, totals.ring, totals.report), (206080, 134400, 582400, 179200));
    fs::write(out.join("coverage.tsv"), inventory).unwrap();
    println!("{} PCM, {} state, {} ring and {} report words across 70 geometries",
        totals.pcm, totals.state, totals.ring, totals.report);
}
