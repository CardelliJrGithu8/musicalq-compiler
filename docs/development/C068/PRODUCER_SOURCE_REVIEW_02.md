# C068 staging repair and provenance review 02

Status: **ACCEPTED** for fresh staging and the previously reviewed, still unexecuted compile/assembler campaign. This bounded review covers the staging, preservation and provenance delta from review01. Method: source/JSON/raw-byte/hash inspection only; no imports, staging, helper, model, test, compiler, assembler or native execution by this reviewer.

| Current record | SHA256 |
| --- | --- |
| artifacts/development-C068/c068_qualify_01.py | 57a5d78316ea3fb982d3a3621d413cb31d429fd09250dbe3439f3cc94c91e2f0 |
| artifacts/development-C068/c068_context_01.py | 9c8bfff14a6b467639a06953c268c25053dc768e2c8b926cb98c240ce25a0344 |
| artifacts/development-C068/FAILED_STAGE_01.json | 0a08608b214a9af73bc34fc1b761d83562e12650d012d2ce769ad1e939daa7c6 |
| artifacts/development-C068/FAILED_STAGE_PROVENANCE_02.json | 228eb2fdddab2a977eabafb1f2d228bc711157b4d8ea248d84651bb8c3dc83d4 |

The first stage failed at its hook-byte assertion before compiler/assembler execution. Review01 missed that the authored suffix used CRLF while the recorder required LF. Direct byte inspection now confirms the **39,603-byte original prefix is exact**, and the only appended data are this **108-byte CRLF** cfg(test) hook:

```text
\r\n#[cfg(test)]\r\n#[path = "../tests/support/c068_computed_events.rs"]\r\nmod completion_computed_event_tests;\r\n
```

The successor accepts exactly those bytes after the complete original prefix. It does not normalize whitespace or relax the production-prefix comparison. The already saved source-parent/native_public.rs is read and compared, never rewritten. No emitter, oracle or test semantics change in this repair.

All **50 partial source01 files / 650,735 bytes** physically match the failed-stage inventory, with no hash mismatch. The new source02, build and native roots are absent at this review. Staging now requires the preserved failure marker and a fresh source02; the old source01 is immutable under the guard. Both source roots are charged together against the original **8 MiB** source-area allowance. No hold, output allowance or Git allowance was reset. The stage record binds the failure receipt and fresh source path. Freeze additionally pins the failure receipt, provenance correction and every retained source-history file.

The preservation race is explicitly documented rather than concealed: an asynchronous capture had not finished when the dependent patch ran. Consequently the two files named pre_stage_successor, and FAILED_STAGE_01's qualifier_sha256 field, contain post-repair identities. They remain unchanged and must not be represented as original-source snapshots. FAILED_STAGE_PROVENANCE_02 corrects that interpretation and identifies two reconstructed originals obtained by inverse patching. I physically verified those complete recovered files against the **already published review01 hashes**:

| Recovered original | SHA256 |
| --- | --- |
| source-history/c068_context_01_stage01_recovered.py | 5282a45a554d3bf2f5965da12a669be0033fb02c0b9ae90d1f02b7da7611dcb5 |
| source-history/c068_qualify_01_stage01_recovered.py | 408b1e2d675ac4e5d934ae5dc66bf79423424f6053ef94b459513ff403704d2b |

The current guard binds the unchanged failure receipt to its correction, verifies the recovered file hashes and requires the original accepted context/qualifier identities. This is hash-confirmed reconstruction, not a claim that those original snapshots were captured before the race.

The remaining producer control flow matches the prior accepted scope: complete consumed inputs and exact hook, offline/locked/jobs1 three-method filter, exact summary counts, 180-second Cargo bound, retained raw failures, fresh no-floor usage, actual resource checks and independent final source/resource/usage gates. The failed stage provides no compile or assembler result and authorizes no unchanged retry. This reviewed source change permits only fresh staging followed by the single separately accepted producing campaign; generated DSP remains gated. No remaining blocker was found in this delta.
