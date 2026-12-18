# C161 reader provenance successor 02

This additive source-only binding succeeds [READER_CONTRACT_01.md](READER_CONTRACT_01.md) without changing its semantic oracle, record schema or numerical expectations. The original contract, reader and controls remain preserved under `artifacts/development-C161/review-01/source-history/failed-build01`. No reader/control import, synthetic baseline, compiler, SDK, Host or Native invocation was performed by this authoring change.

| Binding | Bytes | SHA-256 |
| --- | ---: | --- |
| Historical semantic contract01 | 5,424 | `a6ea8c5c0ce4b4ee5b0fcde12204c24161809713e276e4feb22d158906cc8a2b` |
| Preserved reader01 | 14,804 | `3fbed7c6b40e1f1b7558b915d93efdca8fda83b2e93f5b8001da170d359a283c` |
| Current reader02 | 14,804 | `ce29fe7445f111382b4f474c49761c7c4f813187fdc68cc9395523ffd92d1cf8` |
| Corrected caller | 30,970 | `3692d71c744fdca3413ec3fadd8fd2913dbed0dd4783cc03dbe2a617d8c32a6d` |
| Historical wire01 | 13,955 | `b25d92d70cdeaaaa87b0e7b466890156c784f42dc15426181cbc1fd91ff50e94` |

The first actual build failed caller compilation because CreateThread requires LPDWORD while the fixture supplied a pointer to u32. [CALLER_RECOVERY_01.md](CALLER_RECOVERY_01.md) records the declaration-only DWORD correction. It changes no handoff, lifecycle, queue, context, numerical, header, record or unavailable-value behavior. Reader02 is byte-identical to reader01 except its single CPP_SHA literal now binds the corrected source. Fraction/literal arithmetic, all full-storage predictions, comparison order, diagnostics, extent, CLI and result scope remain unchanged.

The eight copied-capture controls may therefore advance only their qualified reader bytes/hash and this contract path/bytes/hash. Their fault offsets, preconditions, mutations, expected errors, successful-baseline policy, capture geometry and file roles must remain identical. Source-copy accounting changes to the actual reader02 plus contract02 sizes; the nine retained captures still total 4,089,884 bytes. The original READER_CONTROLS_PLAN_01.md remains the historical source description; this note supplies the new provenance binding only. Concrete plans must use the actual successor hashes and retain failed-build01 evidence rather than treating it as a successful construction.

The finite interpretation remains pinned point-target/step behavior plus **SDK_LINEAR_NOT_MET**, not an SDK interpolation pass. The separately observed newer opt-in curve implementation does not change this selected ad804 profile. Overall compiler work remains active. New construction, metadata, exact executable/image admission and negative-first runtime gates remain necessary; neither this contract nor a pure reader creates execution authority.
