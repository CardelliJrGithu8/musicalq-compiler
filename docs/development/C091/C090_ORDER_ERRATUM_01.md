# C090 follow-on physical-order correction

The final paragraph of the closed C090 results describes the eight ordinary exports as occupying positions 0-5 and 8-9 in the event modules. Those positions refer to the named ABI inventory, not physical code order. The initial C091 scope repeated this wording; its exact predecessor is preserved in C091 source history.

Independent raw COFF symbol inspection of all six current event objects confirms physical text order: query, prepare, reset, release, set-param, ordinary-process, completion-info, completion-read, query-events, process-events. Therefore the eight ordinary functions occupy physical positions 0-7 in these objects. C091 must bind by exact names and verify relevant raw/metadata identities, without relying on contiguity or position.

Root corroboration is retained in `artifacts/development-C091/PHYSICAL_EXPORT_ORDER_01.json`, SHA-256 `59830287f186d342b4df25954ee58578ed4f0172a5c520ad417cf8f864135dd3`. It reads source bytes and COFF metadata only; no project function, model or generated DSP executed.

C090's frozen interpreter, independent witness, actual-data review and checkpoint use named function maps, not those slot labels. Their two-function finite results and authority limits are unaffected. The closed C090 evidence remains byte-exact; this additive erratum corrects only the follow-on documentation claim.
