# C097 core source review

Status: C097_CORE_SOURCE_ACCEPTED

Root reviewed Machine's three-file candidate against the byte-exact before-source copies, the actual pinned frontend API and the C097 contract. No required source correction was found. This is source acceptance, not compilation, test or execution evidence. Root authored the contract and integration work but did not author these Rust changes; CLI/tests and command/source-epoch admission remain separate reviews.

| Source | Bytes | SHA-256 |
|---|---:|---|
| src/diagnostics.rs |4,574|`41c4858cce0ad36a27ce2752d5fc16c0743600c6e412c0defc1924e960077dff`|
| src/lib.rs |3,777|`50d6b1726c4f6c23c2bff06cf05380d21dc082ffcd04bc4f49d22072d7a99eb0`|
| src/plan.rs |15,725|`9390620a08690707f4ee6a4ea7724fff7cce3920062dbff084e073519b72d689`|

The existing compile function and its frontend `diagnostic("source", source)` formatting remain unchanged. The additive compile_diagnostic uses the same pinned musicalqlang::compile entry and its worker, then the common checked lowering. It preserves the actual combined frontend Error span/message under the truthful generic frontend phase/code, without parsing the rendered message or claiming a parser/semantic distinction.

Plan::lower and the additive Plan::lower_diagnostic now adapt the same private lower_checked body. The original bounds, tables/dense IDs, Program, voice and completion checks remain in the same order before delay rejection. Only that existing delay branch changes to a typed cause; two later explicit String error returns gain a typed conversion. All other original lowering computation, storage copies, verifier calls and legacy message contents remain intact. From<String>/From<&str> make untyped remaining failures explicitly generic with null primary and empty related data, rather than inventing locations.

The delay helper selects an actual Tap node and its matching delay declaration; the pinned Program uses usize delay indices and Write.slot, both checked by predecessor validation. Write-only and declaration-only fallbacks select actual available spans and omit unavailable relations. The helper is invoked only after the original predecessor checks, so a malformed Program is not prematurely mislabeled as a delay limitation. The specific code is MQC-L0001; generic lowering is MQC-L0000.

The JSON serializer covers quote/backslash, backspace/formfeed/newline/carriage-return/tab and every remaining U+0000..U+001F code point. Rust strings are valid UTF-8; remaining characters are emitted directly as valid JSON string content. Numeric spans are half-open frontend byte coordinates. The envelope helper emits schema musicalqcompiler.diagnostics, version1, a boolean success flag and zero/one diagnostic. String formatting is deterministic and contains no I/O. Independent standard-parser validation and UTF-8/CRLF cases remain required in actual tests.

No backend-wide Result conversion, dependency, syntax/frontend change, numerical-policy change or new code comment/docstring was introduced. Existing comments remain. Positive lowering still constructs/verifies the same Plan; source review alone does not prove binary output identity or runtime behavior. No Rust compiler, test, emitter, host, generated DSP or model was executed during this review. Before-source evidence is H97/BEFORE_SOURCE_01.json SHA `7469de6bdd26971afcabdb848c0b9cbf7a12a839ab0939b9e2ac9c40c789ecb0`; subsequent source admission must use its explicit aliases and the new current map, preserving sealed predecessors without retargeting their guards.
