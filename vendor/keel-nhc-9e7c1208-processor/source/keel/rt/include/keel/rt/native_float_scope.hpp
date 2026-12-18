#pragma once

#include <keel/base/platform.hpp>

#include <cstdint>

#if KEEL_ARCH_X64
#include <xmmintrin.h>
#endif

namespace keel::rt {

class NativeFloatScope {
public:
    explicit NativeFloatScope(bool enabled = true) noexcept KEEL_RT : enabled_(enabled&& supported()) {
#if KEEL_ARCH_X64
        if (enabled_) {
            saved_ = _mm_getcsr();
            _mm_setcsr(0x1f80u);
        }
#endif
    }

    ~NativeFloatScope() noexcept KEEL_RT {
#if KEEL_ARCH_X64
        if (enabled_) {
            _mm_setcsr(saved_);
        }
#endif
    }

    NativeFloatScope(const NativeFloatScope&) = delete;
    NativeFloatScope& operator=(const NativeFloatScope&) = delete;

    [[nodiscard]] static constexpr bool supported() noexcept KEEL_RT { return KEEL_ARCH_X64 != 0; }

private:
    bool enabled_ = false;
    std::uint32_t saved_ = 0;
};

}
