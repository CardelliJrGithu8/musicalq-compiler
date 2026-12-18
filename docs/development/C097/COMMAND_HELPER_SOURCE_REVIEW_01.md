# C097 bounded-command helper source review

Status: C097_COMMAND_HELPER_SOURCE_ACCEPTED

Findings: none requiring correction in this additive expected-exit boundary.

Accepted helper: scripts/c097_bounded_command.py, 5,548 bytes, SHA-256 5f41e1d3cdc4a54392bf00124dfbaf83de5f5e53100017afd833e05ec15aa1b9.

Immutable predecessor: scripts/c086_bounded_command.py, 5,316 bytes, SHA-256 e5761fad97f1b83d07eb0734b779786816c55d1e0fd916e9e5a09b15999ef8b8. The original remains physically exact. This review read the complete current source and independent diff, parsed AST, and verified an exact inverse of the changes reproduces every predecessor byte. Neither helper nor any imported project function was executed.

The complete delta is the C097 refusal prefix, a keyword-only expected_exit_code argument defaulting to0, an exact-int guard permitting only0 or1, the expected value in invocation/result JSON, and the final actual-exit comparison against that value. Bool and other integer values are refused before source/resource/usage callbacks, invocation creation or Job construction. Existing calls retain their default expected0 and all old positional argument meanings.

Expected1 permits a declared diagnostic CLI refusal to complete the bounded process protocol. It does not convert every nonzero exit into success. Actual0 when expecting1, actual1 when expecting0, and every other actual code fail the final admission after raw stdout/stderr and result retention. Actual exit and expected exit are recorded separately. Typed payload/schema/span/legacy-output validation remains the runner's separate responsibility; an exit match alone proves no semantic result.

The exact-inverse proof confirms unchanged executable/source/ordinary-usage/resource admission; immediate executable hash and usage checks; Job assignment/start behavior; continuous combined stdout/stderr capture and overflow prefix;180-second maximum primary deadline; resource/usage polling; primary-exit detection before descendant cleanup; final bounded drain; actual process accounting; cleanup/handle-close evidence; and exclusive invocation/stream/result names. Expected1 bypasses none of the existing creation/assignment/resume, error, timeout, overflow, cleanup or close gates. A failure killed to an expected-looking exit still fails its independent error/timing/cleanup conditions.

The helper retains the existing2 MiB stream maximum and held Job/cleanup implementation supplied through explicit parameters. No new Win32 implementation, process factory, source guard, module/global retarget, dependency, child job or unbounded capture is introduced. The helpers' generated_DSP_executions metadata remains scoped to the caller's reviewed C097 compiler/check/test commands; payload/command authority is established by the separately reviewed runner and freeze.

The reviewer authored C097 src/main.rs and tests/c097_diagnostics.rs, but authored neither this Link helper nor the frozen C086 process mechanism. This is independent helper source acceptance, not self-acceptance of the CLI/tests, a command-control result, a current usage/resource gate or a measured build/test/diagnostic pass. Root's fresh reviewed execution plan and separate actual helper controls remain required. No project import, command run, compiler/test/model/native execution, old whole source guard against changed Rust, or write to predecessor evidence occurred. Only this assigned review was written.
