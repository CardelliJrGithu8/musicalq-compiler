use musicalqcompiler::{module, plan::Plan, reference::Evaluator};
use std::{fs, path::Path};

const SOURCE: &str = r#"
table Wave: f32[3] = [-0.0, 0.25, -0.5];
processor Generator {
    output y: sample;
    state index: i32 = -2;
    param on_id: f32 = 1.0;
    param off_id: f32 = 2.0;
    delay tail: f32[5];
    process {
        let cell = table_read_wrap(Wave, index);
        let history = tap(tail, 3);
        y = cell + history;
        tail <- cell;
        index <- index + 1;
        completion history > 0.0, on_id, off_id using on_id, off_id;
    }
}
"#;

fn main() {
    let out = std::env::args_os().nth(1).unwrap();
    let out = Path::new(&out);
    let program = musicalqlang::compile(SOURCE, None).unwrap();
    let plan = Plan::lower_table_ring_completion_generator(&program).unwrap();
    assert!(plan.channels.is_none() && !plan.has_input);
    assert_eq!(plan.tables, [vec![0x8000_0000, 0x3e80_0000, 0xbf00_0000]]);
    assert_eq!(plan.delays.len(), 1);
    assert_eq!(plan.delays[0].capacity, 5);
    assert_eq!(module::identity_version(&plan), 10);
    assert!(Plan::lower(&program).is_err());
    assert!(Plan::lower_planar_table_ring_completion(&program).is_err());
    assert!(Plan::lower_table_ring_completion_effect(&program).is_err());
    assert!(Plan::lower_ring_delay_completion(&program).is_err());
    let effect = SOURCE.replace("    output y:", "    input x: sample;\n    output y:").replace("cell + history;", "(cell + history) + x;");
    let effect = musicalqlang::compile(&effect, None).unwrap();
    assert!(Plan::lower_table_ring_completion_generator(&effect).is_err());
    assert!(Plan::lower_table_ring_completion_effect(&effect).is_ok());
    for events in [false, true] {
        assert!(musicalqcompiler::emit_llvm_completion_table_ring_effect(&program, events).is_err());
        assert!(musicalqcompiler::emit_native_completion_table_ring_effect(&program, events).is_err());
    }
    fs::write(out.join("generator.aud"), SOURCE).unwrap();
    fs::write(out.join("generator.descriptor"), module::descriptor(&plan).unwrap()).unwrap();

    let mut eligible = 0;
    for seed in [-7i32, -1, 0, i32::MAX - 1, i32::MIN] {
        let mut seeded = plan.clone();
        seeded.state_initial[0] = seed as u32;
        let mut eval = Evaluator::new(&seeded);
        let (mut index, mut head, mut history) = (seed, 0usize, [0.0f32; 5]);
        assert_eq!(eval.completion().words(), [0; 4]);
        for frame in 0..4096 {
            let [on, off] = if frame < 2048 { [1.0f32, 2.0] } else { [3.0, -4.0] };
            eval.parameters_mut().copy_from_slice(&[on, off]);
            let old = history[(head + history.len() - 3) % history.len()];
            let cell = [-0.0f32, 0.25, -0.5][index.rem_euclid(3) as usize];
            let flags = 1 + 2 * u32::from(old > 0.0);
            assert_eq!(eval.tick(&seeded, 123.0, 48_000.0).to_bits(), (cell + old).to_bits());
            assert_eq!(eval.completion().words(), [flags, on.to_bits(), off.to_bits(), 0]);
            history[head] = cell;
            head = (head + 1) % history.len();
            index = index.wrapping_add(1);
            assert_eq!(eval.state()[0].to_bits(), index as u32);
            assert!(eval.rings().into_iter().eq(std::iter::once(head as u32).chain(history.map(f32::to_bits))));
            eligible += u32::from(flags == 3);
        }
    }
    assert!(eligible > 0);
    println!("20480 input-free PCM words, 20480 scalar words, 122880 ring words, 81920 report words, {eligible} eligible reports");
}
