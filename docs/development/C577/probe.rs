use musicalqcompiler::{module, plan::Plan, reference::Evaluator};

const SOURCE: &str = r#"
table Step: f32[3] = [-0.0, 0.5, -0.25];
processor Mono {
    input x: sample;
    output y: sample;
    state index: i32 = -1;
    param distance: f32 = 1.5;
    param on_id: f32 = 1.0;
    param off_id: f32 = 2.0;
    delay recent: f32[4];
    delay tail: f32[3];
    process {
        let cell = table_read_wrap(Step, index);
        let old = tap(recent, distance);
        let older = tap(tail, 3);
        y = (x + old) - older;
        recent <- cell;
        tail <- old;
        index <- index + 1;
        completion old > older, on_id, off_id using on_id, off_id;
    }
}
"#;

fn compile(source: &str) -> musicalqlang::ir::Program {
    musicalqlang::compile(source, None).unwrap()
}

fn main() {
    let program = compile(SOURCE);
    let plan = Plan::lower_table_ring_completion_effect(&program).unwrap();
    plan.verify().unwrap();
    assert!(plan.channels.is_none() && plan.has_input);
    assert_eq!(plan.tables, [vec![0x8000_0000, 0x3f00_0000, 0xbe80_0000]]);
    assert_eq!(plan.delays.iter().map(|delay| delay.capacity).collect::<Vec<_>>(), [4, 3]);
    assert_eq!(module::identity_version(&plan), 10);
    let descriptor = module::descriptor(&plan).unwrap();
    let changed = compile(&SOURCE.replace("0.5, -0.25", "0.75, -0.25"));
    let changed = Plan::lower_table_ring_completion_effect(&changed).unwrap();
    assert_ne!(descriptor, module::descriptor(&changed).unwrap());

    let synth = compile(&SOURCE.replace("    input x: sample;\n", "").replace("x + old", "0.0 + old"));
    assert!(Plan::lower_table_ring_completion_effect(&synth).is_err());
    let no_completion = compile(&SOURCE.replace("        completion old > older, on_id, off_id using on_id, off_id;\n", ""));
    assert!(Plan::lower_table_ring_completion_effect(&no_completion).is_err());
    assert!(Plan::lower(&program).is_err());
    assert!(Plan::lower_ring_delay_completion(&program).is_err());
    assert!(Plan::lower_planar_table_ring_completion(&program).is_err());
    for events in [false, true] {
        assert!(musicalqcompiler::emit_native_completion_ring_delay_effect(&program, events).is_err());
        assert!(musicalqcompiler::emit_llvm_completion_ring_delay_effect(&program, events).is_err());
        assert!(musicalqcompiler::emit_native_completion_legacy_table_effect(&program, events).is_err());
        assert!(musicalqcompiler::emit_llvm_completion_legacy_table_effect(&program, events).is_err());
    }

    let mut eligible = 0;
    let mut negative_zero = 0;
    for seed in [-7i32, -1, 0, i32::MAX - 1, i32::MIN] {
        let mut plan = plan.clone();
        plan.state_initial[0] = seed as u32;
        let mut eval = Evaluator::new(&plan);
        let (mut recent, mut tail) = ([0.0f32; 4], [0.0f32; 3]);
        let (mut recent_head, mut tail_head) = (0, 0);
        let mut index = seed;
        assert_eq!(eval.completion().words(), [0; 4]);
        let distances = [(0.0, 1), (1.5, 2), (2.5, 2), (3.5, 4), (99.0, 4), (-1.0, 1)];
        for sample in 0..4096 {
            let (distance, offset) = distances[(sample / 5) % distances.len()];
            let [on, off] = if sample < 2048 { [1.0f32, 2.0] } else { [3.0, -4.0] };
            eval.parameters_mut().copy_from_slice(&[distance, on, off]);
            let input = (sample % 11) as f32 * 0.25 - 1.0;
            let old = recent[(recent_head + recent.len() - offset) % recent.len()];
            let older = tail[tail_head];
            let flags = 1 + 2 * u32::from(old > older);
            assert_eq!(eval.tick(&plan, input, 48_000.0).to_bits(), ((input + old) - older).to_bits());
            assert_eq!(eval.completion().words(), [flags, on.to_bits(), off.to_bits(), 0]);

            let cell = [-0.0f32, 0.5, -0.25][index.rem_euclid(3) as usize];
            recent[recent_head] = cell;
            tail[tail_head] = old;
            recent_head = (recent_head + 1) % recent.len();
            tail_head = (tail_head + 1) % tail.len();
            index = index.wrapping_add(1);
            assert_eq!(eval.state()[0].to_bits(), index as u32);
            let words = std::iter::once(recent_head as u32).chain(recent.map(f32::to_bits))
                .chain(std::iter::once(tail_head as u32)).chain(tail.map(f32::to_bits));
            assert!(eval.rings().into_iter().eq(words), "seed {seed}, sample {sample}");
            eligible += u32::from(flags == 3);
            negative_zero += u32::from(cell.to_bits() == 0x8000_0000);
        }
    }
    assert!(eligible > 0 && negative_zero > 0);
    println!("20480 PCM words, 20480 scalar words, 184320 ring words, 81920 report words, {eligible} eligible and {negative_zero} negative zero writes");
}
