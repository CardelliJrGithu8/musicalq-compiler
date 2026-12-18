#pragma once

#include <keel/base/platform.hpp>

#include <cstdint>

// CPU capability detection used by SIMD dispatch (docs/adr/0004-simd-and-dispatch.md).

namespace keel::base {

struct CpuFeatures {
    bool sse2 = false;
    bool sse3 = false;
    bool ssse3 = false;
    bool sse41 = false;
    bool sse42 = false;
    bool avx = false;      ///< AVX with OS support for the YMM state
    bool avx2 = false;
    bool fma = false;
    bool f16c = false;
    bool avx512f = false;  ///< with OS support for the ZMM state
    bool avx512bw = false;
    bool avx512dq = false;
    bool avx512vl = false;
    bool neon = false;
    uint32_t logicalCores = 1;
    char vendor[13] = {};

    /// x86-64 microarchitecture level v2: SSE4.2 and companions.
    [[nodiscard]] bool x86v2() const noexcept KEEL_RT { return sse2 && sse3 && ssse3 && sse41 && sse42; }
    /// Level v3: AVX2 and FMA (used by the avx2 dispatch target).
    [[nodiscard]] bool x86v3() const noexcept KEEL_RT { return x86v2() && avx && avx2 && fma && f16c; }
    /// Level v4 subset used by the avx512 dispatch target.
    [[nodiscard]] bool x86v4() const noexcept KEEL_RT { return x86v3() && avx512f && avx512bw && avx512dq && avx512vl; }
};

/// Runs detection (cpuid / OS queries). Threads: non-realtime; cheap.
CpuFeatures detectCpu() noexcept;

/// Features of this machine, detected during static initialisation of the base module.
/// Valid after static initialisation completes; realtime-safe to read.
const CpuFeatures& cpu() noexcept KEEL_RT;

} // namespace keel::base
