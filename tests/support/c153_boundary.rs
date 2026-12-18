use musicalqcompiler::{plan::{Instruction, Plan}, Result};
use musicalqlang::{ir::{Op, Program, Rate, Slot, Type, Value, Write}, Span};
use std::fmt::Write as _;

pub const FRONTIER: usize = 65_536;
pub const INPUT_WORDS: [u32; 4] = [0, 0x3e80_0000, 0x3f00_0000, 0x3f80_0000];
pub const ORACLES: [(u32, [u32; 4]); 2] = [
    (0x3780_0000, [0x3f7f_fe00, 0x3f9f_ff00, 0x3fbf_ff00, 0x3fff_ff00]),
    (0x3700_0000, [0x3eff_fe00, 0x3f3f_ff00, 0x3f7f_ff00, 0x3fbf_ff80]),
];

fn function(text: &mut String, name: &str, additions: usize) {
    writeln!(text, "fn {name}(a: f32, step: f32) -> f32 {{").unwrap();
    for i in 0..additions {
        let prior = if i == 0 { "a".to_owned() } else { format!("v{}", i - 1) };
        writeln!(text, "let v{i} = {prior} + step;").unwrap();
    }
    writeln!(text, "return v{};\n}}", additions - 1).unwrap();
}

pub fn source(nodes: usize) -> String {
    assert!(nodes >= 3);
    let additions = nodes - 2;
    let (batches, tail) = (additions / 128, additions % 128);
    let mut text = String::new();
    if batches > 0 { function(&mut text, "batch", 128); }
    if tail > 0 { function(&mut text, "tail", tail); }
    text.push_str("processor Frontier { input x: sample; param step: f32 = 0.0000152587890625; output y: sample; process {\n");
    for i in 0..batches {
        let prior = if i == 0 { "x".to_owned() } else { format!("p{}", i - 1) };
        writeln!(text, "let p{i} = batch({prior}, step);").unwrap();
    }
    let prior = if batches == 0 { "x".to_owned() } else { format!("p{}", batches - 1) };
    if tail == 0 { writeln!(text, "y = {prior};").unwrap(); }
    else { writeln!(text, "y = tail({prior}, step);").unwrap(); }
    text.push_str("} }\n");
    text
}

pub fn fixture(nodes: usize) -> Result<(String, Program, Plan)> {
    let text = source(nodes);
    let program = musicalqlang::compile(&text, None).map_err(|e| e.message)?;
    program.verify().map_err(|e| e.message)?;
    if program.nodes.len() != nodes || program.outputs.len() != 1 || program.outputs[0].node != nodes - 1
        || program.params.len() != 1 || program.params[0].initial != Value::F32(f32::from_bits(ORACLES[0].0))
        || !matches!(program.nodes[0].op, Op::Input(0)) || !matches!(program.nodes[1].op, Op::Parameter(0)) {
        return Err("frontier source did not produce the exact expected input/parameter/node/output shape".into());
    }
    for (i, node) in program.nodes.iter().enumerate().skip(2) {
        let prior = if i == 2 { 0 } else { i - 1 };
        if node.ty != Type::F32 || node.rate != Rate::Sample
            || !matches!(&node.op, Op::Binary(op, a, b) if op == "+" && *a == prior && *b == 1) {
            return Err(format!("frontier source has an unexpected dynamic addition at {i}"));
        }
    }
    let plan = Plan::lower(&program)?;
    if plan.values.len() != nodes || plan.output != nodes - 1
        || !matches!(plan.values[nodes - 1].instruction, Instruction::Binary(_, a, 1) if a == nodes - 2) {
        return Err("frontier lowering lost the final dynamic dependency/output".into());
    }
    Ok((text, program, plan))
}

pub fn committed_program(nodes: usize) -> Result<Program> {
    let (_, mut program, _) = fixture(nodes)?;
    program.states.push(Slot { name: "Frontier.saved".into(), owner: "Frontier".into(),
        initial: Value::F32(0.0), span: Span::default() });
    program.writes.push(Write { slot: 0, value: nodes - 1, span: Span::default(), owner: "Frontier".into() });
    program.verify().map_err(|e| e.message)?;
    Ok(program)
}
