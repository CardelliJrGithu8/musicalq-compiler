# C097 runner process source review

Status: C097_RUNNER_PROCESS_SOURCE_ACCEPTED

Findings: none material. This accepts the reviewed source composition; it does not claim that controls, builds, tests, CLI checks, or fresh admission gates have passed.

Bindings:

- scripts/c097_validate.py: 31,756 bytes; SHA-256 ac06e42436691376bbb1deee867ee6428e4375e273ac9c5e36c59d2bcba64946.
- docs/development/C097/RUNNER_CONTRACT_01.md: 10,456 bytes; SHA-256 945422da4e32700b38b8e0eba172ec8cc1452a89819a347a727e79f4242caa52.
- scripts/c097_bounded_command.py: 5,548 bytes; SHA-256 5f41e1d3cdc4a54392bf00124dfbaf83de5f5e53100017afd833e05ec15aa1b9.
- Existing independent helper review: COMMAND_HELPER_SOURCE_REVIEW_01.md, SHA-256 8023b4460adbbaa0b70b523be89cad585972c7170743dc2ee52e8356ad45aef5.

The reviewer authored the CLI and library integration tests, but did not author this runner/helper. Their process orchestration is reviewed independently here; the CLI/test source semantics rely on the separate Machine review, and the core and source epoch have separate reviewers. No project imports, functions, preparers, guards, builds, tests, models, native code, or Git commands were executed for this review.

The runner normally imports authenticated held definitions for containment, usage and resource primitives. It does not retarget globals or call an old whole source guard against the changed Rust files. Historical physical aliases and the current source epoch remain distinct. Full phase checks conserve the historical closure and closed C096 files; command fast checks make the narrower declared claim.

One offline locked Cargo no-run build identifies actual artifact signatures, all six examples, the unique integration test executable and normal CLI. Outputs must be under B97, with physical hashes retained. The test phase rechecks the successful build receipt/postcheck and artifacts before running only the five selected integration tests. Other tests/examples are compiled, without a claim that they ran.

The two harmless helper controls distinguish expected exit 1 from actual exit 2. Actual raw captures/results, created/assigned/resumed state, exact exit fields and verified cleanup are required. Launch, usage, resource, capture, timeout or cleanup faults cannot earn expected-exit credit. Raw evidence is durable before assertions.

The CLI campaign uses three literal fixtures across retained B83/default/explicit-human/JSON routes plus two flag refusals. The retained CLI is physically pinned. Human comparisons use the same source path and compare exact streams/status; actual JSON captures and six library markers are independently parsed. UTF-8 locations use byte offsets. Synthetic escaping coverage is distinct from compiler diagnostic coverage.

Held containment assigns suspended children to the Job before resume, with 4 GiB/16-process limits, 180-second command deadlines, five-second cleanup and a combined 2 MiB stream prefix. Primary exit ends the wait; residual descendants are cleaned. Disk/nested-file observations may overshoot between polls and are not described as OS quotas. The immediate executable/usage gate, periodic observations, final drain and independent phase source/resource/usage postchecks remain in place. A clean postcheck cannot convert a failed action into success.

Usage requires actual ordinary permission, reset 1793293898, unexpired observations aged at most 300 seconds and nondecreasing time, with no percentage floor. Resource accounting retains inherited holds and adds 2 GiB build, 64 MiB output and 64 MiB temp: minimum free C is 100,066,236,349 bytes. D 4 GiB, available RAM 8 GiB, available commit 4 GiB and Git growth 32 MiB remain required. Operational sources are charged in the declared output overlay.

This source acceptance grants no generated DSP execution, host, performance, old-model replay or broad backend qualification. Actual acceptance requires the frozen inputs and fresh root-owned gates and retained outcomes.
