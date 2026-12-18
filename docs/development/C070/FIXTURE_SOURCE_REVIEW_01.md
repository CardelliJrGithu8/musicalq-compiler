# C070 independent fixture source review

Accepted for the bounded offline construction campaign. No material source
finding remains. This is file/source/hash inspection, not a fixture/model run,
reader invocation, machine audit, compiler/linker test, host or native execution.
The reviewer authored the separate linked auditor; this review concerns the
independently authored fixture and its source-derived expectations.

| Reviewed input | SHA256 |
|---|---|
|`source-snapshot/c070_computed_event_fixture.py`|`575867b288d69631a75cc5849d283ba1cf1641f2b92633a3614faa8aa0fa0f05`|
|`FIXTURE_CONTRACT_01.md`|`87cdc9c5b45711b80b55f91c5a36acf2af7e00afcff55eb96be1ab24c3c09261`|
|Canonical `C035/fixtures/computed.aud`|`ef61ecb3e742c0295dd36765c75ff0bc675f232cc6fbecbd941ca432ff3efde9`|
|Independent C068 Rust oracle|`1b9fa87fddc8f5f75186c7ba1a46eb9af9c8430911c460e42922dced2200f927`|

Computed root3 is literal true. The four-frame/seven-event constants therefore
retain reports `[3,current_on,current_off,0]` and positive-zero audio, including
the first quiet0 frame. Duplicate events apply in list order before each tick.
Whole, rebased mixed partitions and ordinary setters retain matching complete
backing/audio results. Raw tokens use integer copies throughout; there is no
float conversion or finiteness restriction in this expectation model.

Five raw quiet seeds times both APIs are one-frame positive calls, so expected
flags3 remain observable at final response word98 for quiet0. Zero and malformed
tails preserve the seeded raw quiet/prior report and all guarded arrays. Reset
ID58 clears quiet/report and retains the last raw control pair; positive ordinary
ID60 explicitly starts from quiet0 and expects `[3,00000001,007fffff,0]`. Release
ID61 then changes only magic while preserving that nonzero completion. The
omitted partition read is redundant with the complete boundary comparison.

Manual source inventory agrees with 64 calls, 62 requested frames, 35 modeled
successful frames and 50 declared events excluding the 4097 sentinel. Positive
frames derive as 4 whole +4 partition +4 ordinary +12 further caller-mode
whole +10 raw-Bool +1 post-reset. Rejected requested frames total27. The ten
operation counts sum64; status counts49/3/1/2/9 for statuses0..4 are consistent
with the explicit rejection list. Reset/post-reset/release indices map to the
declared one-based IDs58/60/61.

The inspected unchanged C058 host/header and strict reader agree with metadata
order, selector meanings, carry/reset behavior, all ten argument mappings,
87-input/164-output words, guarded array extents, 48-byte backing and 18 audio
slots. Public state44 leaves the backing word at44 poisoned. Fixed low virtual
interiors model only host-supported regions, null and unaligned selectors;
the model is not a general pointer validator. The package formulas give
22,296 input bytes, 42,008 modeled stdout bytes and40 check bytes, with check
words `[1,0,64,87,164,62,50,1023]`. Fresh-directory and exclusive-file creation
preserve existing outputs and partial writes.

All expected bytes and frame/import/step records remain modeled. The contract
correctly excludes instruction-trace proof, hidden transient-store/FP claims,
normalization and commit-order final-word discrimination, large blocks, a second
physical instance and full Legacy18 qualification. Actual root construction,
strict-reader checks, image admission, concrete launcher/plan and fresh-gated
runtime comparison remain separate obligations. No percentage floor is added.
