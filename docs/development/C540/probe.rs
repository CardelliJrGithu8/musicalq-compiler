use std::{fs, path::Path};

use musicalqcompiler::{completion::EMISSION_UNSUPPORTED, llvm, module, native, plan::{DelayPolicy, Plan},
    public::Layout, reference::Evaluator};

fn words(bytes: &[u8]) -> Vec<u32> {
    assert_eq!(bytes.len() % 4, 0);
    bytes.chunks_exact(4).map(|word| u32::from_le_bytes(word.try_into().unwrap())).collect()
}

fn witness(plan: &Plan, expected: &[u32]) -> usize {
    assert_eq!(expected.len(), 32768 * 17);
    let mut positive = 0;
    for batch in expected.chunks_exact(4096 * 17) {
        let mut actual = Evaluator::new(plan);
        let mut parameters = [1.0f32, 2.0];
        for (frame, row) in batch.chunks_exact(17).enumerate() {
            if frame == 6 || frame == 4095 {
                parameters = if frame == 6 { [5.0, -3.0] } else { [7.0, 8.0] };
            }
            actual.parameters_mut()[0] = f32::from_bits(row[1]);
            actual.parameters_mut()[1..].copy_from_slice(&parameters);
            assert_eq!(actual.tick(plan, f32::from_bits(row[0]), 48000.).to_bits(), row[2]);
            assert_eq!(actual.completion().words(), [row[3], parameters[0].to_bits(), parameters[1].to_bits(), 0]);
            assert_eq!(actual.state()[0].to_bits(), row[4]);
            assert_eq!(actual.rings(), &row[5..]);
            positive += usize::from(row[3] == 3);
        }
    }
    assert!(positive > 0);
    positive
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    assert_eq!(args.len(), 2);
    let out = Path::new(&args[1]);
    let program = musicalqlang::compile(include_str!("ring-effect.aud"), None).unwrap();
    let plan = Plan::lower_ring_delay_completion(&program).unwrap();
    assert_eq!(module::identity_version(&plan), 10);
    assert_eq!(plan.ring_words(), 12);
    let report = plan.report_offset().unwrap();
    assert_eq!(u64::from(report) + 16, plan.ring_head_offset(0));
    assert_eq!(plan.ring_head_offset(1) - plan.ring_head_offset(0), 16);
    let packet = module::descriptor(&plan).unwrap();
    let header = words(&packet[..module::HEADER_BYTES]);
    assert_eq!((header[1] as usize, header[13] as usize), (packet.len(), packet.len()-module::HEADER_BYTES));
    assert_eq!(header[4] as usize, plan.context_words());
    let identity = words(&packet[module::HEADER_BYTES..]);
    assert_eq!(identity[0], 10);
    let c = plan.completion.unwrap();
    let ring_section = 7 + 4*plan.values.len() + 2*plan.state_initial.len()
        + plan.parameter_initial.len() + 2*plan.writes.len();
    assert_eq!(&identity[ring_section..], &[0, 2, 3, plan.delays[0].write.unwrap() as u32,
        7, plan.delays[1].write.unwrap() as u32, 0, 1, c.complete as u32,
        c.on_token as u32, c.off_token as u32, c.on_parameter as u32, c.off_parameter as u32]);
    assert_eq!(module::llvm_query(&packet).unwrap_err(), EMISSION_UNSUPPORTED);
    let mut code = vec![0x90, 0xc3];
    let before = code.clone();
    assert_eq!(module::append_native_query(&mut code, &packet).unwrap_err(), EMISSION_UNSUPPORTED);
    assert_eq!(code, before);
    assert_eq!(llvm::emit(&plan).unwrap_err(), EMISSION_UNSUPPORTED);
    assert_eq!(native::encode_f32_ring(&plan).err().unwrap(), EMISSION_UNSUPPORTED);
    assert!(Layout::new_ssa(&program, &plan).unwrap_err().contains("delay"));
    assert!(Plan::lower_with_delays(&program, DelayPolicy::RingAlways).unwrap_err().contains("delay"));
    assert!(Layout::for_fixed_delay_completion(&program).unwrap_err().contains("delay"));
    let mut invalid = plan.clone();
    invalid.completion.as_mut().unwrap().complete = plan.output;
    assert!(invalid.verify().unwrap_err().contains("completion roots"));

    let mut control = program.clone();
    control.completion = None;
    let ring_only = Plan::lower_with_delays(&control, DelayPolicy::RingAlways).unwrap();
    assert_eq!(module::identity_version(&ring_only), 6);
    assert_eq!(module::descriptor(&ring_only).unwrap(), include_bytes!("ordinary-ring.descriptor"));
    let fixed = musicalqlang::compile(include_str!("delay-effect.aud"), None).unwrap();
    let (fixed_plan, fixed_layout) = Layout::for_fixed_delay_completion(&fixed).unwrap();
    fixed_layout.verify_program(&fixed, &fixed_plan).unwrap();
    assert_eq!(module::identity_version(&fixed_plan), 5);
    assert_eq!(module::descriptor(&fixed_plan).unwrap(), include_bytes!("fixed.descriptor"));
    let table = Plan::lower(&musicalqlang::compile(include_str!("table_effect.aud"), None).unwrap()).unwrap();
    assert_eq!(module::identity_version(&table), 8);
    assert_eq!(module::descriptor(&table).unwrap(), include_bytes!("table.descriptor"));

    let expected = words(include_bytes!("reference.bin"));
    let positives = witness(&plan, &expected);
    fs::write(out.join("processor.descriptor"), packet).unwrap();
    fs::write(out.join("positive-frames.txt"), format!("{positives}\n")).unwrap();
}
