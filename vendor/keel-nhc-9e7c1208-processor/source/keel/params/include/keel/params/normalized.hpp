#pragma once

#include <keel/params/lane.hpp>
#include <keel/params/spec.hpp>

#include <cstdint>

namespace keel::params {

struct NormalizedPoint {
    Frames frame = 0;
    std::uint32_t param = 0;
    double normalized = 0.0;
};

[[nodiscard]] constexpr bool supportsNormalizedHostCurve(const Spec& spec) noexcept {
    constexpr std::uint32_t forbidden = Modulatable | RequiresReprepare | BypassParameter |
                                        HostModulatable | PerNote | ModulatePlain;
    return spec.mapping.kind == MappingKind::Linear && spec.mapping.isValid() &&
           spec.smoothing.kind == Smoothing::None && spec.smoothing.seconds == 0.0f &&
           (spec.flags & forbidden) == 0u;
}

}
