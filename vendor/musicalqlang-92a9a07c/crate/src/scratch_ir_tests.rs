use super::{Delay, Node, Op, Program, Rate, ScratchSlot, ScratchWrite, Type, Value, Write, MAX_EXACT_STATE_BYTES};
use crate::backend::{Backend, Llvm, LlvmPerFrame};
use crate::control_skip::Plan;

fn source_program() -> Program {
    crate::compile("processor Main { output audio: sample; process { audio = 0.0; } }", None).unwrap()
}

fn slot(name: &str, capacity: u32) -> ScratchSlot {
    ScratchSlot { name: format!("Main.{name}"), owner: "Main".into(), capacity, span: Default::default() }
}

fn constant(p: &mut Program, value: Value) -> usize {
    let index = p.nodes.len();
    p.nodes.push(Node { op: Op::Constant(value), ty: value.ty(), rate: Rate::Constant, span: Default::default(), owner: None });
    index
}

fn with_store() -> Program {
    let mut p = source_program();
    p.scratch.push(slot("buffer", 5));
    let index = constant(&mut p, Value::I32(-1));
    let value = constant(&mut p, Value::F32(-0.0));
    let guard = constant(&mut p, Value::Bool(false));
    p.scratch_writes.push(ScratchWrite { slot: 0, index, value, when: Some(guard), span: Default::default(), owner: "Main".into() });
    p
}

#[test]
fn j011_scratch_extents_follow_the_existing_exact_state_header_and_ring() {
    let mut p = source_program();
    let value = p.outputs[0].node;
    assert_eq!((p.header_words(), p.state_bytes()), (4, 16));
    p.delays.push(Delay { name: "Main.ring".into(), owner: "Main".into(), capacity: 11, span: Default::default() });
    p.delay_writes.push(Write { slot: 0, value, span: Default::default(), owner: "Main".into() });
    p.scratch.extend([slot("first", 3), slot("second", 4096)]);
    assert_eq!(p.header_words(), 5);
    assert_eq!(p.scratch_word(0), p.ring_word(1));
    assert_eq!(p.scratch_word(1), p.scratch_word(0) + 3);
    assert_eq!(p.state_bytes(), 4 * (p.scratch_word(1) + 4096));
    p.verify().unwrap();
    for capacity in [0, i32::MAX as u32 + 1, (MAX_EXACT_STATE_BYTES / 4) as u32] {
        let mut bad = p.clone();
        bad.scratch[1].capacity = capacity;
        assert!(bad.verify().is_err());
    }
}

#[test]
fn j011_scratch_store_types_and_ownership_are_checked_before_planning() {
    let p = with_store();
    p.verify().unwrap();
    for mutation in 0..6 {
        let mut changed = p.clone();
        let store = &mut changed.scratch_writes[0];
        match mutation {
            0 => store.owner = "Other".into(),
            1 => store.slot = 1,
            2 => store.index = store.value,
            3 => store.value = store.index,
            4 => store.when = Some(store.index),
            _ => changed.scratch_writes.push(changed.scratch_writes[0].clone()),
        }
        assert!(changed.verify().unwrap_err().message.contains("scratch store"));
    }
    let mut aliased_name = p.clone();
    aliased_name.scratch.push(aliased_name.scratch[0].clone());
    assert!(aliased_name.verify().unwrap_err().message.contains("scratch identity"));
}

#[test]
fn j011_guarded_scratch_store_keeps_index_value_and_guard_roots() {
    let mut p = with_store();
    constant(&mut p, Value::I32(800));
    let index = constant(&mut p, Value::I32(2));
    p.scratch_writes[0].index = index;
    let value = p.scratch_writes[0].value;
    let read = p.nodes.len();
    p.nodes.push(Node { op: Op::ScratchRead { slot: 0, index }, ty: Type::F32, rate: Rate::Sample,
        span: Default::default(), owner: Some("Main".into()) });
    p.outputs[0].node = read;
    let mut wrong_owner = p.clone();
    wrong_owner.nodes[read].owner = Some("Other".into());
    assert!(wrong_owner.verify().unwrap_err().message.contains("storage owner"));
    p.fold_constants().unwrap();
    assert_eq!(p.eliminate_dead().unwrap(), 3);
    assert!(!p.nodes.iter().any(|node| matches!(node.op, Op::Constant(Value::I32(800)))));
    let read = p.outputs[0].node;
    let write = &p.scratch_writes[0];
    assert_ne!(value, write.value);
    assert_eq!(p.nodes[read].op.deps(), [write.index]);
    assert!(matches!(p.nodes[write.value].op, Op::Constant(Value::F32(value)) if value.to_bits() == 0x80000000));
    assert!(matches!(p.nodes[write.when.unwrap()].op, Op::Constant(Value::Bool(false))));
    let plan = Plan::new(&p);
    assert_eq!(plan.rate(read), Rate::Sample);
    assert!(write.roots().all(|root| plan.order.contains(&root)));
}

#[test]
fn j011_typed_scratch_cannot_silently_enter_the_unselected_native_backends() {
    let p = with_store();
    let expected = "scratch storage requires its selected native lowering";
    assert_eq!(Llvm.lower(&p).unwrap_err(), expected);
    assert_eq!(LlvmPerFrame.lower(&p).unwrap_err(), expected);
}
