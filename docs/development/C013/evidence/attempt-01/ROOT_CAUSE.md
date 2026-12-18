# C013 attempt 01: rejected test compilation

Attempt 01 retained the successful locked offline release CLI build, its compiler bytes, exact pre-execution source/review snapshots, command logs and failure status. The subsequent all-target test compilation stopped with Rust E0308 at `tests/public_compact.rs:313`: the pinned host declares `exports.query` with a `*mut Requirements` destination, while the test passed the `*mut u32` pointer from its fourteen-word query canary directly. No test body or generated module ran in this rejected attempt.

The repair changes only that test argument to `query.as_mut_ptr().cast()`. Type inference supplies the pinned `Requirements` pointer type. The allocated canary remains fourteen aligned u32 words; the call still requests 48 bytes and checks all twelve contract words plus the two trailing untouched words. Production code, source/oracle words, fixture shapes, 90-test count, 782 inherited-byte gate, seven compact-image matrix and acceptance limits are unchanged.

The failure was a test-author pointer-type error. Attempt 01 is not numerical or runtime acceptance evidence. Preserve its logs, status, source snapshots and compiler unchanged; obtain renewed independent source acceptance and run the same full gate in fresh attempt 02. This note and the repaired source do not assert a successful retry.
