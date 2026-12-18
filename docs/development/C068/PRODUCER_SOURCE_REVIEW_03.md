# C068 include-collector repair review 03

Status: **ACCEPTED**. This bounded source/file/hash review covers the collector, failure-record and current helper-mirror changes to the previously accepted producer. No project import, helper, model, staging/freezing replay, compiler, assembler or native code was executed by this reviewer. Reviews01/02 and both failed-attempt records remain historical evidence.

| Record | SHA256 |
| --- | --- |
| artifacts/development-C068/c068_qualify_01.py | 882724b1e1bb34d5aa724342e374f8c6f0160d68b3650de35362adb33c757b93 |
| artifacts/development-C068/c068_context_01.py (unchanged from review02) | 9c8bfff14a6b467639a06953c268c25053dc768e2c8b926cb98c240ce25a0344 |
| artifacts/development-C068/FREEZE_FAILED_01.json | 31c9bc7e3198ee5d39446fe2093749dd808d162cdd98073a54ff9dc19a107005 |
| artifacts/development-C068/source-history/c068_qualify_01_pre_include_scope.py | 57a5d78316ea3fb982d3a3621d413cb31d429fd09250dbe3439f3cc94c91e2f0 |
| artifacts/development-C068/STAGE_01.json | c04294716eed7392885f655488ebde22c775c48c9e112ed1bb9f1974b742cf58 |

The fresh source02 stage succeeded with52 files. The next freeze failed while trying to interpret a historical documentation mirror's relative include as a source at its current documentation location. Earlier reviews did not catch this traversal distinction. The failure record preserves the nonexistent derived path, prior qualifier identity and successful-stage hash, and explicitly records that no source freeze was written and no compiler/assembler started. At inspection SOURCE_FREEZE_01.json, COMPILE_ATTEMPT_01.json, build and native roots are absent.

The corrected collector creates its traversal queue from **actual staged candidate files before appending historical external inputs**. Recursive literal includes discovered from those candidate files still enter the queue. The entire previously accepted external consumed closure, including immutable dependency/cache source files and baseline/data/template inputs, remains in the final hash map. Thus historical documentation mirrors are retained as pinned data without reinterpreting their staging-relative include strings. This changes neither dependency bytes nor the candidate source graph, and removes no prior external identity check.

Freeze now explicitly includes FREEZE_FAILED_01.json, while retaining the earlier stage failure, provenance correction and all source-history files. Its helper comparison uses source-snapshot-02. I physically checked all three current helper/mirror pairs: qualifier882724b1..., context9c8bfff1..., and finisherff11258e6dc1f2a22e83ff7abfea8c29c705618668c04aac0d0f40eca805875e match their respective02 mirrors; all three original snapshot files still exist. This finisher comparison is an identity check, not an independent review of its behavior.

The existing exact CRLF hook/prefix check, combined two-source-area8MiB cap, preserved failed50-file area, exclusive output namespace, full source/tool/environment bindings, three-method offline locked Cargo selection, stream/timeout handling, no-floor freshness checks and independent final gates remain in effect. No resource allowance or retry authority is broadened. This source correction permits a fresh freeze and the still-unstarted separately accepted compile/assembler campaign; it supplies no successful test result or DSP authority. No remaining blocker was found in this delta.
