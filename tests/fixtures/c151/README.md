# C151 complete-emission goldens

`emission-goldens.tsv` records 100 complete LLVM IR SHA-256 values captured from the validated C150 compiler source before the C151 event-emitter extraction. It contains 50 ordinary and 50 event variants: 56 mono, 36 multichannel and eight completion outputs. The frontend is `a3fe0e663b1cfe65f6a08a13e85e5cdb524f70a8`.

The exact before/after IR files, capture programs, source preimages and manifest are retained in `artifacts/development-C151/review-01`. The original manifest SHA-256 is `97aadc772714afc670d1580bef93ecac8b9ac5de77054cd1ebdeb6bdc148cccf`. All 100 before/after complete files compare equal; this is emission evidence, separate from object/image and generated-execution checks.

`tests/support/c151_matrix.rs` supplies identical source fixtures and exported API calls to both captures. It covers legal Legacy/SSA LLVM options, SSE2 lanes, zero-input/zero-parameter cases, short and channel rings, five-voice tails and the four canonical completion sources. Table composition uses the separate linked-build comparison because the exported pure emitter does not enable its private table route.

An intentional future emission change needs a reviewed contract and baseline update. Regenerating expectations from the implementation being checked would remove the independent before-refactor control. The paired raw-export test also checks literal samples/state and the distinct mono/channel alias-error precedence.
