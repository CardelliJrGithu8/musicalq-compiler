//! CL01 `llvm-lanes`: `mq_process_v1` emitted from a [`LanePlan`]; `mq_tick_v1` and the query stay
//! the `llvm` backend's, with the tick marked to keep SLP off it ([`mark_tick`]). Arithmetic, comparisons and conversion use the same constrained intrinsics,
//! now also on `<4 x ...>` vectors (`<8 x ...>` under AVX2 with `wide`), whose lanes round and flush
//! exactly like the scalar forms.
//! F32 literals keep the opaque identity, made once per distinct bit pattern.
use crate::lanes::{self, Commit, Cond, Item, LanePlan, Merge, Operand, Options, Place, Region, Unit};
use crate::plan::{Arithmetic, BooleanOp, Comparison, Instruction, IntegerArithmetic, Plan, ScalarType, FP_MODE};
use crate::Result;
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashMap};
use std::fmt::Write;

mod guarded_avx2;
mod guarded_image;
pub(crate) use guarded_image::verify as verify_guarded_image;

const TICK: &str = "define float @mq_tick_v1(";

/// The kernel's symbol: `mq_process_v1`, or for a multichannel Plan `mq_process_channels_v1` (CL13), as the `llvm`
/// backend names its block.
pub fn kernel_name(plan: &Plan) -> &'static str { if plan.channels.is_some() { "mq_process_channels_v1" } else { "mq_process_v1" } }

/// Where the kernel's definition starts in emitted text.
fn block_start(plan: &Plan) -> String { format!("\ndefine void @{}(", kernel_name(plan)) }

/// The `llvm` backend's tick, marked `noimplicitfloat` unless it already is. That attribute turns LLVM's SLP
/// vectorizer off for the tick alone. SLP packs nothing in this strict-FP scalar function (its machine code is identical without it), yet its
/// time grows faster than the square of the program: 16.2 of 17.7 s for 16 heavy voices. The kernel keeps the full
/// pipeline, where SLP does change code.
fn mark_tick(prefix: &str) -> Result<String> {
    let start = prefix.find(TICK).ok_or("internal: llvm tick function not found")?;
    let line = &prefix[start..start + prefix[start..].find('\n').unwrap_or(prefix.len() - start)];
    if line.contains(" noimplicitfloat ") { return Ok(prefix.to_owned()); }
    let close = start + prefix[start..].find(") ").ok_or("internal: llvm tick signature not found")?;
    Ok(format!("{} noimplicitfloat{}", &prefix[..=close], &prefix[close + 1..]))
}

pub fn emit(plan: &Plan, options: Options) -> Result<(String, LanePlan)> { emit_inner(plan, options, false) }

/// CL19 (Claude): `emit` for a Plan that may have tables, beside `emit`, which keeps refusing one. The tick and the
/// table constants are `llvm::emit_tables`'s; in the kernel a table operation of a lane class is `llvm::
/// emit_table_lanes` and one outside the lanes is the scalar `llvm::emit_table`. A Plan without tables gets `emit`'s
/// text.
pub fn emit_tables(plan: &Plan, options: Options) -> Result<(String, LanePlan)> { emit_inner(plan, options, true) }

fn emit_inner(plan: &Plan, options: Options, tables: bool) -> Result<(String, LanePlan)> {
    if options.pack_outputs { return Err("packed output lanes require a public SSA build".into()); }
    if options.guarded_avx2 && !options.wide { return Err("guarded lane dispatch needs a wide kernel".into()); }
    // A wide kernel would fault on a CPU without AVX2; refuse to make one where it could not run.
    if options.wide && !options.guarded_avx2 && !std::arch::is_x86_feature_detected!("avx2") {
        return Err("llvm-lanes wide needs a CPU with AVX2".into());
    }
    // The borrowed llvm tick refuses tables (C028); refuse them first, with the same message. CL13: ring delays and
    // channels are planned; a multichannel module has no tick to mark.
    if tables { crate::completion::require_none(plan)?; } else { crate::native::require_lanes(plan)?; }
    let lanes = lanes::plan(plan, options)?;
    let scalar = if tables { crate::llvm::emit_tables(plan, crate::llvm::Options::default(), crate::llvm::IntervalDivisions::Legacy)?.into_parts().0 } else { crate::llvm::emit(plan)? };
    let at = scalar.find(&block_start(plan)).ok_or("internal: llvm block function not found")?;
    let mut s = if plan.channels.is_some() { scalar[..at].to_owned() } else { mark_tick(&scalar[..at])? };
    if options.guarded_avx2 {
        guarded_avx2::emit(plan, &lanes, &mut s)?;
    } else {
        kernel(plan, &lanes, &mut s, plan.saved_mode_offset(), crate::llvm::Rings::internal(plan))?;
    }
    Ok((s, lanes))
}

/// The vector declarations, then the kernel, its caller's MXCSR saved at byte `fp` of `%context` and its ring delays
/// placed by `rings`.
fn kernel(plan: &Plan, lanes: &LanePlan, s: &mut String, fp: u32, rings: crate::llvm::Rings) -> Result<()> {
    let w = lanes.width;
    for op in ["fadd", "fsub", "fmul", "fdiv"] {
        writeln!(s, "declare <{w} x float> @llvm.experimental.constrained.{op}.v{w}f32(<{w} x float>, <{w} x float>, metadata, metadata) strictfp").unwrap();
    }
    for op in ["fcmp", "fcmps"] {
        writeln!(s, "declare <{w} x i1> @llvm.experimental.constrained.{op}.v{w}f32(<{w} x float>, <{w} x float>, metadata, metadata) strictfp").unwrap();
    }
    writeln!(s, "declare <{w} x float> @llvm.experimental.constrained.sitofp.v{w}f32.v{w}i32(<{w} x i32>, metadata, metadata) strictfp").unwrap();
    // CL18: only a Plan with a square root declares its vector form, so every other kernel's text is unchanged.
    if plan.values.iter().any(|v| matches!(v.instruction, Instruction::Unary(crate::plan::UnaryOp::Sqrt, _))) {
        writeln!(s, "declare <{w} x float> @llvm.experimental.constrained.sqrt.v{w}f32(<{w} x float>, metadata, metadata) strictfp").unwrap();
    }
    // CL19: a table cycle in a lane class truncates its scaled phase; only such a Plan declares the vector form.
    if lanes.classes.iter().any(|class| matches!(plan.values[class.members[0]].instruction, Instruction::TableCycle { .. })) {
        writeln!(s, "declare <{w} x i32> @llvm.experimental.constrained.fptosi.v{w}i32.v{w}f32(<{w} x float>, metadata) strictfp").unwrap();
    }
    if lanes.options.wide { s.push_str("declare void @llvm.x86.avx.vzeroupper()\n"); }
    Emitter { plan, lanes, setup: String::new(), body: String::new(), temp: 0, current: "loop".into(), renamed: HashMap::new(), in_rest: false, fp, rings }.block(s)
}

/// CL06: the kernel as the body of Codex's public SSA module, whose private context is the state words and then the
/// two FP words (`public::Layout::new_ssa`). Codex's declarations for that body, then the kernel; no tick, which the
/// public module does not have. Codex's wrapper renames the kernel `mq_public_body_v1` and inlines it. SSE2 only: a
/// public module's descriptor says SSE2 and no module can yet declare that it needs AVX2, and an AVX body would be
/// inlined into the SSE2 wrapper all the same (CL06 review, m2), so the public builder also refuses any VEX instruction
/// in a lanes module's listing ([`vex`]), before it links.
/// Every context word the body reads or writes is checked to lie inside the SSA context (CL06 review, m1).
pub fn emit_public_body(plan: &Plan, options: Options) -> Result<(String, LanePlan)> { emit_public_body_with(plan, options, false) }

/// CL19: `emit_public_body` for a Plan that may have tables, when the caller is a public table factory.
pub(crate) fn emit_public_body_with(plan: &Plan, options: Options, tables: bool) -> Result<(String, LanePlan)> {
    if options.wide || options.guarded_avx2 { return Err("public llvm-lanes is SSE2 only; a module cannot yet declare that it needs AVX2".into()); }
    if options.probe_depth != 0 { return Err("public llvm-lanes takes no stack probe; public frames stay below one page".into()); }
    // CL13: a channel Plan is the body of the multichannel wrapper; its ring delays live in the public state after
    // the parameters (CL12). CL14: a one-channel Plan's rings live there too.
    if plan.channels.is_some() { crate::native::require_public_channels_with(plan, tables)?; } else { crate::native::require_public_mono_with(plan, true, tables)?; }
    let lanes = lanes::plan(plan, options)?;
    let ssa = crate::llvm::emit_ssa_block_with(plan, crate::llvm::Literals::Legacy, tables)?;
    let at = ssa.find(&block_start(plan)).ok_or("internal: llvm SSA block function not found")?;
    let mut s = ssa[..at].to_owned();
    let rings = if plan.delays.is_empty() { crate::llvm::Rings::internal(plan) } else { crate::llvm::Rings::public(plan) };
    kernel(plan, &lanes, &mut s, (plan.state_initial.len() * 4) as u32, rings)?;
    // The SSA context is the state words and two FP words; every `%context` address in the body is a constant offset.
    let bytes = (plan.state_initial.len() + 2) * 4;
    let body = &s[s.find(&block_start(plan)).ok_or("internal: kernel not found")?..];
    // Any other use of `%context` (another address form, a copy) would escape this check (CL06 follow-up review).
    let parameter = body.lines().filter(|line| line.starts_with("define ")).map(|line| line.matches("%context").count()).sum::<usize>();
    if body.matches("%context").count() != parameter + body.matches("getelementptr i8, ptr %context, i64 ").count() {
        return Err("internal: the public body uses %context other than at a constant offset".into());
    }
    for tail in body.split("getelementptr i8, ptr %context, i64 ").skip(1) {
        let offset: usize = tail[..tail.find(|c: char| !c.is_ascii_digit()).unwrap_or(tail.len())].parse()
            .map_err(|_| "internal: a context address that is not a constant offset")?;
        if offset + 4 > bytes { return Err(format!("internal: the public body addresses context byte {offset}, past the {bytes}-byte SSA context")); }
    }
    Ok((s, lanes))
}

/// The deepest stack an inline probe will cover: 64 KiB, at most 16 reads. Each read is 7 bytes of prologue, and
/// Win64 unwind data counts the prologue in one byte (255 at most): 16 reads plus the heaviest prologue LLVM emits
/// here (8 pushes, 10 XMM saves, frame pointer, realignment) measured 219 bytes; 24 reads overflow it (CL03 review).
pub const MAX_PROBE_DEPTH: u32 = 16 * 4096;

/// Offsets below the entry rsp that the probe reads, top down: every page boundary above `depth`, then `depth`
/// itself, the deepest byte the kernel touches. No two reads are more than a page apart, so no page is skipped,
/// and the last read is exactly where `__chkstk` would stop.
pub fn probe_offsets(depth: u32) -> Vec<u32> {
    let mut offsets: Vec<u32> = (1..).map(|k| k * 4096).take_while(|o| *o < depth).collect();
    offsets.push(depth);
    offsets
}

/// Machine code run at `mq_process_v1`'s entry, before its prologue: `test dword ptr [rsp - offset], eax` for each
/// of [`probe_offsets`]. Each read commits the stack's guard page and moves it one page down, as `__chkstk` does,
/// without a call. The reads change only flags, which no caller expects kept, and rsp is untouched, so the unwind
/// codes, which start after these bytes, stay exact.
fn probe_prologue(depth: u32) -> String {
    let mut bytes: Vec<u8> = Vec::new();
    for offset in probe_offsets(depth) {
        bytes.extend([0x85, 0x84, 0x24]);
        bytes.extend((-(offset as i32)).to_le_bytes());
    }
    format!("[{} x i8] [{}]", bytes.len(), bytes.iter().map(|b| format!("i8 {}", *b as i8)).collect::<Vec<_>>().join(", "))
}

/// Instructions of one function in an llvm-objdump listing.
fn function_lines<'a>(disassembly: &'a str, name: &str) -> Vec<&'a str> {
    disassembly.lines().skip_while(|l| !l.contains(&format!("<{name}>:"))).skip(1).take_while(|l| !l.trim().is_empty()).collect()
}

fn hex(text: &str) -> Option<u64> { u64::from_str_radix(text.trim().trim_start_matches("0x"), 16).ok() }

/// Bytes a prologue lowers rsp by: 8 per push before its frame allocation, the allocation, and the alignment of any
/// `and rsp, -m` (at most m). `frame` is the allocation when the listing states it another way (a refused build's
/// `mov eax, N; call __chkstk; sub rsp, rax`). Refuses a second allocation or a push after the first.
fn prologue_depth(lines: &[&str], frame: Option<u64>) -> std::result::Result<u64, String> {
    let at = lines.iter().position(|l| l.contains("sub\trsp")).ok_or("no `sub rsp` in the kernel")?;
    if lines[at + 1..].iter().any(|l| l.contains("sub\trsp") || l.contains("\tpush")) {
        return Err("the kernel lowers rsp more than once".into());
    }
    let pushes = lines[..at].iter().filter(|l| l.contains("\tpush")).count() as u64;
    let allocation = match frame { Some(n) => n, None => lines[at].split("sub\trsp, ").nth(1).and_then(hex).ok_or("`sub rsp` without an immediate")? };
    let mut realign = 0;
    for line in lines.iter().filter(|l| l.contains("and\trsp, -0x")) {
        realign = realign.max(line.split("and\trsp, -").nth(1).and_then(hex).ok_or("unreadable `and rsp`")?);
    }
    Ok(8 * pushes + allocation + realign)
}

/// The depth a refused build wanted `__chkstk` to cover: its prologue with LLVM's `mov eax, N` as the allocation.
fn refused_depth(listing: &str, kernel: &str) -> Option<u64> {
    let lines = function_lines(listing, kernel);
    let call = lines.iter().position(|l| l.contains("\tcall"))?;
    let frame = lines[..call].iter().rev().find_map(|l| l.split("mov\teax, ").nth(1).and_then(hex))?;
    prologue_depth(&lines, Some(frame)).ok()
}

/// Check a probed kernel: its listing starts with exactly the planned reads, and its prologue reaches no deeper
/// than the last of them.
fn verify_probe(disassembly: &str, depth: u32, kernel: &str) -> std::result::Result<u64, String> {
    let lines = function_lines(disassembly, kernel);
    let offsets = probe_offsets(depth);
    for (k, offset) in offsets.iter().enumerate() {
        let expected = format!("test\tdword ptr [rsp - 0x{offset:x}], eax");
        if !lines.get(k).is_some_and(|l| l.contains(&expected)) {
            return Err(format!("probe {} of {} is not the kernel's instruction {}: expected `{expected}`", k + 1, offsets.len(), k + 1));
        }
    }
    let built = prologue_depth(&lines[offsets.len()..], None)?;
    if built > u64::from(depth) { return Err(format!("stack depth {built} passes the probed depth {depth}")); }
    Ok(built)
}

/// Every `ret` must follow the stack restore, as Win64's unwinder expects of an epilogue (`add rsp` or `lea rsp`,
/// then pops). A `vzeroupper` between them leaves one instruction the unwinder reads as body (CL03 review, major).
fn check_epilogues(disassembly: &str, kernel: &str) -> Result<()> {
    let lines = function_lines(disassembly, kernel);
    if !lines.iter().any(|l| l.contains("sub\trsp") || l.contains("\tpush")) { return Ok(()); }
    for (i, _) in lines.iter().enumerate().filter(|(_, l)| l.contains("\tret")) {
        if !lines[..i].last().is_some_and(|p| p.contains("add\trsp") || p.contains("lea\trsp") || p.contains("\tpop")) {
            return Err(format!("{kernel} has a `ret` outside a Win64 epilogue: `{}`", lines[..i].last().unwrap_or(&"").trim()));
        }
    }
    Ok(())
}

/// Put `line` first in a build's `lanes.txt`.
fn report(artifact: &crate::artifact::Artifact, line: String) -> Result<()> {
    let path = artifact.dll.with_extension("lanes.txt");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    std::fs::write(&path, format!("{line}\n{text}")).map_err(|e| e.to_string())
}

/// The first line of `lanes.txt` when guards made a build fail and it was rebuilt without them.
pub const GUARDS_FAILED: &str = "fallback: guards failed";

/// Build `options` through [`build_ladder`]. Guards are an optimization and must never make a valid program
/// unbuildable: if a build whose plan has guards fails for any reason, it is rebuilt without guards, which is CL03's
/// module, and `lanes.txt` starts with [`GUARDS_FAILED`] and the error (CL04 review, B1). The tests refuse that line.
pub fn build_with_fallback(plan: &Plan, options: Options, dir: &std::path::Path, opt: u8) -> Result<crate::artifact::Artifact> { build_with_fallback_inner(plan, options, dir, opt, false) }

/// CL19: `build_with_fallback` through the table factory (`artifact::build_lanes_tables`).
pub(crate) fn build_tables_with_fallback(plan: &Plan, options: Options, dir: &std::path::Path, opt: u8) -> Result<crate::artifact::Artifact> { build_with_fallback_inner(plan, options, dir, opt, true) }

fn build_with_fallback_inner(plan: &Plan, options: Options, dir: &std::path::Path, opt: u8, tables: bool) -> Result<crate::artifact::Artifact> {
    match build_ladder(plan, options, dir, opt, tables) {
        Err(error) if options.blocks && lanes::plan(plan, options).is_ok_and(|l| !l.guards.is_empty()) => {
            let artifact = build_ladder(plan, Options { blocks: false, ..options }, dir, opt, tables)
                .map_err(|again| format!("{error}; and without guards: {again}"))?;
            report(&artifact, format!("{GUARDS_FAILED} ({}); built without guards", error.lines().next().unwrap_or("")))?;
            Ok(artifact)
        }
        result => result,
    }
}

/// True for a public build refused only for its stack: a probe call, or a linked frame at the page bound.
/// Codex's call gate names each call's class in its message; only `__chkstk` (`stack_probe`) calls are about the stack.
/// The linked image's frame check shares one message with a save outside the frame, which no LLVM prologue makes.
fn public_stack_refusal(error: &str) -> bool {
    let calls = error.contains("helper call or stack probe") && error.contains("; stack_probe ")
        && !["; helper_call ", "; indirect_call ", "; unresolved_call "].iter().any(|other| error.contains(other));
    calls || error.contains("actual stack frame reaches page bound")
}

/// When Codex's object diagnostics cannot read an object they name its calls `unresolved_call`. The listing then
/// decides: every call must be LLVM's Win64 stack probe, `mov eax, N` / `call` / `sub rsp, rax`.
fn probe_only_calls(listing: &str) -> bool {
    let lines: Vec<&str> = listing.lines().collect();
    let calls: Vec<usize> = (0..lines.len()).filter(|i| lines[*i].contains("\tcall")).collect();
    !calls.is_empty() && calls.iter().all(|&i| i > 0 && i + 1 < lines.len()
        && lines[i - 1].contains("\tmov\teax, 0x") && lines[i + 1].contains("\tsub\trsp, rax"))
}

/// A public build refused only for its stack ([`public_stack_refusal`]), or, when Codex's diagnostics could not read
/// the object, one whose listing in `dir` holds only probe calls ([`probe_only_calls`]). Every rung of the public
/// ladder asks this, the guarded one included (CL06 follow-up review, N3).
fn stack_refusal(error: &str, dir: &std::path::Path) -> bool {
    public_stack_refusal(error) || (error.contains("helper call or stack probe") && error.contains("object diagnostics unavailable")
        && std::fs::read_to_string(dir.join("public-llvm-lanes.disassembly.txt")).is_ok_and(|l| probe_only_calls(&l)))
}

/// The mnemonic and operands of an `llvm-objdump -d` instruction line (`  addr: bytes<TAB>mnemonic<TAB>operands`),
/// with the encoding bytes; `None` for any other line, such as the file header, which holds the object's path.
fn instruction(line: &str) -> Option<(Vec<u8>, &str, &str)> {
    let mut fields = line.split('\t');
    let (address, bytes) = fields.next()?.trim().split_once(':')?;
    if address.is_empty() || !address.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let bytes: Vec<u8> = bytes.split_whitespace().map(|b| u8::from_str_radix(b, 16).ok().filter(|_| b.len() == 2)).collect::<Option<_>>()?;
    let mnemonic = fields.next()?.trim();
    if bytes.is_empty() || mnemonic.is_empty() { return None; }
    Some((bytes, mnemonic, fields.next().unwrap_or("").trim()))
}

/// True when a disassembly line is a VEX- or EVEX-encoded instruction. Instruction lines only: the listing's first
/// line holds the object's path, which may contain anything (CL06 follow-up review, N1). Three independent signs:
/// - the encoding: in 64-bit mode `c4`, `c5` (VEX) and `62` (EVEX) after the only prefixes VEX allows (segment
///   overrides, `67`) are always the vector extensions, never `les`, `lds` or `bound`;
/// - the mnemonic: every AVX mnemonic starts with `v`, and the only other x86 ones that do (`verr`, `verw`) are not
///   emitted by a compiler;
/// - a `ymm`/`zmm` register among the operands (symbol names in `<...>` and comments after `#` are not operands).
pub(crate) fn vex(line: &str) -> bool {
    let Some((bytes, mnemonic, operands)) = instruction(line) else { return false };
    let opcode = bytes.iter().find(|b| !matches!(b, 0x26 | 0x2e | 0x36 | 0x3e | 0x64 | 0x65 | 0x67));
    let operands = &operands[..operands.find(&['<', '#'][..]).unwrap_or(operands.len())];
    matches!(opcode, Some(0xc4 | 0xc5 | 0x62))
        || (mnemonic.starts_with('v') && !matches!(mnemonic, "verr" | "verw"))
        || operands.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| (word.starts_with("ymm") || word.starts_with("zmm"))
            && word.len() > 3 && word[3..].bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) fn packed_arithmetic(line: &str) -> bool {
    instruction(line).is_some_and(|(_, mnemonic, _)| matches!(mnemonic, "addps" | "subps" | "mulps" | "divps"))
}

/// CL06: build a public `aud` module whose body is the `llvm-lanes` kernel, through Codex's public builder with SSA
/// storage and every one of its gates. Public frames must stay below one page (no probe), so a body that passes the
/// bound is retried with lighter exact options, first without hoisting, then also without resident state, then, for a
/// plan with guards, the same three without guards, and last, for a plan with vectors, the scalar kernel with none of
/// them. A guarded body refused for any other reason is rebuilt without guards, as [`build_with_fallback`] does. The
/// module's `lanes.txt` starts with the attempts refused before the one built.
pub fn build_public(program: &musicalqlang::ir::Program, options: Options, dir: &std::path::Path, opt: u8, events: bool,
    wrapper: crate::public::LlvmOptions) -> Result<crate::public::Artifact> { build_public_inner(program, options, dir, opt, events, wrapper, false) }

/// CL19: `build_public` through the public table factory (`public::build_tables`), with the same ladder.
pub fn build_public_tables(program: &musicalqlang::ir::Program, options: Options, dir: &std::path::Path, opt: u8, events: bool,
    wrapper: crate::public::LlvmOptions) -> Result<crate::public::Artifact> { build_public_inner(program, options, dir, opt, events, wrapper, true) }

fn build_public_inner(program: &musicalqlang::ir::Program, options: Options, dir: &std::path::Path, opt: u8, events: bool,
    wrapper: crate::public::LlvmOptions, tables: bool) -> Result<crate::public::Artifact> {
    use crate::{artifact::Backend, public::{self, Storage}};
    let plan = public::lower_with_storage(program, Storage::Ssa)?;
    let build = |o: Options| if tables { public::build_tables(program, Backend::LlvmLanes(o), dir, opt, events, wrapper) }
        else { public::build_with_llvm_options(program, Backend::LlvmLanes(o), dir, opt, events, Storage::Ssa, wrapper) };
    let rungs = [options, Options { hoist: false, ..options }, Options { resident: false, hoist: false, ..options }];
    let mut ladder = if options.pack_outputs { vec![options] } else { rungs.to_vec() };
    // Guards raise a frame too: a guarded region keeps its values live across its branch. When every guarded rung passes
    // the bound, the same rungs are tried without guards (CL06 follow-up review: the reviewer's `gbank25x8`). Guards
    // come off last because they skip most of a control block's work, 3-4x on CL04's pad, more than hoisting or
    // residency saves: an engineering judgment, not measured program by program.
    if !options.pack_outputs && options.blocks && lanes::plan(&plan, options).is_ok_and(|l| !l.guards.is_empty()) {
        ladder.extend(rungs.map(|o| Options { blocks: false, ..o }));
    }
    // Lanes raise a frame too. When every rung with lanes passes the bound, the last is the lightest exact build this
    // backend has: the scalar kernel, without residency, hoisting or guards. It gives up the lanes' speed, but a program
    // with an exact build is never refused (CL06 second follow-up review: `gbank27x8`, `gbank28x8`).
    if !options.pack_outputs && options.lanes && lanes::plan(&plan, options).is_ok_and(|l| l.vectors > 0) {
        ladder.push(Options { lanes: false, resident: false, hoist: false, blocks: false, ..options });
    }
    ladder.dedup();
    let mut refused: Vec<String> = Vec::new();
    for attempt in ladder {
        // A guarded body refused for anything but its stack is rebuilt without guards (CL04 review, B1).
        let (built, used) = match build(attempt) {
            Err(error) if !options.pack_outputs && !stack_refusal(&error, dir) && attempt.blocks
                && lanes::plan(&plan, attempt).is_ok_and(|l| !l.guards.is_empty()) => {
                refused.push(format!("{} ({GUARDS_FAILED}: {})", attempt.name(), error.lines().next().unwrap_or("")));
                let unguarded = Options { blocks: false, ..attempt };
                (build(unguarded), unguarded)
            }
            result => (result, attempt),
        };
        match built {
            Ok(artifact) => {
                // What was built, and what was refused before it: first in `lanes.txt`, and in the metadata.
                let path = artifact.dll.with_extension("lanes.txt");
                let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                let first = if refused.is_empty() { format!("built with {}", used.name()) } else { format!("fallback: {}; built with {}", refused.join("; "), used.name()) };
                std::fs::write(&path, format!("{first}\n{text}")).map_err(|e| e.to_string())?;
                let metadata = artifact.dll.with_extension("metadata.json");
                let original = std::fs::read_to_string(&metadata).map_err(|e| e.to_string())?;
                let prefix = original.strip_suffix("\n}\n").ok_or("public metadata boundary missing")?;
                let prefix = if refused.is_empty() { prefix.to_owned() } else { prefix.replacen("\"fallback\":false", "\"fallback\":true", 1) };
                let quoted = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
                std::fs::write(&metadata, format!("{prefix},\n  \"llvm_lanes_options\":{},\n  \"llvm_lanes_refused\":[{}]\n}}\n",
                    quoted(&used.name()), refused.iter().map(|r| quoted(r)).collect::<Vec<_>>().join(", "))).map_err(|e| e.to_string())?;
                return Ok(artifact);
            }
            Err(error) if !options.pack_outputs && stack_refusal(&error, dir) => refused.push(format!("{} (public stack bound)", used.name())),
            Err(error) => return Err(error),
        }
    }
    Err(format!("public llvm-lanes passes the public stack bound under every option set: {}", refused.join("; ")))
}

/// Build `options`. When the kernel's frame passes one page, LLVM's probe is a `__chkstk` call, which the build
/// refuses; then retry the same options with an inline probe to the depth the refused prologue reaches (CL03). When
/// that depth passes [`MAX_PROBE_DEPTH`], or the probed build or its check fails, retry with lighter exact options:
/// first without hoisting, then also without resident state. `lanes.txt` records every attempt.
fn build_ladder(plan: &Plan, options: Options, dir: &std::path::Path, opt: u8, tables: bool) -> Result<crate::artifact::Artifact> {
    use crate::artifact::Backend;
    // CL19: the same ladder through the table factory when asked.
    let build_exact = |plan: &Plan, backend: Backend, dir: &std::path::Path, opt: u8| if tables { crate::artifact::build_exact_tables(plan, backend, dir, opt) } else { crate::artifact::build_exact(plan, backend, dir, opt) };
    let listing = |artifact: &crate::artifact::Artifact| std::fs::read_to_string(artifact.dll.with_extension("disassembly.txt")).map_err(|e| e.to_string());
    let kernels: &[&str] = if options.guarded_avx2 {
        &[guarded_avx2::SSE2, guarded_avx2::AVX2]
    } else {
        &[kernel_name(plan)]
    };
    let mut ladder = vec![options, Options { hoist: false, ..options }, Options { resident: false, hoist: false, ..options }];
    ladder.dedup();
    let mut refused = Vec::new();
    for attempt in ladder {
        match build_exact(plan, Backend::LlvmLanes(attempt), dir, opt) {
            Ok(artifact) => {
                let text = listing(&artifact)?;
                for kernel in kernels { check_epilogues(&text, kernel)?; }
                if !refused.is_empty() {
                    report(&artifact, format!("fallback: {} refused; built with {}", refused.join("; "), attempt.name()))?;
                }
                return Ok(artifact);
            }
            Err(error) if error.contains("unsupported call") && attempt.probe_depth == 0 => {
                // The refused listing is in the build's command log; its prologue names the depth LLVM wanted probed.
                let log = std::fs::read_to_string(dir.join("llvm-lanes.commands.txt")).unwrap_or_default();
                let Some(depth) = kernels.iter().filter_map(|kernel| refused_depth(&log, kernel)).max()
                    else { refused.push(format!("{} (stack probe; frame unreadable)", attempt.name())); continue };
                if depth > u64::from(MAX_PROBE_DEPTH) { refused.push(format!("{} (stack probe; depth {depth})", attempt.name())); continue; }
                let probed = Options { probe_depth: depth as u32, ..attempt };
                let checked = build_exact(plan, Backend::LlvmLanes(probed), dir, opt).and_then(|artifact| {
                    let text = listing(&artifact)?;
                    let mut built = 0;
                    for kernel in kernels {
                        built = built.max(verify_probe(&text, probed.probe_depth, kernel)?);
                        check_epilogues(&text, kernel)?;
                    }
                    Ok((artifact, built))
                });
                match checked {
                    Ok((artifact, built)) => {
                        let mut line = format!("probe: {} needs {depth} bytes of stack; built with {} (inline probe, {} reads, stack depth {built})",
                            attempt.name(), probed.name(), probe_offsets(probed.probe_depth).len());
                        if !refused.is_empty() { line = format!("fallback: {} refused; {line}", refused.join("; ")); }
                        report(&artifact, line)?;
                        return Ok(artifact);
                    }
                    Err(error) => refused.push(format!("{} (inline probe failed: {error})", probed.name())),
                }
            }
            Err(error) if error.contains("unsupported call") => refused.push(format!("{} (stack probe)", attempt.name())),
            Err(error) => return Err(error),
        }
    }
    Err(format!("generated kernel contains an unsupported call under every llvm-lanes option set: {}", refused.join("; ")))
}

pub(crate) fn verify_internal_dispatch(plan: &Plan, listing: &str) -> Result<()> {
    guarded_avx2::verify_listing(listing, plan)
}

/// True when LLVM may prove Plan values `x` and `y` equal: one value, equal literals, one parameter, state, input or
/// rate read, or plain-IR operations of equal operands, which it merges. Constrained FP operations (`Binary`,
/// `Compare`, `ToF32`) are equal only to themselves. Past `depth` it answers true, the safe side.
fn same_value(plan: &Plan, x: usize, y: usize, depth: u32) -> bool {
    use Instruction::*;
    if x == y || depth == 0 { return true; }
    let same = |a: usize, b: usize| same_value(plan, a, b, depth - 1);
    match (&plan.values[x].instruction, &plan.values[y].instruction) {
        (Constant(a), Constant(b)) => a == b,
        (IntConstant(a), IntConstant(b)) => a == b,
        (BoolConstant(a), BoolConstant(b)) => a == b,
        (Parameter(a), Parameter(b)) | (State(a), State(b)) => a == b,
        (Input, Input) | (SampleRate, SampleRate) => true,
        (InputChannel(a), InputChannel(b)) => a == b,
        (Neg(a), Neg(b)) | (Not(a), Not(b)) | (IntNeg(a), IntNeg(b)) => same(*a, *b),
        (Boolean(o, a, b), Boolean(p, c, d)) => o == p && same(*a, *c) && same(*b, *d),
        (IntBinary(o, a, b), IntBinary(p, c, d)) => o == p && same(*a, *c) && same(*b, *d),
        (IntCompare(o, a, b), IntCompare(p, c, d)) => o == p && same(*a, *c) && same(*b, *d),
        (Select(c, a, b), Select(d, e, f)) => same(*c, *d) && same(*a, *e) && same(*b, *f),
        // CL18: `Abs`, `IntAbs`, `IntNot` and the i32 pair operators are plain IR, which LLVM merges. `Sqrt` is a
        // constrained operation and `Min`, `Max` and `ToI32` are inline assembly: each is equal only to itself.
        (Unary(o, a), Unary(p, b)) => o == p && !matches!(o, crate::plan::UnaryOp::Sqrt | crate::plan::UnaryOp::ToI32) && same(*a, *b),
        (Pair(o, a, b), Pair(p, c, d)) => o == p && !o.float() && same(*a, *c) && same(*b, *d),
        _ => false,
    }
}

/// True when F32 value `v` may hold a subnormal word: a raw word (a parameter, state, input sample or the rate), a
/// subnormal literal, or a negation or select of one, which copy bits. Arithmetic results never do: FTZ (0x9FC0)
/// flushes them. Past `depth` it answers true, the safe side.
fn may_be_subnormal(plan: &Plan, v: usize, depth: u32) -> bool {
    use Instruction::*;
    if depth == 0 { return true; }
    match plan.values[v].instruction {
        Constant(bits) => bits & 0x7f80_0000 == 0 && bits & 0x007f_ffff != 0,
        // CL13: an input channel's sample and a ring's history word are raw words too.
        Parameter(_) | State(_) | Input | InputChannel(_) | SampleRate | Tap { .. } => true,
        // CL18: `abs` copies its operand's low 31 bits. `sqrt`, `min` and `max` are SSE instructions under DAZ and
        // FTZ, which never give a subnormal.
        Neg(a) | Unary(crate::plan::UnaryOp::Abs, a) => may_be_subnormal(plan, a, depth - 1),
        Select(_, a, b) => may_be_subnormal(plan, a, depth - 1) || may_be_subnormal(plan, b, depth - 1),
        _ => false,
    }
}

/// A select LLVM may turn into minss/maxss or minps/maxps: one whose condition, through any `Not`, is an ordered float
/// compare of the select's own two arms. SSE2 has no blend, so `select(x > k, k, x)` on vectors becomes `minps` at
/// -O3. Under DAZ (0x9FC0) those instructions return a subnormal arm as zero, and a select must copy its arm's bits;
/// only arms that may be subnormal need it, so clamps of computed values keep min/max. Found by the language session,
/// 2026-10-06; tested by `clamp_selects_keep_subnormal_bits_in_every_backend`.
fn min_max_shaped(plan: &Plan, select: usize) -> bool {
    let Instruction::Select(mut c, t, f) = plan.values[select].instruction else { return false };
    while let Instruction::Not(inner) = plan.values[c].instruction { c = inner; }
    let Instruction::Compare(op, a, b) = plan.values[c].instruction else { return false };
    if matches!(op, Comparison::Eq | Comparison::Ne) { return false; }
    if !may_be_subnormal(plan, t, 12) && !may_be_subnormal(plan, f, 12) { return false; }
    let same = |x: usize, y: usize| same_value(plan, x, y, 12);
    (same(t, a) && same(f, b)) || (same(t, b) && same(f, a))
}

fn scalar_type(ty: ScalarType) -> &'static str { match ty { ScalarType::F32 => "float", ScalarType::I32 => "i32", ScalarType::Bool => "i1" } }
fn vector_type(ty: ScalarType, width: usize) -> String { format!("<{width} x {}>", scalar_type(ty)) }
/// A value of IR type `ty` for a path where no select will read it.
fn zero(ty: &str) -> &'static str { match ty { "float" => "0.0", "i32" => "0", "i1" => "false", _ => "zeroinitializer" } }
/// A constant vector of `width` copies of `item` (a typed scalar such as `i1 true`).
fn repeat(item: &str, width: usize) -> String { format!("<{}>", vec![item; width].join(", ")) }
fn storage(ty: ScalarType) -> &'static str { if ty == ScalarType::F32 { "float" } else { "i32" } }

fn float_op(op: Arithmetic) -> &'static str { match op { Arithmetic::Add => "fadd", Arithmetic::Sub => "fsub", Arithmetic::Mul => "fmul", Arithmetic::Div => "fdiv" } }
fn float_predicate(op: Comparison) -> &'static str {
    match op { Comparison::Eq => "oeq", Comparison::Ne => "une", Comparison::Lt => "olt", Comparison::Le => "ole", Comparison::Gt => "ogt", Comparison::Ge => "oge" }
}
fn integer_predicate(op: Comparison) -> &'static str {
    match op { Comparison::Eq => "eq", Comparison::Ne => "ne", Comparison::Lt => "slt", Comparison::Le => "sle", Comparison::Gt => "sgt", Comparison::Ge => "sge" }
}
fn integer_op(op: IntegerArithmetic) -> &'static str { match op { IntegerArithmetic::Add => "add", IntegerArithmetic::Sub => "sub", IntegerArithmetic::Mul => "mul" } }
fn boolean(op: BooleanOp) -> &'static str { match op { BooleanOp::And => "and", BooleanOp::Or => "or", BooleanOp::Eq => "icmp eq", BooleanOp::Ne => "xor" } }

/// `current` is the block the body is being written into; skips and guards add blocks, and the last one ends the
/// frame. After a guard closes, `renamed` maps each value it merged to the phi that holds it on both paths.
/// `in_rest` is set while a vector's rest skip is written; its classes extract nothing (CL02).
/// `fp` is the byte offset in `%context` of the caller's saved MXCSR word; the kernel's own mode word follows it.
/// `rings` places the Plan's ring delays (CL13): after the context's MXCSR words, or in a public module's state.
struct Emitter<'a> { plan: &'a Plan, lanes: &'a LanePlan, setup: String, body: String, temp: usize, current: String, renamed: HashMap<String, String>, in_rest: bool, fp: u32,
    rings: crate::llvm::Rings }

impl Emitter<'_> {
    fn fresh(&mut self) -> String { self.temp += 1; format!("%t{}", self.temp) }
    fn vt(&self, ty: ScalarType) -> String { vector_type(ty, self.lanes.width) }
    fn out(&mut self, invariant: bool) -> &mut String { if invariant { &mut self.setup } else { &mut self.body } }
    fn resident(&self) -> bool { self.lanes.options.resident }

    /// Scalar operand text of Plan value `v`.
    fn name(&self, v: usize) -> String {
        match self.plan.values[v].instruction {
            Instruction::Input if self.lanes.place[v] == Place::Scalar => "%sample".into(),
            Instruction::InputChannel(channel) if self.lanes.place[v] == Place::Scalar => format!("%sample{channel}"),
            Instruction::SampleRate if self.lanes.place[v] == Place::Scalar => "%rate".into(),
            Instruction::Constant(bits) if self.lanes.place[v] == Place::Scalar => format!("%k{bits:08x}"),
            Instruction::BoolConstant(value) if self.lanes.place[v] == Place::Scalar => value.to_string(),
            Instruction::IntConstant(value) if self.lanes.place[v] == Place::Scalar => value.to_string(),
            Instruction::State(slot) if self.lanes.place[v] == Place::Scalar && self.resident() && !self.lanes.lane_slot.contains_key(&slot) => format!("%s{slot}"),
            _ => self.resolve(format!("%v{v}")),
        }
    }

    /// The name a value is read by here: its own, or the phi a guard that computed it merged it into.
    fn resolve(&self, name: String) -> String { self.renamed.get(&name).cloned().unwrap_or(name) }

    /// Vector operand text of class `c`.
    fn class_name(&self, c: usize) -> String {
        let member = self.lanes.classes[c].members[0];
        match self.plan.values[member].instruction {
            Instruction::State(slot) if self.resident() => format!("%ls{}", self.lanes.lane_slot[&slot].0),
            _ => self.resolve(format!("%c{c}")),
        }
    }

    fn operand(&self, o: Operand) -> String {
        match o {
            Operand::Class(c) => self.class_name(c),
            Operand::Uniform(u) => self.resolve(format!("%u{u}")),
            Operand::Gather(_) => unreachable!("class() builds gathered operands in place"),
        }
    }

    /// Name of class `c` after its vector's skip join, where one exists.
    fn outer(&self, c: usize) -> String {
        match self.lanes.skip_of.get(&c) {
            Some(k) if self.lanes.skips[*k].merges.iter().any(|(m, _)| *m == c) => format!("%m{c}"),
            _ => self.class_name(c),
        }
    }

    fn first_member(&self, c: usize) -> usize { *self.lanes.classes[c].members[..self.lanes.classes[c].real].iter().min().unwrap() }

    fn splat(&mut self, invariant: bool, ty: ScalarType, scalar: &str, name: &str) {
        let t = self.fresh();
        let (scalar_ty, vector, w) = (scalar_type(ty), self.vt(ty), self.lanes.width);
        writeln!(self.out(invariant), "  {t} = insertelement {vector} poison, {scalar_ty} {scalar}, i64 0\n  {name} = shufflevector {vector} {t}, {vector} poison, <{w} x i32> zeroinitializer").unwrap();
    }

    fn build(&mut self, invariant: bool, ty: ScalarType, scalars: &[String], name: &str) {
        if scalars.iter().all(|x| *x == scalars[0]) { return self.splat(invariant, ty, &scalars[0].clone(), name); }
        let (scalar_ty, vector) = (scalar_type(ty), self.vt(ty));
        let mut previous = "poison".to_owned();
        for (lane, scalar) in scalars.iter().enumerate() {
            let next = if lane + 1 == scalars.len() { name.to_owned() } else { self.fresh() };
            writeln!(self.out(invariant), "  {next} = insertelement {vector} {previous}, {scalar_ty} {scalar}, i64 {lane}").unwrap();
            previous = next;
        }
    }

    /// Load one 32-bit storage word as a typed scalar named `value`.
    fn load_into(&mut self, invariant: bool, base: &str, slot: usize, ty: ScalarType, value: &str) {
        let (pointer, word) = (self.fresh(), self.fresh());
        writeln!(self.out(invariant), "  {pointer} = getelementptr i8, ptr {base}, i64 {}", slot * 4).unwrap();
        if ty == ScalarType::Bool {
            writeln!(self.out(invariant), "  {word} = load i32, ptr {pointer}, align 4\n  {value} = icmp ne i32 {word}, 0").unwrap();
        } else {
            writeln!(self.out(invariant), "  {value} = load {}, ptr {pointer}, align 4", scalar_type(ty)).unwrap();
        }
    }

    fn load(&mut self, invariant: bool, base: &str, slot: usize, ty: ScalarType) -> String {
        let value = self.fresh();
        self.load_into(invariant, base, slot, ty, &value);
        value
    }

    /// Store a typed scalar into its 32-bit state word.
    fn store(&mut self, invariant: bool, slot: usize, ty: ScalarType, value: &str) {
        let pointer = self.fresh();
        let mut word = value.to_owned();
        if ty == ScalarType::Bool {
            word = self.fresh();
            writeln!(self.out(invariant), "  {word} = zext i1 {value} to i32").unwrap();
        }
        writeln!(self.out(invariant), "  {pointer} = getelementptr i8, ptr %context, i64 {}\n  store {} {word}, ptr {pointer}, align 4", slot * 4, storage(ty)).unwrap();
    }

    fn gather(&mut self, invariant: bool, slots: &[usize], ty: ScalarType, name: &str) {
        let words: Vec<String> = slots.iter().map(|slot| self.load(invariant, "%context", *slot, ty)).collect();
        self.build(invariant, ty, &words, name);
    }

    fn scalar(&mut self, i: usize) {
        let (plan, lanes) = (self.plan, self.lanes);
        let inv = lanes.invariant[i];
        let ty = lanes.types[i];
        match plan.values[i].instruction {
            Instruction::Parameter(p) => return self.load_into(inv, "%parameters", p, ScalarType::F32, &format!("%v{i}")),
            Instruction::State(slot) if !self.resident() => return self.load_into(inv, "%context", slot, ty, &format!("%v{i}")),
            _ => {}
        }
        let n = |v: usize| self.name(v);
        let line = match plan.values[i].instruction {
            Instruction::Constant(_) | Instruction::BoolConstant(_) | Instruction::IntConstant(_) | Instruction::Input
            | Instruction::InputChannel(_) | Instruction::SampleRate | Instruction::Parameter(_) => None,
            Instruction::State(slot) => lanes.lane_slot.get(&slot)
                .map(|(id, lane)| format!("  %v{i} = extractelement {} %ls{id}, i64 {lane}", self.vt(ty))),
            Instruction::Neg(a) => Some(format!("  %v{i}.b = bitcast float {} to i32\n  %v{i}.n = xor i32 %v{i}.b, -2147483648\n  %v{i} = bitcast i32 %v{i}.n to float", n(a))),
            Instruction::Binary(op, a, b) => Some(format!("  %v{i} = call float @llvm.experimental.constrained.{}.f32(float {}, float {}, metadata !\"round.dynamic\", metadata !\"fpexcept.strict\") strictfp", float_op(op), n(a), n(b))),
            Instruction::Compare(op, a, b) => Some(format!("  %v{i} = call i1 @llvm.experimental.constrained.fcmp.f32(float {}, float {}, metadata !\"{}\", metadata !\"fpexcept.strict\") strictfp", n(a), n(b), float_predicate(op))),
            Instruction::Not(a) => Some(format!("  %v{i} = xor i1 {}, true", n(a))),
            Instruction::Boolean(op, a, b) => Some(format!("  %v{i} = {} i1 {}, {}", boolean(op), n(a), n(b))),
            // A min/max-shaped select keeps its arm's bits: an empty asm identity hides the false arm from that match.
            Instruction::Select(c, a, b) if ty == ScalarType::F32 && min_max_shaped(plan, i) => Some(format!(
                "  %v{i}.o = call float asm \"\", \"=x,0\"(float {}) strictfp\n  %v{i} = select i1 {}, float {}, float %v{i}.o", n(b), n(c), n(a))),
            Instruction::Select(c, a, b) => Some(format!("  %v{i} = select i1 {}, {} {}, {} {}", n(c), scalar_type(ty), n(a), scalar_type(ty), n(b))),
            Instruction::IntNeg(a) => Some(format!("  %v{i} = sub i32 0, {}", n(a))),
            Instruction::IntBinary(op, a, b) => Some(format!("  %v{i} = {} i32 {}, {}", integer_op(op), n(a), n(b))),
            Instruction::IntCompare(op, a, b) => Some(format!("  %v{i} = icmp {} i32 {}, {}", integer_predicate(op), n(a), n(b))),
            Instruction::ToF32(a) => Some(format!("  %v{i} = call float @llvm.experimental.constrained.sitofp.f32.i32(i32 {}, metadata !\"round.dynamic\", metadata !\"fpexcept.strict\") strictfp", n(a))),
            // CL19: the `llvm` backend's own table text, with this kernel's operands (reached through `emit_tables`).
            Instruction::TableRead { index: a, .. } | Instruction::TableReadWrap { index: a, .. } | Instruction::TableCycle { phase: a, .. } => {
                let mut text = String::new();
                crate::llvm::emit_table(&mut text, plan, i, &plan.values[i].instruction, &n(a), "");
                Some(text.trim_end().to_owned())
            }
            Instruction::TableLerpWrap { index, fraction, .. } => {
                let mut text = String::new();
                crate::llvm::emit_table(&mut text, plan, i, &plan.values[i].instruction, &n(index), &n(fraction));
                Some(text.trim_end().to_owned())
            }
            // CL18: the `llvm` backend's own text for the D029 to D035 operators, with this kernel's operands.
            Instruction::Unary(_, a) | Instruction::Pair(_, a, _) => {
                let b = match plan.values[i].instruction { Instruction::Pair(_, _, b) => n(b), _ => String::new() };
                let mut text = String::new();
                crate::llvm::emit_operator(&mut text, &format!("%v{i}"), &plan.values[i].instruction, &n(a), &b, 1, lanes.options.wide);
                Some(text.trim_end().to_owned())
            }
            // CL13: the `llvm` backend's own tap, the same text with this kernel's operand: a per-frame scalar that
            // reads the ring as it stands, before this frame's ring writes.
            Instruction::Tap { delay, distance } => {
                let mut tap = String::new();
                crate::llvm::emit_tap(&mut tap, plan, &self.rings, i, delay, &n(distance), lanes.types[distance]);
                Some(tap.trim_end().to_owned())
            }
        };
        if let Some(line) = line { writeln!(self.out(inv), "{line}").unwrap(); }
    }

    fn class(&mut self, c: usize, extract: bool) {
        let (plan, lanes) = (self.plan, self.lanes);
        let class = &lanes.classes[c];
        let (inv, ty, name, w) = (class.invariant, class.ty, format!("%c{c}"), lanes.width);
        let vt = self.vt(ty);
        let (vf, vi, vb) = (self.vt(ScalarType::F32), self.vt(ScalarType::I32), self.vt(ScalarType::Bool));
        // A gathered operand is built here, from each lane's scalar, at the class's own rate: a per-segment class
        // reads only per-segment values, so its scalars are ready in setup too.
        let mut ops: Vec<String> = Vec::with_capacity(lanes.operands[c].len());
        for (p, o) in lanes.operands[c].iter().enumerate() {
            ops.push(match *o {
                Operand::Gather(g) => {
                    let (gathered, scalars) = (format!("%gather{c}.{p}"), lanes.gathers[g].iter().map(|v| self.name(*v)).collect::<Vec<_>>());
                    self.build(inv, lanes.types[lanes.gathers[g][0]], &scalars, &gathered);
                    gathered
                }
                o => self.operand(o),
            });
        }
        let op = |k: usize| ops[k].clone();
        let strict = "metadata !\"fpexcept.strict\") strictfp";
        let line = match plan.values[class.members[0]].instruction {
            Instruction::Constant(_) => {
                let scalars: Vec<String> = class.members.iter().map(|m| self.name_literal(*m)).collect();
                self.build(inv, ty, &scalars, &name); None
            }
            Instruction::BoolConstant(_) | Instruction::IntConstant(_) => {
                let items: Vec<String> = class.members.iter().map(|m| format!("{} {}", scalar_type(ty), self.name_literal(*m))).collect();
                Some(format!("  {name} = or {vt} zeroinitializer, <{}>", items.join(", ")))
            }
            Instruction::Input => { self.splat(inv, ty, "%sample", &name); None }
            // CL13: each lane reads the channel its own member names.
            Instruction::InputChannel(_) => {
                let samples: Vec<String> = class.members.iter().map(|m| match plan.values[*m].instruction {
                    Instruction::InputChannel(channel) => format!("%sample{channel}"), _ => unreachable!() }).collect();
                self.build(inv, ty, &samples, &name); None
            }
            Instruction::SampleRate => { self.splat(inv, ty, "%rate", &name); None }
            Instruction::Parameter(_) => {
                let loads: Vec<String> = class.members.iter().map(|m| match plan.values[*m].instruction {
                    Instruction::Parameter(p) => self.load(inv, "%parameters", p, ScalarType::F32), _ => unreachable!() }).collect();
                self.build(inv, ty, &loads, &name); None
            }
            Instruction::State(_) => {
                if !self.resident() {
                    let slots: Vec<usize> = class.members.iter().map(|m| match plan.values[*m].instruction { Instruction::State(s) => s, _ => unreachable!() }).collect();
                    self.gather(inv, &slots, ty, &name);
                }
                None
            }
            Instruction::Neg(_) => Some(format!("  {name}.b = bitcast {vf} {} to {vi}\n  {name}.n = xor {vi} {name}.b, {}\n  {name} = bitcast {vi} {name}.n to {vf}", op(0), repeat("i32 -2147483648", w))),
            Instruction::Binary(o, ..) => Some(format!("  {name} = call {vf} @llvm.experimental.constrained.{}.v{w}f32({vf} {}, {vf} {}, metadata !\"round.dynamic\", {strict}", float_op(o), op(0), op(1))),
            // SSE2 has quiet packed EQ/NEQ only; ordered LT/LE (GT/GE swapped) are signaling. The signaling form
            // returns the same lanes and differs only in the invalid flag, which the full MXCSR restore discards.
            // AVX has quiet ordered predicates too; the same form is kept so both widths share one rule.
            Instruction::Compare(o, ..) => Some(format!("  {name} = call {vb} @llvm.experimental.constrained.{}.v{w}f32({vf} {}, {vf} {}, metadata !\"{}\", {strict}",
                if matches!(o, Comparison::Eq | Comparison::Ne) { "fcmp" } else { "fcmps" }, op(0), op(1), float_predicate(o))),
            Instruction::Not(_) => Some(format!("  {name} = xor {vb} {}, {}", op(0), repeat("i1 true", w))),
            Instruction::Boolean(o, ..) => Some(format!("  {name} = {} {vb} {}, {}", boolean(o), op(0), op(1))),
            Instruction::Select(..) if ty == ScalarType::F32 && min_max_shaped(plan, class.members[0]) => Some(format!(
                "  {name}.o = call {vt} asm \"\", \"=x,0\"({vt} {}) strictfp\n  {name} = select {vb} {}, {vt} {}, {vt} {name}.o", op(2), op(0), op(1))),
            Instruction::Select(..) => Some(format!("  {name} = select {vb} {}, {vt} {}, {vt} {}", op(0), op(1), op(2))),
            Instruction::IntNeg(_) => Some(format!("  {name} = sub {vi} zeroinitializer, {}", op(0))),
            Instruction::IntBinary(o, ..) => Some(format!("  {name} = {} {vi} {}, {}", integer_op(o), op(0), op(1))),
            Instruction::IntCompare(o, ..) => Some(format!("  {name} = icmp {} {vi} {}, {}", integer_predicate(o), op(0), op(1))),
            Instruction::ToF32(_) => Some(format!("  {name} = call {vf} @llvm.experimental.constrained.sitofp.v{w}f32.v{w}i32({vi} {}, metadata !\"round.dynamic\", {strict}", op(0))),
            // CL19: every lane reads the same table (the class's shape includes it), each at its own index or phase.
            Instruction::TableRead { .. } | Instruction::TableReadWrap { .. } | Instruction::TableLerpWrap { .. } | Instruction::TableCycle { .. } => {
                let second = if ops.len() > 1 { op(1) } else { String::new() };
                let mut text = String::new();
                crate::llvm::emit_table_lanes(&mut text, plan, &name, &format!("tc{c}"), &plan.values[class.members[0]].instruction, &op(0), &second, w);
                Some(text.trim_end().to_owned())
            }
            Instruction::Tap { .. } => unreachable!("the lane planner keeps ring taps scalar"),
            // CL18: each lane is the scalar operator: `sqrtps`, `minps a, b`, `maxps a, b` and `cvttps2dq` treat a
            // lane exactly as `sqrtss`, `minss`, `maxss` and `cvttss2si` treat a scalar, and the rest is integer IR.
            Instruction::Unary(..) | Instruction::Pair(..) => {
                let second = if ops.len() > 1 { op(1) } else { String::new() };
                let mut text = String::new();
                crate::llvm::emit_operator(&mut text, &name, &plan.values[class.members[0]].instruction, &op(0), &second, w, lanes.options.wide);
                Some(text.trim_end().to_owned())
            }
        };
        if let Some(line) = line { writeln!(self.out(inv), "{line}").unwrap(); }
        if extract { let vector = self.class_name(c); self.extracts(c, inv, &vector); }
    }

    /// Scalar values of a class's lanes that are used outside it, then their broadcasts.
    fn extracts(&mut self, c: usize, inv: bool, vector: &str) {
        let lanes = self.lanes;
        let class = &lanes.classes[c];
        let vt = self.vt(class.ty);
        for (lane, member) in class.members[..class.real].iter().enumerate() {
            if lanes.extracts.contains(member) {
                writeln!(self.out(inv), "  %v{member} = extractelement {vt} {vector}, i64 {lane}").unwrap();
            }
            if lanes.uniforms.contains(member) { self.splat(inv, class.ty, &format!("%v{member}"), &format!("%u{member}")); }
        }
    }

    /// A vector's skippable classes behind a branch on its rest lanes; merged values join after it.
    fn skip_block(&mut self, k: usize) -> Result<()> {
        let lanes = self.lanes;
        let skip = &lanes.skips[k];
        let w = lanes.width;
        // The real lanes' mask as a w-bit integer literal, written signed as LLVM prints it.
        let mask = (1i64 << skip.real) - 1;
        let mask = if mask >= 1 << (w - 1) { mask - (1 << w) } else { mask };
        let (rest, vb) = (self.class_name(skip.rest), self.vt(ScalarType::Bool));
        writeln!(self.body, "  %rb{k} = bitcast {vb} {rest} to i{w}\n  %ra{k} = and i{w} %rb{k}, {mask}\n  %rs{k} = icmp eq i{w} %ra{k}, {mask}\n  br i1 %rs{k}, label %skip{k}, label %run{k}\nrun{k}:").unwrap();
        self.current = format!("run{k}");
        let outside = std::mem::replace(&mut self.in_rest, true);
        self.emit_level(Region::Rest(k))?;
        self.in_rest = outside;
        // A guard inside the vector ends the run path in its own join block.
        let end = self.current.clone();
        writeln!(self.body, "  br label %join{k}\nskip{k}:\n  br label %join{k}\njoin{k}:").unwrap();
        for &(c, merge) in &skip.merges {
            let other = match merge { Merge::Hold(id) => format!("%ls{id}"), Merge::Zero => "zeroinitializer".into() };
            writeln!(self.body, "  %m{c} = phi {} [ {}, %{end} ], [ {other}, %skip{k} ]", self.vt(lanes.classes[c].ty), self.class_name(c)).unwrap();
        }
        for &(c, _) in &skip.merges { self.extracts(c, false, &format!("%m{c}")); }
        self.current = format!("join{k}");
        Ok(())
    }

    /// CL04: a guard's work behind a branch on its condition. On the other path every merged value is a zero that
    /// no select reads: each one takes its other arm there, which is why the work could be skipped.
    fn guard_block(&mut self, g: usize) -> Result<()> {
        let lanes = self.lanes;
        let guard = &lanes.guards[g];
        let test = match guard.cond {
            Cond::Scalar(s) => self.name(s),
            Cond::Class(cc) => {
                // Run when any real lane is true; padding lanes repeat a real one, so they are masked off only for clarity.
                let w = lanes.width;
                let mask = (1i64 << lanes.classes[cc].real) - 1;
                let mask = if mask >= 1 << (w - 1) { mask - (1 << w) } else { mask };
                let (vector, vb) = (self.class_name(cc), self.vt(ScalarType::Bool));
                writeln!(self.body, "  %gb{g} = bitcast {vb} {vector} to i{w}\n  %ga{g} = and i{w} %gb{g}, {mask}\n  %gt{g} = icmp ne i{w} %ga{g}, 0").unwrap();
                format!("%gt{g}")
            }
        };
        writeln!(self.body, "  br i1 {test}, label %grun{g}, label %gskip{g}\ngrun{g}:").unwrap();
        self.current = format!("grun{g}");
        self.emit_level(Region::Guard(g))?;
        let end = self.current.clone();
        writeln!(self.body, "  br label %gjoin{g}\ngskip{g}:\n  br label %gjoin{g}\ngjoin{g}:").unwrap();
        for item in &guard.boundary {
            for (name, ty) in self.defined(*item) {
                let (incoming, merged) = (self.resolve(name.clone()), format!("{name}.g{g}"));
                writeln!(self.body, "  {merged} = phi {ty} [ {incoming}, %{end} ], [ {}, %gskip{g} ]", zero(&ty)).unwrap();
                self.renamed.insert(name, merged);
            }
        }
        self.current = format!("gjoin{g}");
        Ok(())
    }

    /// The names a per-frame item defines where it is emitted, with their types: what a guard merges for it.
    fn defined(&self, item: Item) -> Vec<(String, String)> {
        let lanes = self.lanes;
        let mut names = Vec::new();
        match item {
            Item::Scalar(i) => {
                names.push((format!("%v{i}"), scalar_type(lanes.types[i]).to_owned()));
                if lanes.uniforms.contains(&i) { names.push((format!("%u{i}"), self.vt(lanes.types[i]))); }
            }
            Item::Class(c) => {
                let class = &lanes.classes[c];
                names.push((format!("%c{c}"), self.vt(class.ty)));
                if !self.in_rest {
                    for member in &class.members[..class.real] {
                        if lanes.extracts.contains(member) { names.push((format!("%v{member}"), scalar_type(class.ty).to_owned())); }
                        if lanes.uniforms.contains(member) { names.push((format!("%u{member}"), self.vt(class.ty))); }
                    }
                }
            }
        }
        names
    }

    fn scalar_unit(&mut self, i: usize) {
        self.scalar(i);
        if self.lanes.uniforms.contains(&i) {
            let (inv, scalar) = (self.lanes.invariant[i], self.name(i));
            self.splat(inv, self.lanes.types[i], &scalar, &format!("%u{i}"));
        }
    }

    /// One level's units in dependency order, nearest Plan order first: scalar values, classes, rest skips and
    /// guards, each region written whole. A rest skip with no guard inside keeps CL02's order, its classes in class
    /// order; the frame body keeps CL02's order when there are no guards.
    fn emit_level(&mut self, level: Region) -> Result<()> {
        let (plan, lanes) = (self.plan, self.lanes);
        let units = lanes.level_units(plan, level);
        if let Region::Rest(k) = level {
            if units.iter().all(|(_, unit, _)| matches!(unit, Unit::Item(_))) {
                for &c in &lanes.skips[k].classes { self.class(c, false); }
                return Ok(());
            }
        }
        let mut users: Vec<Vec<usize>> = vec![Vec::new(); units.len()];
        let mut waiting = vec![0usize; units.len()];
        for (u, (_, _, deps)) in units.iter().enumerate() { for &d in deps { users[d].push(u); waiting[u] += 1; } }
        let mut ready: BinaryHeap<Reverse<(usize, usize)>> = (0..units.len()).filter(|u| waiting[*u] == 0).map(|u| Reverse((units[u].0, u))).collect();
        let mut emitted = 0;
        while let Some(Reverse((_, u))) = ready.pop() {
            emitted += 1;
            match units[u].1 {
                Unit::Item(Item::Scalar(i)) => self.scalar_unit(i),
                Unit::Item(Item::Class(c)) => self.class(c, !self.in_rest),
                Unit::Region(Region::Rest(k)) => self.skip_block(k)?,
                Unit::Region(Region::Guard(g)) => self.guard_block(g)?,
                Unit::Region(Region::Top) => return Err("internal: the frame body inside a level".into()),
            }
            for &v in &users[u] { waiting[v] -= 1; if waiting[v] == 0 { ready.push(Reverse((units[v].0, v))); } }
        }
        if emitted != units.len() { return Err("internal lane schedule cycle".into()); }
        Ok(())
    }

    /// Literal text of a constant member, whatever its placement.
    fn name_literal(&self, v: usize) -> String {
        match self.plan.values[v].instruction {
            Instruction::Constant(bits) => format!("%k{bits:08x}"),
            Instruction::BoolConstant(value) => value.to_string(),
            Instruction::IntConstant(value) => value.to_string(),
            _ => unreachable!(),
        }
    }

    /// Block of value `v`: true for the per-segment setup.
    fn invariant_of(&self, v: usize) -> bool {
        match self.lanes.place[v] { Place::Scalar => self.lanes.invariant[v], Place::Lane { class, .. } => self.lanes.classes[class].invariant }
    }

    fn block(mut self, s: &mut String) -> Result<()> {
        let (plan, lanes) = (self.plan, self.lanes);
        let state_types = plan.persistent_types()?;
        let commit_of = |slot: usize| plan.writes.iter().find(|(w, _)| *w == slot).map(|(_, v)| *v);
        // Opaque F32 literals, once per bit pattern.
        let bits: BTreeSet<u32> = plan.values.iter().filter_map(|v| match v.instruction { Instruction::Constant(b) => Some(b), _ => None }).collect();
        for b in &bits {
            writeln!(self.setup, "  %k{b:08x}.l = bitcast i32 {b} to float\n  %k{b:08x} = call float asm sideeffect \"\", \"=x,0,~{{memory}}\"(float %k{b:08x}.l) strictfp").unwrap();
        }
        // Resident state: initial words in setup; written ones become loop phis.
        let mut phis = String::new();
        let mut finals: Vec<(usize, ScalarType, String)> = Vec::new();
        if self.resident() {
            let mut scalar_slots: BTreeSet<usize> = plan.writes.iter().map(|(slot, _)| *slot).collect();
            for v in &plan.values { if let Instruction::State(slot) = v.instruction { scalar_slots.insert(slot); } }
            for slot in scalar_slots.into_iter().filter(|slot| !lanes.lane_slot.contains_key(slot)) {
                let ty = state_types[slot];
                match commit_of(slot) {
                    Some(value) => {
                        self.load_into(true, "%context", slot, ty, &format!("%s{slot}.i"));
                        writeln!(phis, "  %s{slot} = phi {} [ %s{slot}.i, %setup ], [ {}, %LATCH ]", scalar_type(ty), self.name(value)).unwrap();
                        finals.push((slot, ty, self.name(value)));
                    }
                    None => self.load_into(true, "%context", slot, ty, &format!("%s{slot}")),
                }
            }
            for (id, state) in lanes.states.iter().enumerate() {
                let vt = self.vt(state.ty);
                match state.commit {
                    Some(commit) => {
                        self.gather(true, &state.slots, state.ty, &format!("%ls{id}.i"));
                        // A gathered commit's vector is built at the frame's end, below.
                        let next = match commit { Commit::Class(c) => self.outer(c), Commit::Gather(_) => format!("%lc{id}") };
                        writeln!(phis, "  %ls{id} = phi {vt} [ %ls{id}.i, %setup ], [ {next}, %LATCH ]").unwrap();
                    }
                    None => self.gather(true, &state.slots, state.ty, &format!("%ls{id}")),
                }
            }
        }
        // Setup in Plan order: a class at its smallest member, its extracts right after it.
        for i in 0..plan.values.len() {
            if !self.invariant_of(i) { continue; }
            match lanes.place[i] {
                Place::Scalar => if lanes.live[i] { self.scalar_unit(i) },
                Place::Lane { class, .. } => if self.first_member(class) == i && lanes.class_live(class) { self.class(class, true); },
            }
        }
        self.emit_level(Region::Top)?;
        // Lane states written back from the parent's values: their next vector, at the frame's end.
        if self.resident() {
            for (id, state) in lanes.states.iter().enumerate() {
                let Some(Commit::Gather(g)) = state.commit else { continue };
                let scalars: Vec<String> = lanes.gathers[g].iter().map(|v| self.name(*v)).collect();
                self.build(false, state.ty, &scalars, &format!("%lc{id}"));
            }
        }
        // Commits: lane states and scalar slots, at the segment's end or, without residency, every frame.
        let body = std::mem::take(&mut self.body);
        if self.resident() {
            for (slot, ty, value) in finals { self.store(false, slot, ty, &value); }
        } else {
            for (slot, value) in &plan.writes {
                if !lanes.lane_slot.contains_key(slot) { let v = self.name(*value); self.store(false, *slot, state_types[*slot], &v); }
            }
        }
        for (id, state) in lanes.states.iter().enumerate() {
            let c = match state.commit {
                None => continue,
                Some(Commit::Class(c)) => c,
                Some(Commit::Gather(g)) => {
                    for (lane, slot) in state.slots[..state.real].iter().enumerate() { let v = self.name(lanes.gathers[g][lane]); self.store(false, *slot, state.ty, &v); }
                    continue;
                }
            };
            let vector = self.outer(c);
            for (lane, slot) in state.slots[..state.real].iter().enumerate() {
                let scalar = format!("%f{id}.{lane}");
                writeln!(self.body, "  {scalar} = extractelement {} {vector}, i64 {lane}", self.vt(state.ty)).unwrap();
                self.store(false, *slot, state.ty, &scalar);
            }
        }
        let commits = std::mem::replace(&mut self.body, body);
        // CL13: what each frame stores last: the ring writes, then every output channel (or the one output).
        let mut frame_end = String::new();
        for (delay, line) in plan.delays.iter().enumerate() {
            if let Some(value) = line.write { crate::llvm::emit_ring_write(&mut frame_end, plan, &self.rings, delay, &self.name(value)); }
        }
        match &plan.channels {
            Some(channels) => for (channel, value) in channels.outputs.iter().enumerate() {
                writeln!(frame_end, "  %destination{channel} = getelementptr float, ptr %channel_out{channel}, i64 %frame\n  store float {}, ptr %destination{channel}, align 4", self.name(*value)).unwrap();
            },
            None => writeln!(frame_end, "  %destination = getelementptr float, ptr %output_ptr, i64 %frame\n  store float {}, ptr %destination, align 4", self.name(plan.output)).unwrap(),
        }
        s.push_str(&block_start(plan));
        s.push_str("ptr %context, ptr %parameters, ptr %block) strictfp nounwind uwtable \"denormal-fp-math\"=\"dynamic,dynamic\"");
        // Wide kernels only: AVX2 for this function alone; the tick function and the query stay SSE2.
        if lanes.options.wide { s.push_str(" \"target-features\"=\"+avx,+avx2\" \"min-legal-vector-width\"=\"256\""); }
        if lanes.options.probe_depth > 0 {
            write!(s, " \"no-stack-arg-probe\" prologue {}", probe_prologue(lanes.options.probe_depth)).unwrap();
        }
        s.push_str(" {\nentry:\n");
        s.push_str("  %frames_ptr = getelementptr i8, ptr %block, i64 16\n  %frames32 = load i32, ptr %frames_ptr, align 4\n  %empty = icmp eq i32 %frames32, 0\n  br i1 %empty, label %done, label %setup\nsetup:\n  %frames = zext i32 %frames32 to i64\n");
        if plan.has_input { s.push_str("  %input_ptr = load ptr, ptr %block, align 8\n"); }
        s.push_str("  %output_field = getelementptr i8, ptr %block, i64 8\n  %output_ptr = load ptr, ptr %output_field, align 8\n  %rate_ptr = getelementptr i8, ptr %block, i64 20\n  %rate = load float, ptr %rate_ptr, align 4\n");
        if let Some(channels) = &plan.channels {
            // CL13: the block's two pointers name arrays of channel pointers; each is read once, here.
            for channel in 0..channels.inputs {
                writeln!(s, "  %channel_in_slot{channel} = getelementptr ptr, ptr %input_ptr, i64 {channel}\n  %channel_in{channel} = load ptr, ptr %channel_in_slot{channel}, align 8").unwrap();
            }
            for channel in 0..channels.outputs.len() {
                writeln!(s, "  %channel_out_slot{channel} = getelementptr ptr, ptr %output_ptr, i64 {channel}\n  %channel_out{channel} = load ptr, ptr %channel_out_slot{channel}, align 8").unwrap();
            }
        }
        writeln!(s, "  %fpsaved = getelementptr i8, ptr %context, i64 {}\n  %fpmode = getelementptr i8, ptr %context, i64 {}", self.fp, self.fp + 4).unwrap();
        s.push_str("  call void asm sideeffect \"stmxcsr $0\", \"=*m,~{memory}\"(ptr elementtype(i32) %fpsaved) strictfp\n");
        writeln!(s, "  store volatile i32 {FP_MODE}, ptr %fpmode, align 4").unwrap();
        s.push_str("  call void asm sideeffect \"ldmxcsr $0\", \"*m,~{memory}\"(ptr elementtype(i32) %fpmode) strictfp\n");
        s.push_str(&self.setup);
        let latch = format!("%{}", self.current);
        writeln!(s, "  br label %loop\nloop:\n  %frame = phi i64 [ 0, %setup ], [ %next, {latch} ]").unwrap();
        s.push_str(&phis.replace("%LATCH", &latch));
        if let Some(channels) = &plan.channels {
            // Every input channel's sample of this frame is loaded before anything of the frame is stored, so an
            // output buffer may be an input buffer.
            for channel in 0..channels.inputs {
                writeln!(s, "  %sample_ptr{channel} = getelementptr float, ptr %channel_in{channel}, i64 %frame\n  %sample{channel} = load float, ptr %sample_ptr{channel}, align 4").unwrap();
            }
        } else if plan.has_input { s.push_str("  %sample_ptr = getelementptr float, ptr %input_ptr, i64 %frame\n  %sample = load float, ptr %sample_ptr, align 4\n"); }
        s.push_str(&self.body);
        if !self.resident() { s.push_str(&commits); }
        s.push_str(&frame_end);
        s.push_str("  %next = add nuw i64 %frame, 1\n  %more = icmp ult i64 %next, %frames\n  br i1 %more, label %loop, label %restore\nrestore:\n");
        if self.resident() { s.push_str(&commits); }
        s.push_str("  call void asm sideeffect \"ldmxcsr $0\", \"*m,~{memory}\"(ptr elementtype(i32) %fpsaved) strictfp\n  br label %done\ndone:\n");
        // Wide kernels clear the upper halves before the epilogue, not between its `add rsp` and `ret`, where LLVM's
        // own vzeroupper would leave one instruction Win64's unwinder misreads (CL03 review, major finding).
        if lanes.options.wide { s.push_str("  call void @llvm.x86.avx.vzeroupper() strictfp\n"); }
        s.push_str("  ret void\n}\n");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{probe_only_calls, public_stack_refusal, vex};

    /// CL06 review, m3: only a `__chkstk` call or the linked frame bound counts as the public stack bound; a helper,
    /// indirect or unresolved call is a real error. The messages are Codex's (`public.rs`, `public_object.rs`,
    /// `public_image.rs`).
    #[test]
    fn only_stack_probes_and_the_frame_bound_are_stack_refusals() {
        let call = |detail: &str| format!("public module contains a helper call or stack probe; emission rejected{detail}; see x.json");
        assert!(public_stack_refusal(&call("; stack_probe __chkstk at .text+0x10; object unwind f: 4840 allocation + 64 pushes = 4904 bytes (must be below 4096)")));
        assert!(!public_stack_refusal(&call("; helper_call memset at .text+0x10")));
        assert!(!public_stack_refusal(&call("; stack_probe __chkstk at .text+0x10; helper_call memcpy at .text+0x40")));
        assert!(!public_stack_refusal(&call("; indirect_call unknown target at .text+0x10")));
        assert!(!public_stack_refusal(&call("; unresolved_call unknown target at .text+0x10")));
        assert!(public_stack_refusal("public image rejected: actual stack frame reaches page bound or save outside frame"));
        assert!(!public_stack_refusal("public image rejected: runtime-function ranges"));
        assert!(!public_stack_refusal("clang failed: error: invalid LLVM IR input"));
    }

    /// Codex's diagnostics could not read bank24x8's object; its listing's only call is the Win64 probe.
    #[test]
    fn a_listing_whose_only_calls_are_probes_is_a_stack_refusal() {
        let probe = "     3d1: 57                \tpush\trdi\n     3d2: b8 08 10 00 00    \tmov\teax, 0x1008\n     3d7: e8 00 00 00 00    \tcall\t0x3dc <aud_process+0xc>\n     3dc: 48 29 c4          \tsub\trsp, rax\n";
        assert!(probe_only_calls(probe));
        let helper = format!("{probe}     4f0: 48 89 c1          \tmov\trcx, rax\n     4f3: e8 00 00 00 00    \tcall\t0x4f8 <aud_process+0x128>\n     4f8: 90                \tnop\n");
        assert!(!probe_only_calls(&helper));
        assert!(!probe_only_calls("     3d1: 57                \tpush\trdi\n"));
    }

    /// CL06 review, m2: a VEX instruction in a disassembly line, by encoding, mnemonic or register; and only in
    /// instruction lines (follow-up review, N1: a build into a folder named `symmetry` was refused for its path).
    #[test]
    fn vex_instructions_are_recognized() {
        assert!(vex("     1f0: c5 f8 28 05 00 00 00 00 \tvmovaps\txmm0, xmmword ptr [rip]"));
        assert!(vex("     1f0: c5 fc 58 c1             \tvaddps\tymm0, ymm0, ymm1"));
        assert!(vex("     1f0: c5 f8 77                \tvzeroupper"));
        assert!(vex("     1f0: c4 e2 79 18 05 00 00 00 00 \tvbroadcastss\txmm0, dword ptr [rip]"));
        assert!(vex("     1f0: 62 f1 7c 48 58 c1       \tvaddps\tzmm0, zmm0, zmm1"));
        // Each sign alone: the encoding with a mnemonic that does not say so, and the mnemonic or a register alone.
        assert!(vex("     1f0: c5 f8 77                \tzeroupper"));
        assert!(vex("     1f0: 0f 58 c1                \tvaddps\txmm0, xmm1"));
        assert!(vex("     1f0: 0f 58 c1                \taddps\tymm0, ymm1"));
        assert!(!vex("     1f0: 0f 58 c1                \taddps\txmm0, xmm1"));
        assert!(!vex("     1f0: 0f 28 c1                \tmovaps\txmm0, xmm1"));
        assert!(!vex("     1f0: 66 0f 76 c0             \tpcmpeqd\txmm0, xmm0"));
        assert!(!vex("     1f0: 48 81 ec 80 06 00 00    \tsub\trsp, 0x680"));
        assert!(!vex("     1f0: e8 00 00 00 00          \tcall\t0x1f5 <ymm_named_symbol+0x5>"));
        assert!(!vex("0000000000000000 <aud_process>:"));
        assert!(!vex("\\\\?\\C:\\mqt\\review6\\fix\\symmetry\\public-llvm-lanes.obj:\tfile format coff-x86-64"));
        assert!(!vex("Disassembly of section .text:"));
    }
}
