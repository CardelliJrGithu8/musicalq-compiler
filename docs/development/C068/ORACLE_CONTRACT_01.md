# C068 independent ComputedBody raw-word contract

This contract and `source-mirror/c068_computed_oracle.rs` define independent literal expectations for the canonical **ComputedBody / Native Legacy direct events / opt3** emission and assembler slice. The author read sources and retained fixtures; no project import, model, test, compiler, auditor, assembler, host, generated image, or native API was executed. The only calculations performed during authorship were integer FNV arithmetic over the exact literal name/layout bytes below, checked with two independently written integer recurrences. Root alone runs the consuming qualification. The oracle adds no standalone `#[test]` methods and grants no execution authority.

## Canonical source and independent Plan expectations

The exact canonical source is the existing **237-byte UTF-8/LF** `docs/development/C035/fixtures/computed.aud`, SHA256 `ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9`:

```text
processor ComputedBody {
  state quiet:bool=false;
  param on_id:f32=1.0;
  param off_id:f32=2.0;
  output y:sample;
  process {
    let next=true;
    y=0.0;
    quiet <- next;
    completion next,on_id,off_id using on_id,off_id;
  }
}
```

The frontend constructs fields in declaration order and reuses named expression nodes. The five values are **State(0), Parameter(0), Parameter(1), BoolConstant(true), Constant(00000000)**, with types Bool/F32/F32/Bool/F32. Initial state is `[00000000]`; initial parameters are `[3f800000,40000000]`; the deferred write is `(state0,value3)`; output is value4. Completion roots are **(3,1,2)**, bound to parameter indices **(0,1)**. C035's independent computed map and its literal first report already agree with this source-derived meaning. IncomingBody's completion root0 is a different source obligation.

The complete public instance is **44 bytes / 11 words**: 16-byte header, quiet at byte16, parameters at bytes20/24, four report words at bytes28/32/36/40. Any future host's 48-byte backing/slack is not part of that instance. Legacy private context is **48 bytes / 12 words**: persistent quiet0; five value words at4..20; saved MXCSR24; current mode28; report32/36/40/44. Ordinary stack frame is **120 bytes** (align16(48)+72), with four-byte short allocation and matching small unwind; events frame is **152 bytes**, with seven-byte allocation and large unwind. Private context bases are RSP+64 and RSP+96. The existing two-function unwind bytes are `0104010004e200000107020007011300`. These are separately checked source/layout expectations, not observations of a new Computed object.

## Exact fingerprint derivation

The pinned frontend creates owner-qualified names `ComputedBody.quiet`, `ComputedBody.on_id`, and `ComputedBody.off_id` (`frontend.rs` field lowering, `name: format!("{owner}.{}", f.name)`). The root owner is the processor name, has_input=false, quiet is Bool, and completion is Some. The pinned `public.rs` name/layout policy feeds these **75 bytes**, in order:

```text
436f6d7075746564426f6479
0000
436f6d7075746564426f64792e7175696574
03ff
436f6d7075746564426f64792e6f6e5f6964
00
436f6d7075746564426f64792e6f66665f6964
00fd01
```

Start FNV1a32 at `811c9dc5`; for each byte compute `(hash XOR byte) * 01000193 mod 2^32`. The final hash is **1ccfe317**. `(hash XOR (hash >> 20)) & 000fffff` is **fe2db**. With 11 public words, `(11 << 20) | fe2db` is **00bfe2db = 12,575,451**. This fingerprint is a public name/layout identity; it does not identify the completion root or replace a full semantic descriptor comparison. No compiler output or Incoming fingerprint was used to choose it.

## Oracle API, domains, and transaction

The new Rust module imports no project/compiler/reference/backend/oracle module. Its sibling test may use `SOURCE`, `SOURCE_SHA256`, `FINGERPRINT`, `PUBLIC_QUIET_WORDS`, `PUBLIC_FIRST_FLAGS`, `Event`, `Oracle::{new,from_words,from_public_quiet,from_public_words,state,parameters,report,set_parameter,reset,ordinary,block}`, and `verify_contract()->String`. `Frame`, `Block`, `BoolImport`, and `Step` carry semantic observations. Source inclusion uses the eventual `tests/support` relative path. There is no module-level semantic execution.

All tokens, states, reports, and audio are exact u32 words. F32 token payloads undergo no arithmetic, conversion, finite-value restriction, or canonicalization. The parameter pairs cover defaults, signed zero, signaling/quiet NaNs and arbitrary payloads, subnormal words, and positive/negative infinities. These are transport expectations, not arithmetic or host-retirement eligibility claims.

`from_words` is a trusted private-body seed restricted to canonical quiet0/1, as in C035. The public constructors assume an already admitted header and permit every u32 live quiet word. They preserve it until a successful positive call. The public import records `(raw, raw!=0)` once, following the established C045/C064 nonzero boundary. **Computed outputs cannot demonstrate that import normalization occurred:** incoming quiet is unused by its completion root and is then overwritten by true. A missing normalization or capture-after-commit can produce equal final words in this graph. Their structural preservation/order obligations must not be mislabeled as distinct numerical counterexamples.

Every block validates the whole event list before any modeled mutation: count<=4096, nondecreasing offsets, each offset<frames, each parameter index0/1. Equal-frame events retain list order and apply before the tick, so the last write to one parameter wins. Frame domain is0..4096. Zero with an empty list preserves raw quiet, parameters, and every old report word, including poison, and records no Bool import or frame steps. Invalid-tail/descending/index/count/zero-event cases and domain overflow refuse without changing the snapshot. Invalid setters also preserve it. These are bounded model rules, not a complete public pointer/size/status/FP admission model.

On an accepted positive frame the oracle records ordered event writes, computes next1, captures `[3,current_on,current_off,0]`, commits quiet1, and emits positive-zero audio. The step sequence specifies semantic dependencies; it is not an observed instruction trace or proof that a generated implementation performed its stores in that order. `block` updates the external model snapshot only after successful simulation. This modeling transaction does not defer real public event writes until a block ends. Reset clears quiet/report and preserves the current parameter words; its next positive report is still flags3.

## Frozen four-frame, seven-event literals

| Frame | Ordered parameter writes | Incoming private quiet | Final quiet | Current on / off | Report |
| --- | --- | --- | --- | --- | --- |
| 0 | 0:80000000, 0:7f812345, 1:ffc54321 | 0 | 1 | 7f812345 / ffc54321 | 3,7f812345,ffc54321,0 |
| 1 | 1:00000001 | 1 | 1 | 7f812345 / 00000001 | 3,7f812345,00000001,0 |
| 2 | 0:7fc12345 | 1 | 1 | 7fc12345 / 00000001 | 3,7fc12345,00000001,0 |
| 3 | 0:40000000, 1:ff812345 | 1 | 1 | 40000000 / ff812345 | 3,40000000,ff812345,0 |

All four audio words are `00000000`. Without events the first and all later reports are `[3,3f800000,40000000,0]`. **Wrong-root witness:** incoming false gives `1 | (0 << 1) = 1`, which differs from Computed's flags3 on the first frame. This distinguishes substitution of incoming root0 for computed root3. It does not distinguish an equivalent constant-true evaluation or capture after an identical commit.

Reversing frame0's two on writes makes its on token80000000 instead of7f812345. Capturing before the frame's events returns default tokens and differs. Dropping the final off event leaves off00000001 and differs. The assertion bundle checks these consequential counterfactuals, literal frame rows, complete step rows, partitions `[1,1,1,1]` and `[0,1,0,2,1,0]` with rebased event offsets, ordinary setters before each one-frame tick, and ordinary/empty-event equivalence. It also checks bounded constant-control lengths1/64/4096 and zero/one/remainder splits. Those long cases are model expectations only; they do not extend a host's18 stored-frame slots or qualify real large-block/two-instance behavior.

| Public quiet seed | 00000000 | 00000001 | 00000002 | 80000000 | ffffffff |
| --- | --- | --- | --- | --- | --- |
| First ordinary report flags | 3 | 3 | 3 | 3 | 3 |
| First direct-event report flags | 3 | 3 | 3 | 3 | 3 |
| Final quiet | 1 | 1 | 1 | 1 | 1 |

Each row first checks zero and invalid-tail preservation of the original raw quiet, default parameters, and poisoned report. The successful direct-event row uses frame0's three raw-token updates. The wrong-root counterexample is specifically quiet0; for the four nonzero seeds Incoming also gives flags3, so these rows must not be counted as four additional wrong-root falsifiers.

## Read-only provenance and qualification limit

| Source read | SHA256 |
| --- | --- |
| C035 `fixtures/computed.aud` | ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9 |
| C035 `fixtures/golden.json` | 8d2c4549ac3275650996559952cdf4ee9f42e7c043a62b29607d2bcc8bad3294 |
| C035 `ORACLE_01.md` | 5c3ee621c725f0cb3ef46c978dc582293339ce13db8d9713012f76b96296cb67 |
| C064 `source-mirror-02/c064_incoming_oracle.rs` (pattern only; never imported) | 502174add2339c6f5f74fa9eb08cd234960ade24591a3b48b0aec3482a8d11b3 |
| W60 `src/public.rs` | df4720668f1a147d76415862307ba4e7f60f527219d67b45ef6d675b4980e1a4 |
| P sibling MusicalQ `.work/completion-v001-03/src/frontend.rs`, revision55551872c837bba9b8aef4390ea86ed459f607aa | daec79ff37f01c7314c8f49170157fba366ab92a0bbf9c1a5c9f165fa3bdecb3 |

W60 is `C:\Users\profe\.codex\worktrees\c060-native-event-arithmetic\MusicalQCompiler`; P is `C:\Users\profe\OneDrive\Desktop\Codex Projects\MusicalQCompiler`. Source-derived values are independently specified, not copied from a new emitted descriptor. The consuming source/Plan/layout assertions, complete historical byte preservation, original COFF and trusted-assembler comparisons, exports/relocations/unwind checks remain separately reviewed tests. This slice adds no interpreted-machine admission, DLL link/load, native DSP execution, Legacy18 completion, timing, listening, DAW, or production qualification.
