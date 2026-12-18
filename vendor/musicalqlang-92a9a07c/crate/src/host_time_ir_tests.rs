use super::{HostTimeField::*, HostTimeFields, Node, Op, Program, Rate, Type};
use crate::backend::{module_identity, Backend, Llvm, LlvmPerFrame};

fn ordinary() -> Program {
    crate::compile("processor Main { output y: sample; process { y = 0.0; } }", None).unwrap()
}

fn tempo_output() -> Program {
    let mut p = ordinary();
    p.host_time = HostTimeFields::from_bits(1);
    let n = &mut p.nodes[p.outputs[0].node];
    n.op = Op::HostTime(Tempo);
    n.rate = Rate::Sample;
    p
}

#[test]
fn all_j002_fields_are_typed_sample_rate_leaves() {
    let mut p = ordinary();
    p.host_time = HostTimeFields::from_bits(u8::MAX);
    let types = [Type::F32, Type::Bool, Type::Bool, Type::Bool, Type::I32, Type::F32, Type::Bool, Type::I32];
    let fields = [Tempo, TempoValid, Playing, PlayingValid, Beat, BeatPhase, BeatValid, Generation];
    for (bit, (field, ty)) in fields.into_iter().zip(types).enumerate() {
        assert_eq!(field as usize, bit);
        let n = Node { op: Op::HostTime(field), ty, rate: Rate::Sample, span: Default::default(), owner: None };
        assert!(n.op.deps().is_empty());
        p.nodes.push(n);
    }
    p.verify().unwrap();
    assert!(p.dump().contains("host-time v1 mask=0xff"));
    p.eliminate_dead().unwrap();
    assert_eq!(p.host_time.bits(), u8::MAX);
    assert!(!p.nodes.iter().any(|node| matches!(node.op, Op::HostTime(_))));
}

#[test]
fn j002_same_type_wrong_field_and_wrong_rate_are_refused() {
    let mut p = tempo_output();
    p.verify().unwrap();
    let out = p.outputs[0].node;
    p.nodes[out].op = Op::HostTime(BeatPhase);
    let error = p.verify().unwrap_err();
    assert_eq!(error.message, "IR read of an undeclared host-time field");
    p.nodes[out].op = Op::HostTime(Tempo);
    p.nodes[out].rate = Rate::Parameter;
    assert_eq!(p.verify().unwrap_err().message, "IR type/rate annotation mismatch");
}

#[test]
fn j002_folding_keeps_a_live_read_and_seals_the_selected_field_set() {
    let mut p = tempo_output();
    p.fold_constants().unwrap();
    p.eliminate_dead().unwrap();
    let output = &p.nodes[p.outputs[0].node];
    assert!(matches!(output.op, Op::HostTime(Tempo)));
    assert_eq!(output.rate, Rate::Sample);
    let ordinary_id = module_identity(&ordinary()).unwrap();
    let tempo_id = module_identity(&p).unwrap();
    p.host_time = HostTimeFields::from_bits(1 << BeatPhase as u8);
    p.nodes[p.outputs[0].node].op = Op::HostTime(BeatPhase);
    p.verify().unwrap();
    let phase_id = module_identity(&p).unwrap();
    assert_ne!(tempo_id, ordinary_id);
    assert_ne!(phase_id, ordinary_id);
    assert_ne!(phase_id, tempo_id);
    assert!(!ordinary().dump().contains("host-time"));
}

#[test]
fn j002_ordinary_backends_refuse_before_creating_outputs() {
    let p = tempo_output();
    let path = std::env::temp_dir().join(format!("mq-j002-ordinary-refusal-{}", std::process::id()));
    assert!(!path.exists());
    for backend in [&Llvm as &dyn Backend, &LlvmPerFrame] {
        let failure = "host-time programs require the exclusive host-time process family";
        assert_eq!(backend.lower(&p).unwrap_err(), failure);
        assert_eq!(backend.build(&p, &path, "transport", 3, true).unwrap_err(), failure);
        assert!(!path.exists());
    }
}
