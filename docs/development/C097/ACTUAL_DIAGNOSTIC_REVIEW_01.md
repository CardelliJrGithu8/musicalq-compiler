# C097 retained diagnostic data review

Status: C097_ACTUAL_DIAGNOSTIC_DATA_ACCEPTED

Root independently inspected actual raw Rust harness and CLI captures against literal source bytes and the frozen source contract. Root authored the contract and this retained-data inspector, and did not author the Rust core, CLI/tests or producing runner. No producer, compiler, CLI or test was rerun. This review concerns diagnostic/compatibility data; process containment and build identity have separate reviews.

The stdlib-only inspector is `artifacts/development-C097/inspect_diagnostic_data_01.py`, SHA `9a432afa56db599ee972f45ad8d079111706f8378951293388b68d04792cf2d1`. Its accepted retained-data record is `LITERAL_DIAGNOSTIC_DATA_REVIEW_01.json`, SHA `d369bf64e7ce233cd2d19fadf696939850f2b4fe7a32b6bc9163cb3814cc0b41`. It binds actual fixtures, all24 comparison streams, the library stream and actual build/test receipt/postcheck files. It imports no project definitions and derives no expected message/span from the producing runner.

All three physical fixtures equal independently written literal sources. Legacy B83, current default and current explicit-human stdout/stderr are byte equal for valid, undefined-value and unsupported-delay checks. Actual JSON is confined to stdout for success and stderr for source failures. Independent standard parsing confirms the complete envelope/object fields, schema/version, code/severity/phase, physical path and exact cause text.

The actual frontend range is51..58, exactly missing. The actual delay range is90..93, exactly the tap callee token; its related declaration is44..51, exactly history, with the qualified declaration message. The actual library and CLI diagnostic objects agree after accounting for their caller-supplied source paths. No full-expression span or parser/semantic category is invented.

The selected Rust harness reports five passed and zero failed/ignored/filtered methods. Its six unique actual JSON markers independently parse. Literal escaping preserves quotes, backslashes, non-ASCII characters, tab/newline/carriage-return/NUL/backspace/formfeed and the related label. The malformed Program diagnostic retains MQC-L0000, null primary and empty related data. The compiled tests also assert valid explicit entry selection, syntax/entry failures, delay-write fallback, earlier table/Program/frontend error precedence and UTF-8 byte locations under LF/CRLF/tabs. Those assertions are supported by the source-bound passed harness; this review does not invent separate raw outputs for unprinted assertions.

This establishes the selected additive library/check-CLI feature and the three exact human-output comparisons. Other-command structured errors, general error recovery, optimization reports, all lowering causes, generated-DSP behavior, realtime admission and performance remain outside this finite scope. Historical failures and runtime counts remain unchanged.
