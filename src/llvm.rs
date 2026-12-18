use crate::plan::{Arithmetic, BooleanOp, Comparison, Instruction, IntegerArithmetic, PairOp, Plan, ScalarType, UnaryOp, FP_MODE};
use crate::Result;
use std::fmt::Write;

/// Explicit block-only literal policy. Tick and the semantic Plan stay intact.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Literals { Legacy, Interned }

/// Explicit internal-block reuse under the trusted stable-parameter ABI.
/// All volatile reads stay per frame; results live only within this invocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntervalDivisions { Legacy, FirstFrame }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub literals: Literals,
    pub tick_noimplicitfloat: bool,
}

impl Default for Options {
    fn default() -> Self { Self { literals: Literals::Legacy, tick_noimplicitfloat: false } }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Emission {
    ir: String,
    report: crate::decisions::Report,
}

impl Emission {
    pub fn ir(&self) -> &str { &self.ir }
    pub fn report(&self) -> &crate::decisions::Report { &self.report }
    pub fn into_parts(self) -> (String, crate::decisions::Report) { (self.ir, self.report) }
}

pub fn emit(plan: &Plan) -> Result<String> {
    emit_with_literals(plan, Literals::Legacy)
}

pub fn emit_with_literals(plan: &Plan, literals: Literals) -> Result<String> {
    emit_with_options(plan, Options { literals, ..Options::default() })
}

pub fn emit_with_options(plan: &Plan, options: Options) -> Result<String> {
    emit_with_interval_divisions(plan, options, IntervalDivisions::Legacy)
}

/// Direct Parameter / SampleRate occurrences, without cone folding or sharing.
/// Verification precedes indexing; this list alone grants no motion permission.
pub fn interval_division_values(plan: &Plan) -> Result<Vec<usize>> {
    Ok(crate::decisions::inspect_interval_divisions(plan, IntervalDivisions::FirstFrame,
        crate::decisions::Route::InternalLlvmBlock)?.direct_values())
}

pub fn emit_with_interval_divisions(plan: &Plan, options: Options, policy: IntervalDivisions) -> Result<String> {
    emit_with_interval_divisions_report(plan, options, policy).map(|emission| emission.into_parts().0)
}

pub fn emit_with_interval_divisions_report(plan: &Plan, options: Options, policy: IntervalDivisions) -> Result<Emission> {
    emit_core(plan, options, policy, false)
}

/// CL16 (Claude): the internal LLVM tick and block for a Plan that may have tables. Every entry point above keeps
/// refusing a table-bearing Plan (C028); this one admits it. Each table is a read-only constant of the module,
/// `@aud_table_N`, kept whether or not any code reads it, and each of the four table operations is emitted with
/// the language's meaning (`musicalqlang::table_resource`): an index is clamped or reduced before it addresses a
/// table, so no value can make a read leave it. A Plan without tables gets the text the other entry points emit.
pub fn emit_tables(plan: &Plan, options: Options, policy: IntervalDivisions) -> Result<Emission> {
    emit_core(plan, options, policy, true)
}

fn emit_core(plan: &Plan, options: Options, policy: IntervalDivisions, tables: bool) -> Result<Emission> {
    // The internal LLVM tick and block are the emitters that implement ring delays.
    if tables { crate::completion::require_none(plan)?; } else { crate::native::require_table_free_allowing_rings(plan)?; }
    // The decision report refuses first-frame division reuse for a Plan with tables; say so instead of building
    // without it.
    if tables && !plan.tables.is_empty() && policy != IntervalDivisions::Legacy {
        return Err("first-frame interval divisions are not qualified for a Plan with tables; no fallback".into());
    }
    let (types, mut report) = crate::decisions::classify(plan, policy, crate::decisions::Route::InternalLlvmBlock)?;
    let mut s = declarations(plan, &types);
    if plan.channels.is_some() {
        // CL10: a multichannel module is its block kernel alone, `mq_process_channels_v1`. A tick returns one
        // float, so there is none, and the options that concern the tick or one cached division do not apply.
        if policy != IntervalDivisions::Legacy || options.tick_noimplicitfloat {
            return Err("first-frame interval divisions and the tick attribute do not apply to a multichannel Plan; no fallback".into());
        }
        let applied = emit_block(&mut s, plan, &types, options.literals, plan.saved_mode_offset(), &[], BlockMode::Legacy);
        // CL16: a table-bearing Plan's report stays as classified: its route is refused for division reuse, and
        // nothing was applied.
        if report.route_refusal().is_none() { report.complete_emission(&applied)?; }
        return Ok(Emission { ir: s, report });
    }
    let tick_attribute = if options.tick_noimplicitfloat { " noimplicitfloat" } else { "" };
    writeln!(s, "define float @mq_tick_v1(ptr %context, ptr %parameters, float %input, float %sample_rate){tick_attribute} strictfp nounwind uwtable \"denormal-fp-math\"=\"dynamic,dynamic\" {{\nentry:").unwrap();
    writeln!(s, "  %fpsaved = getelementptr i8, ptr %context, i64 {}", plan.saved_mode_offset()).unwrap();
    writeln!(s, "  %fpmode = getelementptr i8, ptr %context, i64 {}", plan.mode_offset()).unwrap();
    s.push_str("  call void asm sideeffect \"stmxcsr $0\", \"=*m,~{memory}\"(ptr elementtype(i32) %fpsaved) strictfp\n");
    writeln!(s, "  store volatile i32 {FP_MODE}, ptr %fpmode, align 4").unwrap();
    s.push_str("  call void asm sideeffect \"ldmxcsr $0\", \"*m,~{memory}\"(ptr elementtype(i32) %fpmode) strictfp\n");
    for (i, value) in plan.values.iter().enumerate() {
        writeln!(s, "  %out{i} = getelementptr i8, ptr %context, i64 {}", plan.scratch_offset(i)).unwrap();
        match value.instruction {
            // CL16: reached only through `emit_tables`; every other entry point refused the Plan above.
            Instruction::TableRead { index: a, .. } | Instruction::TableReadWrap { index: a, .. } | Instruction::TableCycle { phase: a, .. } => {
                load(&mut s, plan, i, "a", a, types[a]);
                emit_table(&mut s, plan, i, &value.instruction, &format!("%a{i}"), "");
            }
            Instruction::TableLerpWrap { index, fraction, .. } => {
                load(&mut s, plan, i, "a", index, types[index]);
                load(&mut s, plan, i, "b", fraction, types[fraction]);
                emit_table(&mut s, plan, i, &value.instruction, &format!("%a{i}"), &format!("%b{i}"));
            }
            Instruction::InputChannel(_) => unreachable!("a multichannel Plan has no tick"),
            Instruction::Unary(_, a) => {
                load(&mut s, plan, i, "a", a, types[a]);
                emit_operator(&mut s, &format!("%v{i}"), &value.instruction, &format!("%a{i}"), "", 1, false);
            }
            Instruction::Pair(_, a, b) => {
                load(&mut s, plan, i, "a", a, types[a]);
                load(&mut s, plan, i, "b", b, types[b]);
                emit_operator(&mut s, &format!("%v{i}"), &value.instruction, &format!("%a{i}"), &format!("%b{i}"), 1, false);
            }
            Instruction::Tap { delay, distance } => {
                load(&mut s, plan, i, "a", distance, types[distance]);
                emit_tap(&mut s, plan, &Rings::internal(plan), i, delay, &format!("%a{i}"), types[distance]);
            }
            Instruction::Constant(bits) => {
                writeln!(s, "  %literal{i} = bitcast i32 {bits} to float\n  %v{i} = call float asm sideeffect \"\", \"=x,0,~{{memory}}\"(float %literal{i}) strictfp").unwrap();
            }
            Instruction::Input | Instruction::SampleRate => {
                let arg = if matches!(value.instruction, Instruction::Input) { "%input" } else { "%sample_rate" };
                writeln!(s, "  %v{i} = call float asm sideeffect \"\", \"=x,0,~{{memory}}\"(float {arg}) strictfp").unwrap();
            }
            Instruction::Parameter(slot) | Instruction::State(slot) => {
                let base = if matches!(value.instruction, Instruction::Parameter(_)) { "%parameters" } else { "%context" };
                persistent_load(&mut s, i, base, slot, types[i]);
            }
            Instruction::Neg(a) => {
                load(&mut s, plan, i, "a", a, types[a]);
                writeln!(s, "  %bits{i} = bitcast float %a{i} to i32\n  %neg{i} = xor i32 %bits{i}, -2147483648\n  %v{i} = bitcast i32 %neg{i} to float").unwrap();
            }
            Instruction::Binary(op, a, b) => {
                load(&mut s, plan, i, "a", a, types[a]);
                load(&mut s, plan, i, "b", b, types[b]);
                let op = match op { Arithmetic::Add => "fadd", Arithmetic::Sub => "fsub", Arithmetic::Mul => "fmul", Arithmetic::Div => "fdiv" };
                writeln!(s, "  %v{i} = call float @llvm.experimental.constrained.{op}.f32(float %a{i}, float %b{i}, metadata !\"round.dynamic\", metadata !\"fpexcept.strict\") strictfp").unwrap();
            }
            Instruction::BoolConstant(value) => { writeln!(s, "  %v{i} = or i1 false, {value}").unwrap(); }
            Instruction::IntConstant(value) => { writeln!(s, "  %v{i} = or i32 0, {value}").unwrap(); }
            Instruction::IntNeg(a) => {
                load(&mut s, plan, i, "a", a, types[a]);
                writeln!(s, "  %v{i} = sub i32 0, %a{i}").unwrap();
            }
            Instruction::IntBinary(op, a, b) => {
                load(&mut s, plan, i, "a", a, types[a]);
                load(&mut s, plan, i, "b", b, types[b]);
                writeln!(s, "  %v{i} = {} i32 %a{i}, %b{i}", integer_op(op)).unwrap();
            }
            Instruction::IntCompare(op, a, b) => {
                load(&mut s, plan, i, "a", a, types[a]);
                load(&mut s, plan, i, "b", b, types[b]);
                writeln!(s, "  %v{i} = icmp {} i32 %a{i}, %b{i}", integer_predicate(op)).unwrap();
            }
            Instruction::ToF32(a) => {
                load(&mut s, plan, i, "a", a, types[a]);
                emit_conversion(&mut s, i, &format!("%a{i}"));
            }
            Instruction::Compare(op, a, b) => {
                load(&mut s, plan, i, "a", a, types[a]);
                load(&mut s, plan, i, "b", b, types[b]);
                writeln!(s, "  %v{i} = call i1 @llvm.experimental.constrained.fcmp.f32(float %a{i}, float %b{i}, metadata !\"{}\", metadata !\"fpexcept.strict\") strictfp", predicate(op)).unwrap();
            }
            Instruction::Not(a) => {
                load(&mut s, plan, i, "a", a, types[a]);
                writeln!(s, "  %v{i} = xor i1 %a{i}, true").unwrap();
            }
            Instruction::Boolean(op, a, b) => {
                load(&mut s, plan, i, "a", a, types[a]);
                load(&mut s, plan, i, "b", b, types[b]);
                emit_boolean(&mut s, i, op, &format!("%a{i}"), &format!("%b{i}"));
            }
            Instruction::Select(c, a, b) => {
                load(&mut s, plan, i, "c", c, types[c]);
                load(&mut s, plan, i, "a", a, types[a]);
                load(&mut s, plan, i, "b", b, types[b]);
                let ty = llvm_type(types[a]);
                writeln!(s, "  %v{i} = select i1 %c{i}, {ty} %a{i}, {ty} %b{i}").unwrap();
            }
        }
        if types[i] == ScalarType::Bool {
            writeln!(s, "  %word{i} = zext i1 %v{i} to i32\n  store volatile i32 %word{i}, ptr %out{i}, align 4").unwrap();
        } else { writeln!(s, "  store volatile {} %v{i}, ptr %out{i}, align 4", llvm_type(types[i])).unwrap(); }
    }
    for (slot, value) in &plan.writes {
        let storage = if types[*value] == ScalarType::F32 { "float" } else { "i32" };
        writeln!(s, "  %commit_src{slot} = getelementptr i8, ptr %context, i64 {}\n  %commit{slot} = load volatile {storage}, ptr %commit_src{slot}, align 4\n  %commit_dst{slot} = getelementptr i8, ptr %context, i64 {}\n  store volatile {storage} %commit{slot}, ptr %commit_dst{slot}, align 4", plan.scratch_offset(*value), slot * 4).unwrap();
    }
    for (delay, line) in plan.delays.iter().enumerate() {
        if let Some(value) = line.write {
            writeln!(s, "  %ring_src{delay} = getelementptr i8, ptr %context, i64 {}\n  %ring_value{delay} = load volatile float, ptr %ring_src{delay}, align 4", plan.scratch_offset(value)).unwrap();
            emit_ring_write(&mut s, plan, &Rings::internal(plan), delay, &format!("%ring_value{delay}"));
        }
    }
    writeln!(s, "  %result_ptr = getelementptr i8, ptr %context, i64 {}\n  %result = load volatile float, ptr %result_ptr, align 4", plan.scratch_offset(plan.output)).unwrap();
    s.push_str("  call void asm sideeffect \"ldmxcsr $0\", \"*m,~{memory}\"(ptr elementtype(i32) %fpsaved) strictfp\n  ret float %result\n}\n");
    let selected = report.selected_values();
    let applied = emit_block(&mut s, plan, &types, options.literals, plan.saved_mode_offset(), &selected, BlockMode::Legacy);
    if report.route_refusal().is_none() { report.complete_emission(&applied)?; }
    Ok(Emission { ir: s, report })
}

fn declarations(plan: &Plan, types: &[ScalarType]) -> String {
    let mut s = String::from("target triple = \"x86_64-pc-windows-msvc\"\n\n@_fltused = constant i32 0\n\n");
    for op in ["fadd", "fsub", "fmul", "fdiv"] {
        writeln!(s, "declare float @llvm.experimental.constrained.{op}.f32(float, float, metadata, metadata) strictfp").unwrap();
    }
    // An f32 tap distance is clamped with two comparisons and converted after an exact rounding.
    let float_tap = plan.values.iter().any(|v| matches!(v.instruction,
        Instruction::Tap { distance, .. } if types[distance] == ScalarType::F32));
    // CL16: a table cycle compares, truncates its scaled phase to a cell and converts the cell back.
    let cycle = plan.values.iter().any(|v| matches!(v.instruction, Instruction::TableCycle { .. }));
    if types.contains(&ScalarType::Bool) || float_tap || cycle {
        s.push_str("declare i1 @llvm.experimental.constrained.fcmp.f32(float, float, metadata, metadata) strictfp\n");
    }
    if float_tap || cycle {
        s.push_str("declare i32 @llvm.experimental.constrained.fptosi.i32.f32(float, metadata) strictfp\n");
    }
    if cycle || plan.values.iter().any(|v| matches!(v.instruction, Instruction::ToF32(_))) {
        s.push_str("declare float @llvm.experimental.constrained.sitofp.f32.i32(i32, metadata, metadata) strictfp\n");
    }
    if plan.values.iter().any(|v| matches!(v.instruction, Instruction::Unary(UnaryOp::Sqrt, _))) {
        s.push_str("declare float @llvm.experimental.constrained.sqrt.f32(float, metadata, metadata) strictfp\n");
    }
    if !plan.tables.is_empty() {
        // CL16: every table is a read-only constant in its own `.rdata` group, under the name the language's own
        // object audit looks for, and is kept even when every read of it folds away or none exists. The
        // emitting entry point must admit tables before generating the declarations.
        s.push('\n');
        for (id, table) in plan.tables.iter().enumerate() {
            let words = table.iter().map(|word| format!("i32 {}", *word as i32)).collect::<Vec<_>>().join(", ");
            writeln!(s, "@aud_table_{id} = internal constant [{} x i32] [{words}], section \".rdata$MQ{id:04}\", align 4", table.len()).unwrap();
        }
        let kept = (0..plan.tables.len()).map(|id| format!("ptr @aud_table_{id}")).collect::<Vec<_>>().join(", ");
        writeln!(s, "@llvm.used = appending global [{} x ptr] [{kept}], section \"llvm.metadata\"\n", plan.tables.len()).unwrap();
    }
    s
}

/// CL16: define `%v{i}` as the value of one table operation, with the language's meaning.
/// - `TableRead`: the word at `a` clamped to `0..=length-1`.
/// - `TableReadWrap`: the word at `a` modulo the length (never negative).
/// - `TableLerpWrap`: that word interpolated toward the next one by the fraction `b`, as the language defines the
///   fraction: negative, zero, subnormal, infinite or NaN reads the first word exactly; 1.0 or more the second;
///   equal neighbours their word; otherwise `first + (second - first) * fraction` in three rounded steps.
/// - `TableCycle`: `a` is a phase. One that is subnormal, not finite, or of magnitude 2^23 or more counts as 0.0;
///   its floor comes from adding and removing 2^23 (with the phase's sign) under round-to-nearest and stepping
///   down when that rounded up; the fractional part, scaled by the length and kept inside `[0, length)`, gives
///   the cell (truncated) and the fraction for the interpolation above.
/// Every index is formed from an in-range value before it addresses the table, so no input makes a read leave it.
pub(crate) fn emit_table(s: &mut String, plan: &Plan, i: usize, instruction: &Instruction, a: &str, b: &str) {
    let (resource, kind) = match *instruction {
        Instruction::TableRead { resource, .. } => (resource, 0),
        Instruction::TableReadWrap { resource, .. } => (resource, 1),
        Instruction::TableLerpWrap { resource, .. } => (resource, 2),
        Instruction::TableCycle { resource, .. } => (resource, 3),
        _ => unreachable!("emit_table is called for table operations"),
    };
    let count = plan.tables[resource as usize].len();
    let float = |value: f32| format!("0x{:016X}", f64::from(value).to_bits());
    let strict = "metadata !\"fpexcept.strict\") strictfp";
    let rounded = "metadata !\"round.dynamic\", metadata !\"fpexcept.strict\") strictfp";
    let word = |s: &mut String, name: &str, cell: &str| writeln!(s, "  %t{i}_{name}_ptr = getelementptr [{count} x i32], ptr @aud_table_{resource}, i64 0, i64 {cell}\n  %t{i}_{name} = load i32, ptr %t{i}_{name}_ptr, align 4").unwrap();
    // `%t{i}_cell`: an i32 index modulo the length, as an i64 in `0..length`.
    let periodic = |s: &mut String, index: &str| writeln!(s, "  %t{i}_rem = srem i32 {index}, {count}\n  %t{i}_below = icmp slt i32 %t{i}_rem, 0\n  %t{i}_up = add i32 %t{i}_rem, {count}\n  %t{i}_mod = select i1 %t{i}_below, i32 %t{i}_up, i32 %t{i}_rem\n  %t{i}_in = icmp ult i32 %t{i}_mod, {count}\n  %t{i}_safe = select i1 %t{i}_in, i32 %t{i}_mod, i32 0\n  %t{i}_cell = zext i32 %t{i}_safe to i64").unwrap();
    // `%v{i}` from `%t{i}_cell` and a fraction.
    let lerp = |s: &mut String, fraction: &str| {
        writeln!(s, "  %t{i}_next_raw = add i64 %t{i}_cell, 1\n  %t{i}_last = icmp eq i64 %t{i}_next_raw, {count}\n  %t{i}_next = select i1 %t{i}_last, i64 0, i64 %t{i}_next_raw").unwrap();
        word(s, "first", &format!("%t{i}_cell"));
        word(s, "second", &format!("%t{i}_next"));
        writeln!(s, "  %t{i}_raw = bitcast float {fraction} to i32\n  %t{i}_exponent = and i32 %t{i}_raw, 2139095040\n  %t{i}_signed = icmp slt i32 %t{i}_raw, 0\n  %t{i}_tiny = icmp eq i32 %t{i}_exponent, 0\n  %t{i}_nonfinite = icmp eq i32 %t{i}_exponent, 2139095040\n  %t{i}_unusable0 = or i1 %t{i}_signed, %t{i}_tiny\n  %t{i}_unusable = or i1 %t{i}_unusable0, %t{i}_nonfinite\n  %t{i}_over = icmp ugt i32 %t{i}_raw, 1065353216\n  %t{i}_capped = select i1 %t{i}_over, i32 1065353216, i32 %t{i}_raw\n  %t{i}_effective = select i1 %t{i}_unusable, i32 0, i32 %t{i}_capped\n  %t{i}_fa = bitcast i32 %t{i}_first to float\n  %t{i}_fb = bitcast i32 %t{i}_second to float\n  %t{i}_ft = bitcast i32 %t{i}_effective to float").unwrap();
        writeln!(s, "  %t{i}_difference = call float @llvm.experimental.constrained.fsub.f32(float %t{i}_fb, float %t{i}_fa, {rounded}\n  %t{i}_scaled = call float @llvm.experimental.constrained.fmul.f32(float %t{i}_difference, float %t{i}_ft, {rounded}\n  %t{i}_sum = call float @llvm.experimental.constrained.fadd.f32(float %t{i}_fa, float %t{i}_scaled, {rounded}").unwrap();
        writeln!(s, "  %t{i}_sum_word = bitcast float %t{i}_sum to i32\n  %t{i}_none = icmp eq i32 %t{i}_effective, 0\n  %t{i}_same = icmp eq i32 %t{i}_first, %t{i}_second\n  %t{i}_take_first = or i1 %t{i}_none, %t{i}_same\n  %t{i}_whole = icmp eq i32 %t{i}_effective, 1065353216\n  %t{i}_later = select i1 %t{i}_whole, i32 %t{i}_second, i32 %t{i}_sum_word\n  %t{i}_result = select i1 %t{i}_take_first, i32 %t{i}_first, i32 %t{i}_later\n  %v{i} = bitcast i32 %t{i}_result to float").unwrap();
    };
    match kind {
        0 => {
            let top = count - 1;
            writeln!(s, "  %t{i}_negative = icmp slt i32 {a}, 0\n  %t{i}_floor = select i1 %t{i}_negative, i32 0, i32 {a}\n  %t{i}_high = icmp sgt i32 %t{i}_floor, {top}\n  %t{i}_bounded = select i1 %t{i}_high, i32 {top}, i32 %t{i}_floor\n  %t{i}_cell = zext i32 %t{i}_bounded to i64").unwrap();
            word(s, "word", &format!("%t{i}_cell"));
            writeln!(s, "  %v{i} = bitcast i32 %t{i}_word to float").unwrap();
        }
        1 => {
            periodic(s, a);
            word(s, "word", &format!("%t{i}_cell"));
            writeln!(s, "  %v{i} = bitcast i32 %t{i}_word to float").unwrap();
        }
        2 => {
            periodic(s, a);
            lerp(s, b);
        }
        _ => {
            let (zero, one, length, magic, minus_magic) = (float(0.0), float(1.0), float(count as f32), float(8_388_608.0), float(-8_388_608.0));
            // The phase the language reduces: the raw one when it is normal and below 2^23 in magnitude, else +0.0.
            writeln!(s, "  %t{i}_phase_raw = bitcast float {a} to i32\n  %t{i}_magnitude = and i32 %t{i}_phase_raw, 2147483647\n  %t{i}_normal = icmp uge i32 %t{i}_magnitude, 8388608\n  %t{i}_fractional = icmp ult i32 %t{i}_magnitude, 1258291200\n  %t{i}_admitted = and i1 %t{i}_normal, %t{i}_fractional\n  %t{i}_phase_word = select i1 %t{i}_admitted, i32 %t{i}_phase_raw, i32 0\n  %t{i}_phase = bitcast i32 %t{i}_phase_word to float\n  %t{i}_minus = icmp slt i32 %t{i}_phase_word, 0\n  %t{i}_magic = select i1 %t{i}_minus, float {minus_magic}, float {magic}").unwrap();
            writeln!(s, "  %t{i}_shifted = call float @llvm.experimental.constrained.fadd.f32(float %t{i}_phase, float %t{i}_magic, {rounded}\n  %t{i}_nearest = call float @llvm.experimental.constrained.fsub.f32(float %t{i}_shifted, float %t{i}_magic, {rounded}\n  %t{i}_above = call i1 @llvm.experimental.constrained.fcmp.f32(float %t{i}_nearest, float %t{i}_phase, metadata !\"ogt\", {strict}\n  %t{i}_lower = call float @llvm.experimental.constrained.fsub.f32(float %t{i}_nearest, float {one}, {rounded}\n  %t{i}_whole_part = select i1 %t{i}_above, float %t{i}_lower, float %t{i}_nearest\n  %t{i}_part = call float @llvm.experimental.constrained.fsub.f32(float %t{i}_phase, float %t{i}_whole_part, {rounded}\n  %t{i}_full = call i1 @llvm.experimental.constrained.fcmp.f32(float %t{i}_part, float {one}, metadata !\"oge\", {strict}\n  %t{i}_wrapped = select i1 %t{i}_full, float {zero}, float %t{i}_part").unwrap();
            writeln!(s, "  %t{i}_position = call float @llvm.experimental.constrained.fmul.f32(float %t{i}_wrapped, float {length}, {rounded}\n  %t{i}_from = call i1 @llvm.experimental.constrained.fcmp.f32(float %t{i}_position, float {zero}, metadata !\"oge\", {strict}\n  %t{i}_until = call i1 @llvm.experimental.constrained.fcmp.f32(float %t{i}_position, float {length}, metadata !\"olt\", {strict}\n  %t{i}_inside = and i1 %t{i}_from, %t{i}_until\n  %t{i}_at = select i1 %t{i}_inside, float %t{i}_position, float {zero}\n  %t{i}_truncated = call i32 @llvm.experimental.constrained.fptosi.i32.f32(float %t{i}_at, {strict}\n  %t{i}_valid = icmp ult i32 %t{i}_truncated, {count}\n  %t{i}_index = select i1 %t{i}_valid, i32 %t{i}_truncated, i32 0\n  %t{i}_cell = zext i32 %t{i}_index to i64\n  %t{i}_index_float = call float @llvm.experimental.constrained.sitofp.f32.i32(i32 %t{i}_index, {rounded}\n  %t{i}_fraction = call float @llvm.experimental.constrained.fsub.f32(float %t{i}_at, float %t{i}_index_float, {rounded}").unwrap();
            lerp(s, &format!("%t{i}_fraction"));
        }
    }
}

/// CL19 (Claude): `emit_table` for a lane class: define `name`, a vector of `width` floats, as one table operation
/// applied lane by lane to the vector operands `a` (and `b`). Every step is the scalar step of `emit_table` on a
/// vector, with the same clamps and the same order of the three rounded operations, so each lane holds exactly what
/// the scalar text computes for it. Only the table words themselves are fetched one lane at a time: SSE2 has no
/// gather. Each cell index is formed from an in-range value before it addresses the table, as in the scalar text.
/// Ordered vector comparisons are the signaling form the lanes kernel uses throughout (the same lanes; only the
/// invalid flag differs, which the kernel's full MXCSR restore discards), and no operand here is ever a NaN.
/// Temporaries are named `%{tag}_...`.
pub(crate) fn emit_table_lanes(s: &mut String, plan: &Plan, name: &str, tag: &str, instruction: &Instruction, a: &str, b: &str, width: usize) {
    let (resource, kind) = match *instruction {
        Instruction::TableRead { resource, .. } => (resource, 0),
        Instruction::TableReadWrap { resource, .. } => (resource, 1),
        Instruction::TableLerpWrap { resource, .. } => (resource, 2),
        Instruction::TableCycle { resource, .. } => (resource, 3),
        _ => unreachable!("emit_table_lanes is called for table operations"),
    };
    let count = plan.tables[resource as usize].len();
    let w = width;
    let (f, i, bit) = (format!("<{w} x float>"), format!("<{w} x i32>"), format!("<{w} x i1>"));
    let k = |value: i64| format!("<{}>", vec![format!("i32 {value}"); w].join(", "));
    let kf = |value: f32| format!("<{}>", vec![format!("float 0x{:016X}", f64::from(value).to_bits()); w].join(", "));
    let strict = "metadata !\"fpexcept.strict\") strictfp";
    let rounded = "metadata !\"round.dynamic\", metadata !\"fpexcept.strict\") strictfp";
    let t = tag;
    // `%{t}_{n}`: the table words at the cells of the i32 vector `cells`, each cell already inside the table.
    let words = |s: &mut String, n: &str, cells: &str| {
        let mut previous = "poison".to_owned();
        for lane in 0..w {
            let next = if lane + 1 == w { format!("%{t}_{n}") } else { format!("%{t}_{n}_v{lane}") };
            writeln!(s, "  %{t}_{n}_c{lane} = extractelement {i} {cells}, i64 {lane}\n  %{t}_{n}_z{lane} = zext i32 %{t}_{n}_c{lane} to i64\n  %{t}_{n}_p{lane} = getelementptr [{count} x i32], ptr @aud_table_{resource}, i64 0, i64 %{t}_{n}_z{lane}\n  %{t}_{n}_w{lane} = load i32, ptr %{t}_{n}_p{lane}, align 4\n  {next} = insertelement {i} {previous}, i32 %{t}_{n}_w{lane}, i64 {lane}").unwrap();
            previous = next;
        }
    };
    // `%{t}_cell`: an i32 index vector modulo the length, every lane in `0..length`.
    let periodic = |s: &mut String, index: &str| writeln!(s, "  %{t}_rem = srem {i} {index}, {}\n  %{t}_below = icmp slt {i} %{t}_rem, zeroinitializer\n  %{t}_up = add {i} %{t}_rem, {}\n  %{t}_mod = select {bit} %{t}_below, {i} %{t}_up, {i} %{t}_rem\n  %{t}_in = icmp ult {i} %{t}_mod, {}\n  %{t}_cell = select {bit} %{t}_in, {i} %{t}_mod, {i} zeroinitializer", k(count as i64), k(count as i64), k(count as i64)).unwrap();
    // `name` from the cell vector `cell` and a fraction vector.
    let lerp = |s: &mut String, cell: &str, fraction: &str| {
        writeln!(s, "  %{t}_next_raw = add {i} {cell}, {}\n  %{t}_last = icmp eq {i} %{t}_next_raw, {}\n  %{t}_next = select {bit} %{t}_last, {i} zeroinitializer, {i} %{t}_next_raw", k(1), k(count as i64)).unwrap();
        words(s, "first", cell);
        words(s, "second", &format!("%{t}_next"));
        writeln!(s, "  %{t}_raw = bitcast {f} {fraction} to {i}\n  %{t}_exponent = and {i} %{t}_raw, {e}\n  %{t}_signed = icmp slt {i} %{t}_raw, zeroinitializer\n  %{t}_tiny = icmp eq {i} %{t}_exponent, zeroinitializer\n  %{t}_nonfinite = icmp eq {i} %{t}_exponent, {e}\n  %{t}_unusable0 = or {bit} %{t}_signed, %{t}_tiny\n  %{t}_unusable = or {bit} %{t}_unusable0, %{t}_nonfinite\n  %{t}_over = icmp ugt {i} %{t}_raw, {one}\n  %{t}_capped = select {bit} %{t}_over, {i} {one}, {i} %{t}_raw\n  %{t}_effective = select {bit} %{t}_unusable, {i} zeroinitializer, {i} %{t}_capped\n  %{t}_fa = bitcast {i} %{t}_first to {f}\n  %{t}_fb = bitcast {i} %{t}_second to {f}\n  %{t}_ft = bitcast {i} %{t}_effective to {f}", e = k(2139095040), one = k(1065353216)).unwrap();
        writeln!(s, "  %{t}_difference = call {f} @llvm.experimental.constrained.fsub.v{w}f32({f} %{t}_fb, {f} %{t}_fa, {rounded}\n  %{t}_scaled = call {f} @llvm.experimental.constrained.fmul.v{w}f32({f} %{t}_difference, {f} %{t}_ft, {rounded}\n  %{t}_sum = call {f} @llvm.experimental.constrained.fadd.v{w}f32({f} %{t}_fa, {f} %{t}_scaled, {rounded}").unwrap();
        writeln!(s, "  %{t}_sum_word = bitcast {f} %{t}_sum to {i}\n  %{t}_none = icmp eq {i} %{t}_effective, zeroinitializer\n  %{t}_same = icmp eq {i} %{t}_first, %{t}_second\n  %{t}_take_first = or {bit} %{t}_none, %{t}_same\n  %{t}_whole = icmp eq {i} %{t}_effective, {one}\n  %{t}_later = select {bit} %{t}_whole, {i} %{t}_second, {i} %{t}_sum_word\n  %{t}_result = select {bit} %{t}_take_first, {i} %{t}_first, {i} %{t}_later\n  {name} = bitcast {i} %{t}_result to {f}", one = k(1065353216)).unwrap();
    };
    match kind {
        0 => {
            let top = k(count as i64 - 1);
            writeln!(s, "  %{t}_negative = icmp slt {i} {a}, zeroinitializer\n  %{t}_floor = select {bit} %{t}_negative, {i} zeroinitializer, {i} {a}\n  %{t}_high = icmp sgt {i} %{t}_floor, {top}\n  %{t}_cell = select {bit} %{t}_high, {i} {top}, {i} %{t}_floor").unwrap();
            words(s, "word", &format!("%{t}_cell"));
            writeln!(s, "  {name} = bitcast {i} %{t}_word to {f}").unwrap();
        }
        1 => {
            periodic(s, a);
            words(s, "word", &format!("%{t}_cell"));
            writeln!(s, "  {name} = bitcast {i} %{t}_word to {f}").unwrap();
        }
        2 => {
            periodic(s, a);
            lerp(s, &format!("%{t}_cell"), b);
        }
        _ => {
            let (zero, one, length, magic, minus_magic) = (kf(0.0), kf(1.0), kf(count as f32), kf(8_388_608.0), kf(-8_388_608.0));
            writeln!(s, "  %{t}_phase_raw = bitcast {f} {a} to {i}\n  %{t}_magnitude = and {i} %{t}_phase_raw, {}\n  %{t}_normal = icmp uge {i} %{t}_magnitude, {}\n  %{t}_fractional = icmp ult {i} %{t}_magnitude, {}\n  %{t}_admitted = and {bit} %{t}_normal, %{t}_fractional\n  %{t}_phase_word = select {bit} %{t}_admitted, {i} %{t}_phase_raw, {i} zeroinitializer\n  %{t}_phase = bitcast {i} %{t}_phase_word to {f}\n  %{t}_minus = icmp slt {i} %{t}_phase_word, zeroinitializer\n  %{t}_magic = select {bit} %{t}_minus, {f} {minus_magic}, {f} {magic}", k(2147483647), k(8388608), k(1258291200)).unwrap();
            writeln!(s, "  %{t}_shifted = call {f} @llvm.experimental.constrained.fadd.v{w}f32({f} %{t}_phase, {f} %{t}_magic, {rounded}\n  %{t}_nearest = call {f} @llvm.experimental.constrained.fsub.v{w}f32({f} %{t}_shifted, {f} %{t}_magic, {rounded}\n  %{t}_above = call {bit} @llvm.experimental.constrained.fcmps.v{w}f32({f} %{t}_nearest, {f} %{t}_phase, metadata !\"ogt\", {strict}\n  %{t}_lower = call {f} @llvm.experimental.constrained.fsub.v{w}f32({f} %{t}_nearest, {f} {one}, {rounded}\n  %{t}_whole_part = select {bit} %{t}_above, {f} %{t}_lower, {f} %{t}_nearest\n  %{t}_part = call {f} @llvm.experimental.constrained.fsub.v{w}f32({f} %{t}_phase, {f} %{t}_whole_part, {rounded}\n  %{t}_full = call {bit} @llvm.experimental.constrained.fcmps.v{w}f32({f} %{t}_part, {f} {one}, metadata !\"oge\", {strict}\n  %{t}_wrapped = select {bit} %{t}_full, {f} {zero}, {f} %{t}_part").unwrap();
            writeln!(s, "  %{t}_position = call {f} @llvm.experimental.constrained.fmul.v{w}f32({f} %{t}_wrapped, {f} {length}, {rounded}\n  %{t}_from = call {bit} @llvm.experimental.constrained.fcmps.v{w}f32({f} %{t}_position, {f} {zero}, metadata !\"oge\", {strict}\n  %{t}_until = call {bit} @llvm.experimental.constrained.fcmps.v{w}f32({f} %{t}_position, {f} {length}, metadata !\"olt\", {strict}\n  %{t}_inside = and {bit} %{t}_from, %{t}_until\n  %{t}_at = select {bit} %{t}_inside, {f} %{t}_position, {f} {zero}\n  %{t}_truncated = call {i} @llvm.experimental.constrained.fptosi.v{w}i32.v{w}f32({f} %{t}_at, {strict}\n  %{t}_valid = icmp ult {i} %{t}_truncated, {}\n  %{t}_index = select {bit} %{t}_valid, {i} %{t}_truncated, {i} zeroinitializer\n  %{t}_index_float = call {f} @llvm.experimental.constrained.sitofp.v{w}f32.v{w}i32({i} %{t}_index, {rounded}\n  %{t}_fraction = call {f} @llvm.experimental.constrained.fsub.v{w}f32({f} %{t}_at, {f} %{t}_index_float, {rounded}", k(count as i64)).unwrap();
            lerp(s, &format!("%{t}_index"), &format!("%{t}_fraction"));
        }
    }
}

/// Public LLVM block uses SSA temporaries, so only state and two FP words
/// belong to its private context. No scratch-based tick is emitted here.
pub(crate) fn emit_ssa_block(plan: &Plan, literals: Literals) -> Result<String> { emit_ssa_block_with(plan, literals, false) }

/// CL19: `emit_ssa_block` for a Plan that may have tables, when the caller is a public table factory. The table
/// constants are the declarations' (`@aud_table_N`, read-only, kept by `@llvm.used`), and the block reads them with
/// `emit_table`, exactly as the internal table route does.
pub(crate) fn emit_ssa_block_with(plan: &Plan, literals: Literals, tables: bool) -> Result<String> {
    // CL11: a channel Plan's block, `mq_process_channels_v1`, is the body of the public multichannel wrapper.
    if plan.channels.is_some() { crate::native::require_public_channels_with(plan, tables)?; } else { crate::native::require_public_mono_with(plan, true, tables)?; }
    let types = plan.value_types()?;
    let mut s = declarations(plan, &types);
    // CL12: this block's context is the wrapper's stack copy of the state, which cannot hold a ring. A public
    // Plan's rings are in the public state, after the parameters. CL14: a one-channel Plan's too.
    let rings = if plan.delays.is_empty() { Rings::internal(plan) } else { Rings::public(plan) };
    let _ = emit_block_with_rings(&mut s, plan, &types, literals, (plan.state_initial.len() * 4) as u32, &[], BlockMode::Legacy, &rings);
    Ok(s)
}

/// Certified standalone private body. No historical factory calls this path.
/// The complete observation uses this frame's computed DAG values, before writes.
pub(crate) fn emit_completion_body(plan: &Plan, layout: &crate::public::Layout) -> Result<String> {
    let spec = crate::completion_body::admit(plan, layout)?;
    completion_body_ir(plan, layout, spec, false, SpanPreparation::default())
}

pub(crate) fn emit_completion_effect_body(plan: &Plan, layout: &crate::public::Layout,
    profile: crate::completion_body::Profile) -> Result<String> {
    let spec = crate::completion_body::admit_profile(plan, layout, profile)?;
    completion_body_ir(plan, layout, spec, false, SpanPreparation::default())
}

pub(crate) fn emit_ring_generator_body_with_carried_cursors(
    plan: &Plan,
    layout: &crate::public::Layout,
    profile: crate::completion_body::Profile,
) -> Result<String> {
    use crate::completion_body::Profile;
    if !matches!(profile, Profile::GeneratorRings | Profile::GeneratorTableRings) {
        return Err("carried cursors require an input-free ring completion generator".into());
    }
    let spec = crate::completion_body::admit_profile(plan, layout, profile)?;
    completion_body_ir(plan, layout, spec, true, SpanPreparation::default())
}

pub(crate) fn emit_planar_table_ring_body_with_span(
    plan: &Plan,
    layout: &crate::public::Layout,
    prepare_tap: bool,
) -> Result<String> {
    use crate::completion_body::Profile;
    let spec = crate::completion_body::admit_profile(plan, layout, Profile::PlanarTableRings)?;
    let mut cycles = plan.values.iter().enumerate().filter_map(|(operation, value)| {
        if let Instruction::TableCycle { phase, .. } = value.instruction {
            Some((operation, phase))
        } else {
            None
        }
    });
    let error = "span cycle preparation requires one table cycle with a direct parameter phase";
    let (operation, phase) = cycles.next().ok_or(error)?;
    let Instruction::Parameter(parameter) = plan.values[phase].instruction else { return Err(error.into()); };
    if cycles.next().is_some() {
        return Err(error.into());
    }
    let mut span = SpanPreparation { cycle: Some(SpanCycle { operation, parameter }), tap: None };
    if prepare_tap {
        let mut taps = plan.values.iter().enumerate().filter_map(|(operation, value)| {
            let Instruction::Tap { delay, distance } = value.instruction else { return None; };
            let Instruction::Parameter(parameter) = plan.values[distance].instruction else { return None; };
            Some(SpanTap { operation, parameter, delay: delay as usize })
        });
        let error = "span preparation requires one ring tap with a direct parameter distance";
        let tap = taps.next().ok_or(error)?;
        if taps.next().is_some() {
            return Err(error.into());
        }
        span.tap = Some(tap);
    }
    completion_body_ir(plan, layout, spec, false, span)
}

fn completion_body_ir(plan: &Plan, layout: &crate::public::Layout, spec: crate::completion_body::Spec,
    carry_cursors: bool, span: SpanPreparation) -> Result<String> {
    let types = plan.value_types()?;
    let mut s = declarations(plan, &types);
    let mut rings = if plan.delays.is_empty() { Rings::internal(plan) } else { Rings::public(plan) };
    rings.normalize_tap_heads = spec.normalize_tap_heads;
    rings.carry_cursors = carry_cursors;
    let _ = emit_block_with_rings(&mut s, plan, &types, Literals::Legacy, layout.saved_mode_offset(plan),
        &[], BlockMode::Completion { report_offset: spec.report_offset, span }, &rings);
    Ok(s)
}

#[derive(Clone, Copy)]
struct SpanCycle {
    operation: usize,
    parameter: usize,
}

#[derive(Clone, Copy)]
struct SpanTap {
    operation: usize,
    parameter: usize,
    delay: usize,
}

#[derive(Clone, Copy, Default)]
struct SpanPreparation {
    cycle: Option<SpanCycle>,
    tap: Option<SpanTap>,
}

#[derive(Clone, Copy)]
enum BlockMode {
    Legacy,
    Completion { report_offset: u32, span: SpanPreparation },
    CallbackFp,
}

pub(crate) const CALLBACK_FP_BODY: &str = "mq_public_callback_body_v1";

/// The public callback has installed the DSP mode before the first segment.
/// This specialization shares the ordinary emitted loop and its declarations.
pub(crate) fn append_callback_fp_body(s: &mut String, plan: &Plan) -> Result<()> {
    let types = plan.value_types()?;
    emit_block(s, plan, &types, Literals::Legacy, 0, &[], BlockMode::CallbackFp);
    Ok(())
}

pub(crate) fn install_block_fp(s: &mut String, saved_mode_offset: u32) {
    writeln!(s, "  %fpsaved = getelementptr i8, ptr %context, i64 {}", saved_mode_offset).unwrap();
    writeln!(s, "  %fpmode = getelementptr i8, ptr %context, i64 {}", saved_mode_offset + 4).unwrap();
    s.push_str("  call void asm sideeffect \"stmxcsr $0\", \"=*m,~{memory}\"(ptr elementtype(i32) %fpsaved) strictfp\n");
    writeln!(s, "  store volatile i32 {FP_MODE}, ptr %fpmode, align 4").unwrap();
    s.push_str("  call void asm sideeffect \"ldmxcsr $0\", \"*m,~{memory}\"(ptr elementtype(i32) %fpmode) strictfp\n");
}

pub(crate) const RESTORE_BLOCK_FP: &str =
    "  call void asm sideeffect \"ldmxcsr $0\", \"*m,~{memory}\"(ptr elementtype(i32) %fpsaved) strictfp\n";

fn emit_block(s: &mut String, plan: &Plan, types: &[ScalarType], literals: Literals, saved_mode_offset: u32, reused: &[usize], mode: BlockMode) -> Vec<usize> {
    emit_block_with_rings(s, plan, types, literals, saved_mode_offset, reused, mode, &Rings::internal(plan))
}

/// `emit_block` with the ring delays placed by `rings` instead of after the context's MXCSR words (CL12).
#[allow(clippy::too_many_arguments)]
fn emit_block_with_rings(s: &mut String, plan: &Plan, types: &[ScalarType], literals: Literals, saved_mode_offset: u32, reused: &[usize], mode: BlockMode, rings: &Rings) -> Vec<usize> {
    let mut applied = Vec::new();
    let latch = if reused.is_empty() { "loop" } else { "interval_latch" };
    // Only exact literal bits may share an opaque setup value. The representative
    // is the first source occurrence; no arithmetic becomes a constant operand.
    let mut representatives: Vec<usize> = (0..plan.values.len()).collect();
    if literals == Literals::Interned {
        let mut first = std::collections::BTreeMap::new();
        for (i, value) in plan.values.iter().enumerate() {
            if let Instruction::Constant(bits) = value.instruction {
                representatives[i] = *first.entry(bits).or_insert(i);
            }
        }
    }
    let block_value = |plan: &Plan, value| block_value(plan, value, &representatives);
    let own_fp = !matches!(mode, BlockMode::CallbackFp);
    match mode {
        // CL10: the same frame and block layout, with `block`'s two pointers naming arrays of channel pointers.
        BlockMode::Legacy if plan.channels.is_some() => s.push_str("\ndefine void @mq_process_channels_v1(ptr %context, ptr %parameters, ptr %block) strictfp nounwind uwtable \"denormal-fp-math\"=\"dynamic,dynamic\" {\nentry:\n"),
        BlockMode::Legacy => s.push_str("\ndefine void @mq_process_v1(ptr %context, ptr %parameters, ptr %block) strictfp nounwind uwtable \"denormal-fp-math\"=\"dynamic,dynamic\" {\nentry:\n"),
        BlockMode::Completion { .. } => s.push_str("\ndefine void @c035_completion_body(ptr %context, ptr %parameters, ptr %block) strictfp nounwind uwtable \"denormal-fp-math\"=\"dynamic,dynamic\" {\nentry:\n"),
        BlockMode::CallbackFp => writeln!(s, "\ndefine internal void @{CALLBACK_FP_BODY}(ptr %context, ptr %parameters, ptr %block) alwaysinline strictfp nounwind uwtable \"denormal-fp-math\"=\"dynamic,dynamic\" {{\nentry:").unwrap(),
    }
    s.push_str("  %frames_ptr = getelementptr i8, ptr %block, i64 16\n  %frames32 = load i32, ptr %frames_ptr, align 4\n  %empty = icmp eq i32 %frames32, 0\n  br i1 %empty, label %done, label %setup\nsetup:\n  %frames = zext i32 %frames32 to i64\n");
    if plan.has_input {
        s.push_str("  %input_ptr = load ptr, ptr %block, align 8\n");
    }
    s.push_str("  %output_field = getelementptr i8, ptr %block, i64 8\n  %output_ptr = load ptr, ptr %output_field, align 8\n  %rate_ptr = getelementptr i8, ptr %block, i64 20\n  %rate = load float, ptr %rate_ptr, align 4\n");
    if let Some(channels) = &plan.channels {
        // `%input_ptr` and `%output_ptr` are the two arrays of channel pointers; each channel's pointer is read once.
        for channel in 0..channels.inputs {
            writeln!(s, "  %channel_in_slot{channel} = getelementptr ptr, ptr %input_ptr, i64 {channel}\n  %channel_in{channel} = load ptr, ptr %channel_in_slot{channel}, align 8").unwrap();
        }
        for channel in 0..channels.outputs.len() {
            writeln!(s, "  %channel_out_slot{channel} = getelementptr ptr, ptr %output_ptr, i64 {channel}\n  %channel_out{channel} = load ptr, ptr %channel_out_slot{channel}, align 8").unwrap();
        }
    }
    if own_fp { install_block_fp(s, saved_mode_offset); }
    for (i, value) in plan.values.iter().enumerate() {
        if let Instruction::Constant(bits) = value.instruction {
            if representatives[i] != i { continue; }
            writeln!(s, "  %literal{i} = bitcast i32 {bits} to float\n  %v{i} = call float asm sideeffect \"\", \"=x,0,~{{memory}}\"(float %literal{i}) strictfp").unwrap();
        }
    }
    if rings.carry_cursors {
        for (delay, line) in plan.delays.iter().enumerate().filter(|(_, line)| line.write.is_some()) {
            emit_ring_cursor_load(s, rings, delay, line.capacity, "ring_initial");
        }
    }
    let span = if let BlockMode::Completion { span, .. } = mode { span } else { SpanPreparation::default() };
    if let Some(SpanCycle { operation, parameter }) = span.cycle {
        // The public wrappers validate the spans before the body runs. A direct-event span begins after its tied writes.
        // Leave all per-frame volatile accesses intact, including the original phase load.
        let phase_offset = parameter * 4;
        writeln!(s, "  %cycle_param_addr = getelementptr i8, ptr %parameters, i64 {phase_offset}\n  %cycle_param = load float, ptr %cycle_param_addr, align 4").unwrap();
        emit_table(s, plan, operation, &plan.values[operation].instruction, "%cycle_param", "");
    }
    if let Some(SpanTap { operation, parameter, delay }) = span.tap {
        let distance_offset = parameter * 4;
        writeln!(s, "  %span_distance_addr = getelementptr i8, ptr %parameters, i64 {distance_offset}\n  %span_distance = load float, ptr %span_distance_addr, align 4").unwrap();
        emit_tap_distance(s, operation, plan.delays[delay].capacity, "%span_distance", ScalarType::F32);
    }
    writeln!(s, "  br label %loop\nloop:\n  %frame = phi i64 [ 0, %setup ], [ %next, %{latch} ]").unwrap();
    if rings.carry_cursors {
        for (delay, _) in plan.delays.iter().enumerate().filter(|(_, line)| line.write.is_some()) {
            writeln!(s, "  %ring_at{delay} = phi i32 [ %ring_initial{delay}, %setup ], [ %ring_new{delay}, %{latch} ]").unwrap();
            if !rings.normalize_tap_heads {
                // This profile taps the stored cursor on the first frame, even when the write cursor normalizes it.
                writeln!(s, "  %ring_read{delay} = phi i32 [ %ring_head{delay}, %setup ], [ %ring_new{delay}, %{latch} ]").unwrap();
            }
        }
    }
    for i in reused {
        // The seed is never selected on the first iteration. An ordinary zero
        // avoids introducing undef/poison into either control-flow path.
        writeln!(s, "  %interval_cache{i} = phi float [ 0.000000e+00, %setup ], [ %v{i}, %{latch} ]").unwrap();
    }
    if !reused.is_empty() { s.push_str("  %interval_first = icmp eq i64 %frame, 0\n"); }
    if let Some(channels) = &plan.channels {
        // Every input channel's sample of this frame is read here, before anything is stored, so an output
        // buffer may be an input buffer.
        for channel in 0..channels.inputs {
            writeln!(s, "  %sample_ptr{channel} = getelementptr float, ptr %channel_in{channel}, i64 %frame\n  %sample{channel} = load volatile float, ptr %sample_ptr{channel}, align 4").unwrap();
        }
    } else if plan.has_input {
        s.push_str("  %sample_ptr = getelementptr float, ptr %input_ptr, i64 %frame\n  %sample = load volatile float, ptr %sample_ptr, align 4\n");
    }
    for (i, value) in plan.values.iter().enumerate() {
        match value.instruction {
            Instruction::TableCycle { .. } if span.cycle.is_some_and(|cycle| cycle.operation == i) => {}
            // Table-bearing entry points have already verified the Plan and admitted its storage.
            Instruction::TableRead { index: a, .. } | Instruction::TableReadWrap { index: a, .. } | Instruction::TableCycle { phase: a, .. } => {
                let a = block_value(plan, a);
                emit_table(s, plan, i, &value.instruction, &a, "");
            }
            Instruction::TableLerpWrap { index, fraction, .. } => {
                let (a, b) = (block_value(plan, index), block_value(plan, fraction));
                emit_table(s, plan, i, &value.instruction, &a, &b);
            }
            Instruction::Tap { delay, .. } if span.tap.is_some_and(|tap| tap.operation == i) => {
                emit_tap_read(s, plan, rings, i, delay as usize);
            }
            Instruction::Tap { delay, distance } => {
                let operand = block_value(plan, distance);
                emit_tap(s, plan, rings, i, delay, &operand, types[distance]);
            }
            Instruction::Constant(_) | Instruction::BoolConstant(_) | Instruction::IntConstant(_) => {}
            Instruction::Input | Instruction::SampleRate | Instruction::InputChannel(_) => {}
            Instruction::Unary(_, a) => {
                let a = block_value(plan, a);
                emit_operator(s, &format!("%v{i}"), &value.instruction, &a, "", 1, false);
            }
            Instruction::Pair(_, a, b) => {
                let (a, b) = (block_value(plan, a), block_value(plan, b));
                emit_operator(s, &format!("%v{i}"), &value.instruction, &a, &b, 1, false);
            }
            Instruction::Parameter(slot) | Instruction::State(slot) => {
                let base = if matches!(value.instruction, Instruction::Parameter(_)) { "%parameters" } else { "%context" };
                persistent_load(s, i, base, slot, types[i]);
            }
            Instruction::Neg(a) => {
                let a = block_value(plan, a);
                writeln!(s, "  %bits{i} = bitcast float {a} to i32\n  %neg{i} = xor i32 %bits{i}, -2147483648\n  %v{i} = bitcast i32 %neg{i} to float").unwrap();
            }
            Instruction::Binary(op, a, b) => {
                let a = block_value(plan, a);
                let b = block_value(plan, b);
                let op = match op { Arithmetic::Add => "fadd", Arithmetic::Sub => "fsub", Arithmetic::Mul => "fmul", Arithmetic::Div => "fdiv" };
                if reused.binary_search(&i).is_ok() {
                    // Branch at the original eager source position, after the
                    // nonempty, FP-mode and operand setup. No speculation.
                    writeln!(s, "  br i1 %interval_first, label %interval_compute{i}, label %interval_reuse{i}\ninterval_compute{i}:\n  %interval_result{i} = call float @llvm.experimental.constrained.{op}.f32(float {a}, float {b}, metadata !\"round.dynamic\", metadata !\"fpexcept.strict\") strictfp\n  br label %interval_join{i}\ninterval_reuse{i}:\n  br label %interval_join{i}\ninterval_join{i}:\n  %v{i} = phi float [ %interval_result{i}, %interval_compute{i} ], [ %interval_cache{i}, %interval_reuse{i} ]").unwrap();
                    applied.push(i);
                } else {
                    writeln!(s, "  %v{i} = call float @llvm.experimental.constrained.{op}.f32(float {a}, float {b}, metadata !\"round.dynamic\", metadata !\"fpexcept.strict\") strictfp").unwrap();
                }
            }
            Instruction::IntNeg(a) => {
                writeln!(s, "  %v{i} = sub i32 0, {}", block_value(plan, a)).unwrap();
            }
            Instruction::IntBinary(op, a, b) => {
                writeln!(s, "  %v{i} = {} i32 {}, {}", integer_op(op), block_value(plan, a), block_value(plan, b)).unwrap();
            }
            Instruction::IntCompare(op, a, b) => {
                writeln!(s, "  %v{i} = icmp {} i32 {}, {}", integer_predicate(op), block_value(plan, a), block_value(plan, b)).unwrap();
            }
            Instruction::ToF32(a) => emit_conversion(s, i, &block_value(plan, a)),
            Instruction::Compare(op, a, b) => {
                let a = block_value(plan, a); let b = block_value(plan, b);
                writeln!(s, "  %v{i} = call i1 @llvm.experimental.constrained.fcmp.f32(float {a}, float {b}, metadata !\"{}\", metadata !\"fpexcept.strict\") strictfp", predicate(op)).unwrap();
            }
            Instruction::Not(a) => {
                writeln!(s, "  %v{i} = xor i1 {}, true", block_value(plan, a)).unwrap();
            }
            Instruction::Boolean(op, a, b) => {
                emit_boolean(s, i, op, &block_value(plan, a), &block_value(plan, b));
            }
            Instruction::Select(c, a, b) => {
                let ty = llvm_type(types[a]);
                writeln!(s, "  %v{i} = select i1 {}, {ty} {}, {ty} {}", block_value(plan, c), block_value(plan, a), block_value(plan, b)).unwrap();
            }
        }
    }
    if let BlockMode::Completion { report_offset, span: SpanPreparation { tap: None, .. } } = mode {
        emit_completion_report(s, plan, report_offset, &representatives);
    }
    for (slot, value) in &plan.writes {
        let ty = types[*value];
        let mut value = block_value(plan, *value);
        if ty == ScalarType::Bool {
            writeln!(s, "  %commit_word{slot} = zext i1 {value} to i32").unwrap();
            value = format!("%commit_word{slot}");
        }
        let storage = if ty == ScalarType::F32 { "float" } else { "i32" };
        writeln!(s, "  %commit_dst{slot} = getelementptr i8, ptr %context, i64 {}\n  store volatile {storage} {value}, ptr %commit_dst{slot}, align 4", slot * 4).unwrap();
    }
    for (delay, line) in plan.delays.iter().enumerate() {
        if let Some(value) = line.write {
            let value = block_value(plan, value);
            emit_ring_write(s, plan, rings, delay, &value);
        }
    }
    if let Some(channels) = &plan.channels {
        for (channel, value) in channels.outputs.iter().enumerate() {
            let output = block_value(plan, *value);
            writeln!(s, "  %destination{channel} = getelementptr float, ptr %channel_out{channel}, i64 %frame\n  store volatile float {output}, ptr %destination{channel}, align 4").unwrap();
        }
    } else {
        let output = block_value(plan, plan.output);
        writeln!(s, "  %destination = getelementptr float, ptr %output_ptr, i64 %frame\n  store volatile float {output}, ptr %destination, align 4").unwrap();
    }
    if !reused.is_empty() { s.push_str("  br label %interval_latch\ninterval_latch:\n"); }
    s.push_str("  %next = add nuw i64 %frame, 1\n  %more = icmp ult i64 %next, %frames\n");
    if own_fp {
        s.push_str("  br i1 %more, label %loop, label %restore\nrestore:\n");
        if let BlockMode::Completion { report_offset, span: SpanPreparation { tap: Some(_), .. } } = mode {
            // The wrapper publishes only the last completed span, and this edge
            // is reached only after the final sample computed the report values.
            emit_completion_report(s, plan, report_offset, &representatives);
        }
        if rings.carry_cursors {
            for (delay, _) in plan.delays.iter().enumerate().filter(|(_, line)| line.write.is_some()) {
                emit_ring_cursor_store(s, delay);
            }
        }
        s.push_str(RESTORE_BLOCK_FP);
        s.push_str("  br label %done\n");
    } else {
        s.push_str("  br i1 %more, label %loop, label %done\n");
    }
    s.push_str("done:\n  ret void\n}\n");
    applied
}

fn emit_completion_report(s: &mut String, plan: &Plan, report_offset: u32, representatives: &[usize]) {
    // Admission verifies all three types and the private report tail. Capture
    // only the already computed SSA values, never committed state or controls.
    let observation = plan.completion.expect("certified completion body");
    let complete = block_value(plan, observation.complete, representatives);
    let on_token = block_value(plan, observation.on_token, representatives);
    let off_token = block_value(plan, observation.off_token, representatives);
    writeln!(s, "  %completion_bit = zext i1 {complete} to i32\n  %completion_complete = shl i32 %completion_bit, 1\n  %completion_flags = or i32 %completion_complete, 1\n  %completion_on = bitcast float {on_token} to i32\n  %completion_off = bitcast float {off_token} to i32").unwrap();
    for (word, value) in ["%completion_flags", "%completion_on", "%completion_off", "0"].into_iter().enumerate() {
        writeln!(s, "  %completion_ptr{word} = getelementptr i8, ptr %context, i64 {}\n  store volatile i32 {value}, ptr %completion_ptr{word}, align 4", report_offset + word as u32 * 4).unwrap();
    }
}

fn block_value(plan: &Plan, value: usize, representatives: &[usize]) -> String {
    match plan.values[value].instruction {
        Instruction::Input => "%sample".into(),
        Instruction::InputChannel(channel) => format!("%sample{channel}"),
        Instruction::SampleRate => "%rate".into(),
        Instruction::BoolConstant(value) => value.to_string(),
        Instruction::IntConstant(value) => value.to_string(),
        Instruction::Constant(_) => format!("%v{}", representatives[value]),
        _ => format!("%v{value}"),
    }
}

fn load(s: &mut String, plan: &Plan, i: usize, operand: &str, value: usize, ty: ScalarType) {
    if ty == ScalarType::Bool {
        writeln!(s, "  %{operand}_ptr{i} = getelementptr i8, ptr %context, i64 {}\n  %{operand}_word{i} = load volatile i32, ptr %{operand}_ptr{i}, align 4\n  %{operand}{i} = icmp ne i32 %{operand}_word{i}, 0", plan.scratch_offset(value)).unwrap();
    } else {
        writeln!(s, "  %{operand}_ptr{i} = getelementptr i8, ptr %context, i64 {}\n  %{operand}{i} = load volatile {}, ptr %{operand}_ptr{i}, align 4", plan.scratch_offset(value), llvm_type(ty)).unwrap();
    }
}

fn persistent_load(s: &mut String, i: usize, base: &str, slot: usize, ty: ScalarType) {
    if ty == ScalarType::Bool {
        writeln!(s, "  %ptr{i} = getelementptr i8, ptr {base}, i64 {}\n  %state_word{i} = load volatile i32, ptr %ptr{i}, align 4\n  %v{i} = icmp ne i32 %state_word{i}, 0", slot * 4).unwrap();
    } else {
        writeln!(s, "  %ptr{i} = getelementptr i8, ptr {base}, i64 {}\n  %v{i} = load volatile {}, ptr %ptr{i}, align 4", slot * 4, llvm_type(ty)).unwrap();
    }
}

/// Where a Plan's ring delays live, as byte offsets from one of the kernel's pointer arguments: per delay, its
/// write-index word and the first of its `capacity` history words.
pub(crate) struct Rings {
    base: &'static str,
    heads: Vec<u64>,
    storage: Vec<u64>,
    normalize_tap_heads: bool,
    carry_cursors: bool,
}

impl Rings {
    /// The internal ABI (CL07): each ring's index word and then its history, after the context's MXCSR words.
    pub(crate) fn internal(plan: &Plan) -> Self {
        let heads: Vec<u64> = (0..plan.delays.len()).map(|delay| plan.ring_head_offset(delay)).collect();
        Self { base: "%context", storage: heads.iter().map(|head| head + 4).collect(), heads,
               normalize_tap_heads: false, carry_cursors: false }
    }

    /// A public multichannel module (CL12): the rings are in the instance's own state, in the language's layout.
    /// After the parameter words come every delay's write-index word, in declaration order, and then every delay's
    /// history. `%parameters` points at the first parameter word, so the offsets depend on the Plan alone.
    pub(crate) fn public(plan: &Plan) -> Self {
        let (parameters, delays) = (plan.parameter_initial.len() as u64, plan.delays.len() as u64);
        let mut history = (parameters + delays) * 4;
        let mut storage = Vec::with_capacity(plan.delays.len());
        for delay in &plan.delays { storage.push(history); history += u64::from(delay.capacity) * 4; }
        Self { base: "%parameters", heads: (0..delays).map(|delay| (parameters + delay) * 4).collect(), storage,
               normalize_tap_heads: false, carry_cursors: false }
    }
}

/// Define `%v{i}` as the word ring `delay` received `d` ticks earlier, where `d` is the language's `tap_delay` of
/// `distance`. An I32 distance clamps to `1..=capacity`. An F32 distance takes 1 when it is not at least 1 (so a NaN
/// gives 1), `capacity` when it is not at most `capacity`, and is then rounded to nearest, ties to even: the clamped
/// value lies in `[1, 2^20]`, so adding and removing 2^23 under the kernel's round-to-nearest mode rounds it exactly,
/// and the conversion that follows is exact. The index is bounded again before the load, so no context content can
/// make the read leave the ring.
pub(crate) fn emit_tap(s: &mut String, plan: &Plan, rings: &Rings, i: usize, delay: u32, distance: &str, distance_ty: ScalarType) {
    let delay = delay as usize;
    emit_tap_distance(s, i, plan.delays[delay].capacity, distance, distance_ty);
    emit_tap_read(s, plan, rings, i, delay);
}

fn emit_tap_distance(s: &mut String, i: usize, capacity: u32, distance: &str, distance_ty: ScalarType) {
    if distance_ty == ScalarType::I32 {
        writeln!(s, "  %tap_low{i} = icmp slt i32 {distance}, 1\n  %tap_floor{i} = select i1 %tap_low{i}, i32 1, i32 {distance}\n  %tap_high{i} = icmp sgt i32 %tap_floor{i}, {capacity}\n  %tap_distance{i} = select i1 %tap_high{i}, i32 {capacity}, i32 %tap_floor{i}").unwrap();
    } else {
        let top = format!("0x{:016X}", f64::from(capacity).to_bits());
        let bias = format!("0x{:016X}", 8_388_608f64.to_bits());
        writeln!(s, "  %tap_ge{i} = call i1 @llvm.experimental.constrained.fcmp.f32(float {distance}, float 1.000000e+00, metadata !\"oge\", metadata !\"fpexcept.strict\") strictfp\n  %tap_floor{i} = select i1 %tap_ge{i}, float {distance}, float 1.000000e+00\n  %tap_le{i} = call i1 @llvm.experimental.constrained.fcmp.f32(float %tap_floor{i}, float {top}, metadata !\"ole\", metadata !\"fpexcept.strict\") strictfp\n  %tap_clamped{i} = select i1 %tap_le{i}, float %tap_floor{i}, float {top}\n  %tap_biased{i} = call float @llvm.experimental.constrained.fadd.f32(float %tap_clamped{i}, float {bias}, metadata !\"round.dynamic\", metadata !\"fpexcept.strict\") strictfp\n  %tap_rounded{i} = call float @llvm.experimental.constrained.fsub.f32(float %tap_biased{i}, float {bias}, metadata !\"round.dynamic\", metadata !\"fpexcept.strict\") strictfp\n  %tap_distance{i} = call i32 @llvm.experimental.constrained.fptosi.i32.f32(float %tap_rounded{i}, metadata !\"fpexcept.strict\") strictfp").unwrap();
    }
}

fn emit_tap_read(s: &mut String, plan: &Plan, rings: &Rings, i: usize, delay: usize) {
    let line = &plan.delays[delay];
    let capacity = line.capacity;
    let (base, head, storage) = (rings.base, rings.heads[delay], rings.storage[delay]);
    let read_head = if rings.carry_cursors && line.write.is_some() {
        let cursor = if rings.normalize_tap_heads { "ring_at" } else { "ring_read" };
        format!("%{cursor}{delay}")
    } else {
        writeln!(s, "  %tap_head_ptr{i} = getelementptr i8, ptr {base}, i64 {head}\n  %tap_head{i} = load volatile i32, ptr %tap_head_ptr{i}, align 4").unwrap();
        if rings.normalize_tap_heads {
            // Match the write cursor when the public state contains an invalid head.
            writeln!(s, "  %tap_head_ok{i} = icmp ult i32 %tap_head{i}, {capacity}\n  %tap_read_head{i} = select i1 %tap_head_ok{i}, i32 %tap_head{i}, i32 0").unwrap();
            format!("%tap_read_head{i}")
        } else {
            format!("%tap_head{i}")
        }
    };
    writeln!(s, "  %tap_back{i} = sub i32 {read_head}, %tap_distance{i}\n  %tap_wrap{i} = icmp slt i32 %tap_back{i}, 0\n  %tap_forward{i} = add i32 %tap_back{i}, {capacity}\n  %tap_at{i} = select i1 %tap_wrap{i}, i32 %tap_forward{i}, i32 %tap_back{i}\n  %tap_inside{i} = icmp ult i32 %tap_at{i}, {capacity}\n  %tap_index{i} = select i1 %tap_inside{i}, i32 %tap_at{i}, i32 0\n  %tap_index64_{i} = zext i32 %tap_index{i} to i64\n  %tap_base{i} = getelementptr i8, ptr {base}, i64 {storage}\n  %tap_ptr{i} = getelementptr float, ptr %tap_base{i}, i64 %tap_index64_{i}\n  %v{i} = load volatile float, ptr %tap_ptr{i}, align 4").unwrap();
}

fn emit_ring_cursor_load(s: &mut String, rings: &Rings, delay: usize, capacity: u32, normalized: &str) {
    let (base, head) = (rings.base, rings.heads[delay]);
    writeln!(s, "  %ring_head_ptr{delay} = getelementptr i8, ptr {base}, i64 {head}\n  %ring_head{delay} = load volatile i32, ptr %ring_head_ptr{delay}, align 4\n  %ring_inside{delay} = icmp ult i32 %ring_head{delay}, {capacity}\n  %{normalized}{delay} = select i1 %ring_inside{delay}, i32 %ring_head{delay}, i32 0").unwrap();
}

fn emit_ring_cursor_store(s: &mut String, delay: usize) {
    writeln!(s, "  store volatile i32 %ring_new{delay}, ptr %ring_head_ptr{delay}, align 4").unwrap();
}

/// Store `value` at ring `delay`'s write index and advance the index, wrapping at the capacity. An index outside
/// the ring is treated as 0, so the store stays inside the ring whatever the context holds.
pub(crate) fn emit_ring_write(s: &mut String, plan: &Plan, rings: &Rings, delay: usize, value: &str) {
    let capacity = plan.delays[delay].capacity;
    if !rings.carry_cursors {
        emit_ring_cursor_load(s, rings, delay, capacity, "ring_at");
    }
    let (base, storage) = (rings.base, rings.storage[delay]);
    writeln!(s, "  %ring_at64_{delay} = zext i32 %ring_at{delay} to i64\n  %ring_base{delay} = getelementptr i8, ptr {base}, i64 {storage}\n  %ring_slot{delay} = getelementptr float, ptr %ring_base{delay}, i64 %ring_at64_{delay}\n  store volatile float {value}, ptr %ring_slot{delay}, align 4\n  %ring_next{delay} = add i32 %ring_at{delay}, 1\n  %ring_last{delay} = icmp eq i32 %ring_next{delay}, {capacity}\n  %ring_new{delay} = select i1 %ring_last{delay}, i32 0, i32 %ring_next{delay}").unwrap();
    if !rings.carry_cursors { emit_ring_cursor_store(s, delay); }
}

/// CL18 (Claude): define `name` as one operator of the language's D029 to D035 applied to `a` (and `b`), on scalars
/// (`width` 1) or on vectors of `width` lanes, each lane as the scalar form. `vex` selects the VEX spelling of the
/// three SSE instructions written as inline assembly, for a kernel compiled with AVX2 (`llvm-lanes` wide).
/// - `Sqrt` is the constrained intrinsic, so it is `sqrtss`/`sqrtps` under the kernel's MXCSR and is never folded.
/// - `Min`, `Max` and `ToI32` are the instructions themselves (`minss a, b`, `maxss a, b`, `cvttss2si`), as the
///   language's own backend writes them: LLVM's `fptosi` is poison for a NaN or an out-of-range value, which the
///   language defines, and an `fcmp` with a `select` is `minss` only at some optimization levels.
/// - `Abs`, `IntNot` and the i32 operators are plain integer IR on the value's word, which is exact at any level.
///   A shift count is masked to its low five bits first, so no count is poison.
pub(crate) fn emit_operator(s: &mut String, name: &str, instruction: &Instruction, a: &str, b: &str, width: usize, vex: bool) {
    let vector = |scalar: &str| if width == 1 { scalar.to_owned() } else { format!("<{width} x {scalar}>") };
    let (f, i, bit) = (vector("float"), vector("i32"), vector("i1"));
    let k = |value: i32| if width == 1 { value.to_string() } else { format!("<{}>", vec![format!("i32 {value}"); width].join(", ")) };
    let v = if vex { "v" } else { "" };
    let ss = if width == 1 { "ss" } else { "ps" };
    match *instruction {
        Instruction::Unary(UnaryOp::Sqrt, _) => {
            let suffix = if width == 1 { "f32".to_owned() } else { format!("v{width}f32") };
            writeln!(s, "  {name} = call {f} @llvm.experimental.constrained.sqrt.{suffix}({f} {a}, metadata !\"round.dynamic\", metadata !\"fpexcept.strict\") strictfp").unwrap();
        }
        Instruction::Unary(UnaryOp::Abs, _) => writeln!(s, "  {name}.w = bitcast {f} {a} to {i}\n  {name}.m = and {i} {name}.w, {}\n  {name} = bitcast {i} {name}.m to {f}", k(i32::MAX)).unwrap(),
        Instruction::Unary(UnaryOp::IntAbs, _) => writeln!(s, "  {name}.n = sub {i} {}, {a}\n  {name}.s = icmp slt {i} {a}, {}\n  {name} = select {bit} {name}.s, {i} {name}.n, {i} {a}", k(0), k(0)).unwrap(),
        Instruction::Unary(UnaryOp::IntNot, _) => writeln!(s, "  {name} = xor {i} {a}, {}", k(-1)).unwrap(),
        Instruction::Unary(UnaryOp::ToI32, _) => {
            let (mnemonic, to) = if width == 1 { (format!("{v}cvttss2si"), "=r,x") } else { (format!("{v}cvttps2dq"), "=x,x") };
            writeln!(s, "  {name} = call {i} asm sideeffect \"{mnemonic} $1, $0\", \"{to}\"({f} {a}) strictfp").unwrap();
        }
        Instruction::Pair(op @ (PairOp::Min | PairOp::Max), ..) => {
            let which = if op == PairOp::Min { "min" } else { "max" };
            // AT&T order: the destination, `$0`, starts as `a`; the source is `b`, which is also what a tie or a NaN gives.
            let template = if vex { format!("v{which}{ss} $2, $0, $0") } else { format!("{which}{ss} $2, $0") };
            writeln!(s, "  {name} = call {f} asm sideeffect \"{template}\", \"=x,0,x\"({f} {a}, {f} {b}) strictfp").unwrap();
        }
        Instruction::Pair(op @ (PairOp::IntMin | PairOp::IntMax), ..) => {
            let predicate = if op == PairOp::IntMin { "slt" } else { "sgt" };
            writeln!(s, "  {name}.c = icmp {predicate} {i} {a}, {b}\n  {name} = select {bit} {name}.c, {i} {a}, {i} {b}").unwrap();
        }
        Instruction::Pair(op @ (PairOp::And | PairOp::Or | PairOp::Xor), ..) => {
            let operation = match op { PairOp::And => "and", PairOp::Or => "or", _ => "xor" };
            writeln!(s, "  {name} = {operation} {i} {a}, {b}").unwrap();
        }
        Instruction::Pair(op @ (PairOp::Shl | PairOp::Sar | PairOp::Shr), ..) => {
            let operation = match op { PairOp::Shl => "shl", PairOp::Sar => "ashr", _ => "lshr" };
            writeln!(s, "  {name}.k = and {i} {b}, {}\n  {name} = {operation} {i} {a}, {name}.k", k(31)).unwrap();
        }
        _ => unreachable!("emit_operator is called for the D029 to D035 operators"),
    }
}

fn emit_conversion(s: &mut String, i: usize, value: &str) {
    writeln!(s, "  %v{i} = call float @llvm.experimental.constrained.sitofp.f32.i32(i32 {value}, metadata !\"round.dynamic\", metadata !\"fpexcept.strict\") strictfp").unwrap();
}

fn llvm_type(ty: ScalarType) -> &'static str { match ty { ScalarType::F32 => "float", ScalarType::Bool => "i1", ScalarType::I32 => "i32" } }

fn integer_op(op: IntegerArithmetic) -> &'static str {
    match op { IntegerArithmetic::Add => "add", IntegerArithmetic::Sub => "sub", IntegerArithmetic::Mul => "mul" }
}

fn integer_predicate(op: Comparison) -> &'static str {
    match op { Comparison::Eq => "eq", Comparison::Ne => "ne", Comparison::Lt => "slt",
        Comparison::Le => "sle", Comparison::Gt => "sgt", Comparison::Ge => "sge" }
}

fn predicate(op: Comparison) -> &'static str {
    match op { Comparison::Eq => "oeq", Comparison::Ne => "une", Comparison::Lt => "olt",
        Comparison::Le => "ole", Comparison::Gt => "ogt", Comparison::Ge => "oge" }
}

fn emit_boolean(s: &mut String, i: usize, op: BooleanOp, a: &str, b: &str) {
    let op = match op { BooleanOp::And => "and", BooleanOp::Or => "or", BooleanOp::Eq => "icmp eq", BooleanOp::Ne => "xor" };
    writeln!(s, "  %v{i} = {op} i1 {a}, {b}").unwrap();
}
