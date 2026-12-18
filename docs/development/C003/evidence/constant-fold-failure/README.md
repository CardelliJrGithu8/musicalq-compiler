# Falsification before repair

The first integrated C003 conformance run executed 13 tests: 12 passed and `ssa_arithmetic_obeys_daz_and_rounding_with_constant_operands` failed. A verified Plan computes literal bits `0x00000001` multiplied by `1.0`. Native tick/block, LLVM O0 tick/block and LLVM O3 tick produced +0; LLVM O3 block produced bits `0x00000001` at its first tested caller mode (`0x1f80`).

The preserved LLVM O3 disassembly contains stores of immediate integer 1 and no multiply in `mq_process_v1`. The original SSA lowering exposed both constants to the optimizer. Dynamic denormal attributes and constrained arithmetic were insufficient to retain this operation on LLVM 22.1.8.

Repair: materialize each literal through an opaque tied-register identity in the nonempty segment setup, after mode installation, and keep loop arithmetic in SSA. This retains exact copy bits and prevents constant folding that assumes a denormal policy different from the installed DAZ/FTZ mode. It does not restore scratch materialization for intermediate values. Re-run both signs, six caller modes, O0/O3, native and tick/block; then inspect the generated multiply and complete the consolidated suite.

Failure output: `assertion left == right failed: left: 1, right: 0`, original test line 461. The files beside this note are the pre-repair inputs and optimized output. Paths within the generated disassembly identify the temporary artifact location at the time of failure.
