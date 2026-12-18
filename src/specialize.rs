//! Opt-in specialization of literal choices in the compiler's typed Plan.

use crate::{
    decisions::operation_name, diagnostics::{quoted, Diagnostic}, load_program_file,
    plan::{BooleanOp, Comparison, DelayPolicy, Instruction, IntegerArithmetic, Located, PairOp, Plan, UnaryOp},
    report_source::ReportSource, Result, LANGUAGE_REVISION,
};
use musicalqlang::table_resource::sha256;
use std::{fmt::Write, path::Path};

#[derive(Debug)]
pub struct StaticChoices {
    pub plan: Plan,
    /// Original Plan value IDs replaced by a typed literal, in execution order.
    pub folded_values: Vec<usize>,
}

/// Fold literal I32 and Bool expressions and selects with known conditions and
/// literal chosen operands. F32 literals travel as raw words. Every value ID,
/// span, state slot, parameter and commit remains in the successor Plan.
pub fn fold_static_choices(plan: &Plan) -> Result<StaticChoices> {
    let types = plan.value_types()?;
    let mut specialized = plan.clone();
    let mut folded_values = Vec::new();
    for index in 0..specialized.values.len() {
        let values = &specialized.values[..index];
        if let Some(literal) = fold(&specialized.values[index].instruction, values) {
            specialized.values[index].instruction = literal;
            folded_values.push(index);
        }
    }
    if specialized.value_types()? != types {
        return Err("literal specialization changed Plan value types".into());
    }
    Ok(StaticChoices { plan: specialized, folded_values })
}

/// The verified Plan shapes available through the compiler's ordinary mono CLI.
pub fn fold_ordinary_static_choices(plan: &Plan) -> Result<StaticChoices> {
    if plan.channels.is_some() || plan.completion.is_some() || !plan.delays.is_empty() || !plan.tables.is_empty() {
        return Err("--specialize-choices on requires an ordinary mono Plan without completion, ring delays or tables".into());
    }
    fold_static_choices(plan)
}

/// Preview the ordinary specialization pass using the same source snapshot that lowered the Plan.
pub fn inspect_static_choices_file(
    source: &str,
    entry: Option<&str>,
    source_path: &Path,
    source_root: Option<&Path>,
    delays: DelayPolicy,
) -> std::result::Result<String, Diagnostic> {
    let input = load_program_file(source, entry, source_path, source_root)
        .map_err(|error| error.diagnostic(source_path, source_root))?;
    let plan = input.lower_diagnostic(source_path, source_root, delays)?;
    let specialized = fold_ordinary_static_choices(&plan).map_err(|message| Diagnostic {
        code: "MQC-O0001",
        severity: "error",
        phase: "optimization",
        source_path: source_path.to_string_lossy().into_owned(),
        message,
        primary: None,
        related: Vec::new(),
    })?;

    let source = ReportSource::new(&input, source);
    let mut folds = String::new();
    for id in &specialized.folded_values {
        let old = &plan.values[*id];
        let (ty, bits) = match specialized.plan.values[*id].instruction {
            Instruction::Constant(bits) => ("f32", bits),
            Instruction::IntConstant(value) => ("i32", value as u32),
            Instruction::BoolConstant(value) => ("bool", u32::from(value)),
            _ => unreachable!("literal specialization only records literal replacements"),
        };
        let location = source.location(old.span);
        if !folds.is_empty() {
            folds.push(',');
        }
        write!(folds, r#"{{"value":{id},"operation":{},"replacement":{{"type":{},"bits":{bits}}},"location":{}}}"#,
               quoted(operation_name(&old.instruction)), quoted(ty),
               location.as_deref().unwrap_or("null")).unwrap();
    }
    Ok(format!(concat!(
        r#"{{"schema":"musicalqcompiler.static-choices","version":1,"processor":{},"language_revision":{},"source":{},"#,
        r#""before_plan_sha256":{},"after_plan_sha256":{},"folds":[{}]}}"#
    ), quoted(&plan.name), quoted(LANGUAGE_REVISION), source.origin(),
        quoted(&sha256(plan.dump().as_bytes())), quoted(&sha256(specialized.plan.dump().as_bytes())), folds))
}

fn fold(instruction: &Instruction, values: &[Located]) -> Option<Instruction> {
    let integer = |index: usize| match values.get(index)?.instruction {
        Instruction::IntConstant(word) => Some(word),
        _ => None,
    };
    let boolean = |index: usize| match values.get(index)?.instruction {
        Instruction::BoolConstant(word) => Some(word),
        _ => None,
    };
    Some(match *instruction {
        Instruction::IntNeg(a) => Instruction::IntConstant(integer(a)?.wrapping_neg()),
        Instruction::IntBinary(op, a, b) => {
            let (a, b) = (integer(a)?, integer(b)?);
            Instruction::IntConstant(match op {
                IntegerArithmetic::Add => a.wrapping_add(b),
                IntegerArithmetic::Sub => a.wrapping_sub(b),
                IntegerArithmetic::Mul => a.wrapping_mul(b),
            })
        }
        Instruction::IntCompare(op, a, b) => {
            let (a, b) = (integer(a)?, integer(b)?);
            Instruction::BoolConstant(match op {
                Comparison::Eq => a == b,
                Comparison::Ne => a != b,
                Comparison::Lt => a < b,
                Comparison::Le => a <= b,
                Comparison::Gt => a > b,
                Comparison::Ge => a >= b,
            })
        }
        Instruction::Unary(UnaryOp::IntAbs, a) => Instruction::IntConstant(integer(a)?.wrapping_abs()),
        Instruction::Unary(UnaryOp::IntNot, a) => Instruction::IntConstant(!integer(a)?),
        Instruction::Pair(op, a, b) if !op.float() => {
            let (a, b) = (integer(a)?, integer(b)?);
            Instruction::IntConstant(match op {
                PairOp::IntMin => a.min(b),
                PairOp::IntMax => a.max(b),
                PairOp::And => a & b,
                PairOp::Or => a | b,
                PairOp::Xor => a ^ b,
                PairOp::Shl => a.wrapping_shl(b as u32),
                PairOp::Sar => a.wrapping_shr(b as u32),
                PairOp::Shr => (a as u32).wrapping_shr(b as u32) as i32,
                PairOp::Min | PairOp::Max => return None,
            })
        }
        Instruction::Not(a) => Instruction::BoolConstant(!boolean(a)?),
        Instruction::Boolean(op, a, b) => {
            let (a, b) = (boolean(a)?, boolean(b)?);
            Instruction::BoolConstant(match op {
                BooleanOp::And => a && b,
                BooleanOp::Or => a || b,
                BooleanOp::Eq => a == b,
                BooleanOp::Ne => a != b,
            })
        }
        Instruction::Select(condition, yes, no) => {
            let selected = if boolean(condition)? { yes } else { no };
            match values.get(selected)?.instruction {
                Instruction::Constant(word) => Instruction::Constant(word),
                Instruction::BoolConstant(value) => Instruction::BoolConstant(value),
                Instruction::IntConstant(value) => Instruction::IntConstant(value),
                _ => return None,
            }
        }
        _ => return None,
    })
}
