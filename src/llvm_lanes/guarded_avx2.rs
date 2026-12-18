//! Stateless in-module dispatch for the opt-in internal AVX2 route.

use super::{block_start, check_epilogues, function_lines, hex, instruction, kernel, kernel_name, vex};
use crate::{lanes::{self, LanePlan, Options}, llvm::Rings, plan::Plan, Result};

pub(super) const SSE2: &str = "mq_lanes_sse2";
pub(super) const AVX2: &str = "mq_lanes_avx2";

// A side-effecting probe stays behind its predecessor checks under LLVM
// optimization. XGETBV is reachable only with OSXSAVE and AVX present.
const DISPATCH: &str = r#"
define void @DISPATCH(ptr %context, ptr %parameters, ptr %block) noinline nounwind uwtable {
entry:
  %frames_ptr = getelementptr i8, ptr %block, i64 16
  %frames = load i32, ptr %frames_ptr, align 4
  %empty = icmp eq i32 %frames, 0
  br i1 %empty, label %done, label %maxleaf
maxleaf:
  %basic = call { i32, i32, i32, i32 } asm sideeffect "cpuid", "={eax},={ebx},={ecx},={edx},0,2,~{dirflag},~{fpsr},~{flags}"(i32 0, i32 0)
  %max = extractvalue { i32, i32, i32, i32 } %basic, 0
  %has_leaf = icmp uge i32 %max, 7
  br i1 %has_leaf, label %avx_os, label %sse
avx_os:
  %one = call { i32, i32, i32, i32 } asm sideeffect "cpuid", "={eax},={ebx},={ecx},={edx},0,2,~{dirflag},~{fpsr},~{flags}"(i32 1, i32 0)
  %cx = extractvalue { i32, i32, i32, i32 } %one, 2
  %avx_osxsave = and i32 %cx, 402653184
  %has_avx_os = icmp eq i32 %avx_osxsave, 402653184
  br i1 %has_avx_os, label %avx2, label %sse
avx2:
  %seven = call { i32, i32, i32, i32 } asm sideeffect "cpuid", "={eax},={ebx},={ecx},={edx},0,2,~{dirflag},~{fpsr},~{flags}"(i32 7, i32 0)
  %bx = extractvalue { i32, i32, i32, i32 } %seven, 1
  %avx2_flag = and i32 %bx, 32
  %has_avx2 = icmp eq i32 %avx2_flag, 32
  br i1 %has_avx2, label %xcr0, label %sse
xcr0:
  %xstate = call { i32, i32 } asm sideeffect "xgetbv", "={eax},={edx},{ecx},~{dirflag},~{fpsr},~{flags}"(i32 0)
  %xcr0_low = extractvalue { i32, i32 } %xstate, 0
  %xmm_ymm = and i32 %xcr0_low, 6
  %has_state = icmp eq i32 %xmm_ymm, 6
  br i1 %has_state, label %wide, label %sse
wide:
  musttail call void @mq_lanes_avx2(ptr %context, ptr %parameters, ptr %block)
  ret void
sse:
  musttail call void @mq_lanes_sse2(ptr %context, ptr %parameters, ptr %block)
  ret void
done:
  ret void
}
"#;

pub(super) fn emit(plan: &Plan, wide: &LanePlan, text: &mut String) -> Result<()> {
    let narrow = lanes::plan(plan, Options { wide: false, guarded_avx2: false, ..wide.options })?;
    let prefix = block_start(plan);
    for (name, lane_plan) in [(SSE2, &narrow), (AVX2, wide)] {
        let mut body = String::new();
        kernel(plan, lane_plan, &mut body, plan.saved_mode_offset(), Rings::internal(plan))?;
        let (declarations, function) = body.split_once(&prefix).ok_or("lane dispatch kernel definition missing")?;
        text.push_str(declarations);
        text.push_str(&format!("\ndefine internal void @{name}("));
        text.push_str(&function.replacen(") strictfp nounwind uwtable", ") noinline strictfp nounwind uwtable", 1));
    }
    text.push_str(&DISPATCH.replace("@DISPATCH", &format!("@{}", kernel_name(plan))));
    Ok(())
}

pub(super) fn verify_listing(listing: &str, plan: &Plan) -> Result<()> {
    let dispatch = function_lines(listing, kernel_name(plan));
    let narrow = function_lines(listing, SSE2);
    let wide = function_lines(listing, AVX2);
    let ops = |mnemonic| dispatch.iter().filter(|line| instruction(line)
        .is_some_and(|(_, op, _)| op == mnemonic)).count();
    if ops("cpuid") != 3 || ops("xgetbv") != 1 || narrow.is_empty() || wide.is_empty() {
        return Err("guarded lane object lacks the exact dispatch instruction inventory".into());
    }
    let targets: Vec<_> = dispatch.windows(2).filter_map(|pair| {
        let (bytes, op, _) = instruction(pair[0])?;
        if op != "jmp" || bytes != [0xe9, 0, 0, 0, 0] { return None; }
        let address = hex(pair[0].split_once(':')?.0)?;
        let (offset, relocation) = pair[1].split_once(':')?;
        let mut words = relocation.split_whitespace();
        let (kind, symbol) = (words.next()?, words.next()?);
        (hex(offset)? == address + 1 && kind == "IMAGE_REL_AMD64_REL32" && words.next().is_none())
            .then_some(symbol)
    }).collect();
    if targets.len() != 2 || !targets.contains(&SSE2) || !targets.contains(&AVX2) {
        return Err("guarded lane entry must tail-jump to both private kernels".into());
    }
    for name in [kernel_name(plan), SSE2, "mq_tick_v1", "mq_query_v1"] {
        if function_lines(listing, name).iter().any(|line| vex(line)) {
            return Err(format!("guarded lane object has an AVX instruction in {name}"));
        }
    }
    check_epilogues(listing, SSE2)?;
    check_epilogues(listing, AVX2)
}
