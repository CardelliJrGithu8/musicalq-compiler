# C019 attempt 01: restricted Cargo cache access

The source-frozen attempt stopped at `cargo build --release --offline --locked`, before compilation or test bodies. The LLVM identity gates and historical C018 validation passed. Cargo reported that it could not check out the pinned local Git dependency in offline mode.

Read-only checks show that the project-local cache already contains revision `63963bbcaf10b6cf01e1df1909239981d4a192a1` (`git cat-file -t` returns `commit`) and the `63963bb` checkout. The earlier compiler workflow documented this same restricted-process Cargo Git cache failure and an elevated offline run. No dependency/source/pin/lockfile/cache contents or admission expectations have changed.

Next attempt uses the same frozen producing command and project-local environment through the authorized elevated execution path. It still requires offline, locked builds and exact pinned dependency/tool bytes. Preserve the original sources, status and failure log. A renewed independent pre-use review is required before another generating command; an elevated run must establish whether this is solely a process-access issue.

Before the next freeze, a separate source review identified a missing exact-target condition: nonzero REL32 displacement addends refer to symbol plus addend. The next source version requires zero addends for probe/helper classification and adds a matching-byte mutation within the existing seven-test population. This repair affects diagnostic labeling only; the original call gate, expected genuine controls, generated code, pin and numerical expectations are unchanged. It is separate from the access failure, and attempt 01's original sources remain intact.
