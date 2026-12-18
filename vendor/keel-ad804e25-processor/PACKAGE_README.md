C158 private KEEL Windows processor/Host development profile

Exact unchanged source at ad804e257f6bd7ea914b1722376835be28162d9c.
This compiler-owned private subset contains the canonical processor module and
its base/rt/simd/audio/events/dsp/state/params dependency source and public headers.
The actual processor/testing/Host header is included. No format, GUI, app, render
module, Catch suite, shipped product or production SDK is adopted here.

LICENSE and NOTICES.md preserve provider ownership/publication restrictions.
The only third-party implementation selected for compilation is yyjson 0.12.0;
its original MIT LICENSE, MANIFEST.json, yyjson.c and yyjson.h are retained.
The copied root CMakeLists.txt and monolithic keel_third_party.cmake are reference
material, not configured. The caller includes the actual module declarations and
canonical module/options/SIMD helpers, and selects the exact yyjson target recipe.

The external compiler-owned source lock and independently supplied SHA authenticate
every byte; this package's derived manifest is not a trust anchor. No original
provider/Git metadata, C157 package, language pin or shipped product is changed.
Source transport or Guarded assertions do not qualify module execution, allocations,
realtime safety, performance, host formats or production use.
