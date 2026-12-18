# LLVM effect boundary used by C098

Read-only primary-reference check, October 23, 2026. No project emission, installed-tool probe or execution is established by this note.

LLVM's constrained FP intrinsics model rounding and exception behavior. Dynamic rounding restricts assumptions about the current mode; strict exception metadata preserves the specified exception semantics. Strict FP attributes are required on relevant definitions and calls. These are reasons to inspect the actual emitted forms and metadata, rather than treating every intrinsic name as pure. [LLVM 22.1 constrained FP semantics](https://releases.llvm.org/22.1.0/docs/LangRef.html#constrained-floating-point-intrinsics).

Inline assembler includes a template and constraints. Its sideeffect marker does not describe the particular operation's complete effects. C098 must recognize the compiler's exact current templates or return unknown. [LLVM 22.1 inline assembler](https://releases.llvm.org/22.1.0/docs/LangRef.html#inline-assembler-expressions).

Project application: src/llvm.rs emits constrained f32 arithmetic/comparison/conversion and exact MXCSR save/work/restore and empty barrier forms. Preserve this existing numerical policy. The effect report records scoped FP/environment and private-memory work; it must not label them absent. The default x64 backend can subsequently transform IR, so this analysis cannot establish a linked module's helper/import set or physical stack from pre-backend text. Existing object/image/runtime gates keep those roles.

The documentation is versioned 22.1.0; the installed toolchain remains pinned at 22.1.8. This reference check supplies semantic context, not proof that arbitrary forms are supported by the installed toolchain. C098 recognizes the actual current compiler's narrow output, retains its exact bytes and tests changed forms as unknown/violation without executing them.
