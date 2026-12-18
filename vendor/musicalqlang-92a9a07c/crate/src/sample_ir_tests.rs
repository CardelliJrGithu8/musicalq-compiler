use super::{Node, Op, Program, Rate, SampleAddress, SampleBankShape, Type, Value};
use crate::backend::{admit_native, native_shape_supported, Backend, Llvm, LlvmPerFrame};
use crate::control_skip::Plan;

fn add(program: &mut Program, op: Op, ty: Type, rate: Rate) -> usize {
    let index = program.nodes.len();
    program.nodes.push(Node { op, ty, rate, span: Default::default(), owner: None });
    index
}

fn sample_program(address: SampleAddress) -> Program {
    let mut program = crate::compile("processor Main { output y: sample; process { y = 0.0; } }", None).unwrap();
    program.sample_bank = SampleBankShape::new(2, 3);
    let index = add(&mut program, Op::Constant(Value::I32(i32::MIN)), Type::I32, Rate::Constant);
    let read = add(&mut program, Op::SampleRead { lane: 1, index, address }, Type::F32, Rate::Sample);
    program.outputs[0].node = read;
    program
}

#[test]
fn j011_sample_shape_uses_the_reviewed_wire_values() {
    assert_eq!(SampleBankShape::new(2, 3).unwrap().query_words(), [1, 32, 2, 1, 4, 1, 3, 0]);
    for (lanes, mask) in [(0, 1), (2, 0), (2, 4), (2, 0x8000_0001)] {
        assert!(SampleBankShape::new(lanes, mask).is_none());
    }
    assert_ne!(SampleBankShape::new(2, 1), SampleBankShape::new(2, 2));
    assert_ne!(SampleBankShape::new(1, 3), SampleBankShape::new(2, 3));
}

#[test]
fn j011_read_requires_its_declared_lane_mode_and_typed_input() {
    let program = sample_program(SampleAddress::Wrap);
    program.verify().unwrap();
    for shape in [None, SampleBankShape::new(1, 3), SampleBankShape::new(2, 1)] {
        let mut changed = program.clone();
        changed.sample_bank = shape;
        assert!(changed.verify().unwrap_err().message.contains("declared lane"));
    }
    let read = program.outputs[0].node;
    let index = program.nodes[read].op.deps()[0];
    let mut wrong_index = program.clone();
    wrong_index.nodes[index].ty = Type::F32;
    wrong_index.nodes[index].op = Op::Constant(Value::F32(0.0));
    assert!(wrong_index.verify().unwrap_err().message.contains("earlier i32 index"));
    let mut wrong_result = program.clone();
    wrong_result.nodes[read].ty = Type::I32;
    assert!(wrong_result.verify().is_err());
    let mut wrong_rate = program.clone();
    wrong_rate.nodes[read].rate = Rate::Prepare;
    assert!(wrong_rate.verify().is_err());
}

#[test]
fn j011_constant_index_remains_a_scheduled_sample_read_and_remaps_after_dce() {
    let mut program = sample_program(SampleAddress::Clamp);
    program.fold_constants().unwrap();
    assert_eq!(program.eliminate_dead().unwrap(), 1);
    let read = program.outputs[0].node;
    assert_eq!(read, 1);
    assert!(matches!(program.nodes[read].op, Op::SampleRead { lane: 1, index: 0, address: SampleAddress::Clamp }));
    assert_eq!(program.nodes[read].rate, Rate::Sample);
    let plan = Plan::new(&program);
    assert_eq!(plan.order, [0, 1]);
    assert_eq!(plan.rate(read), Rate::Sample);
    assert!(program.dump().contains("sample-bank query=[1, 32, 2, 1, 4, 1, 3, 0]"));
    let mut wrapped = sample_program(SampleAddress::Wrap);
    wrapped.fold_constants().unwrap();
    wrapped.eliminate_dead().unwrap();
    assert_eq!(program.dump().replace("address: Clamp", "address: Wrap"), wrapped.dump());
    let mut different_shape = program.clone();
    different_shape.sample_bank = SampleBankShape::new(3, 3);
    different_shape.verify().unwrap();
    assert_eq!(program.state_bytes(), different_shape.state_bytes());
    assert_ne!(program.dump(), different_shape.dump());
}

#[test]
fn j011_dead_read_preserves_shape_and_ordinary_native_routes_refuse_before_write() {
    let mut program = sample_program(SampleAddress::Clamp);
    program.outputs[0].node = 0;
    assert_eq!(program.eliminate_dead().unwrap(), 2);
    assert_eq!(program.sample_bank, SampleBankShape::new(2, 3));
    let message = "sample banks require a separate native process family";
    assert!(admit_native(&program).is_err_and(|refusal| refusal == message));
    assert!(!native_shape_supported(&program));
    assert!(Llvm.lower(&program).is_err_and(|refusal| refusal == message));
    assert!(LlvmPerFrame.lower(&program).is_err_and(|refusal| refusal == message));
    let output = std::env::temp_dir().join(format!("mq-j011-ordinary-refusal-{}", std::process::id()));
    assert!(!output.exists());
    assert!(Llvm.build(&program, &output, "refuse", 3, true).is_err_and(|refusal| refusal == message));
    assert!(!output.exists());
}
