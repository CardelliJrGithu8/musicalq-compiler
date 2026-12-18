#pragma once

#include <keel/params/lane.hpp>

#include <cstddef>
#include <cstdint>
#include <limits>
#include <span>
#include <type_traits>

namespace musicalqcompiler::keel_bridge {

inline constexpr std::uint32_t kMaxFrames = 512;

struct Event {
    std::uint32_t frame;
    std::uint32_t parameter;
    float value;
};

static_assert(sizeof(std::uint32_t) == 4 && sizeof(float) == 4);
static_assert(std::numeric_limits<float>::is_iec559 && std::numeric_limits<float>::digits == 24);
static_assert(std::is_standard_layout_v<Event> && std::is_trivially_copyable_v<Event>);
static_assert(sizeof(Event) == 12 && alignof(Event) == 4);
static_assert(offsetof(Event, frame) == 0 && offsetof(Event, parameter) == 4 && offsetof(Event, value) == 8);

enum class Status : std::uint32_t {
    Ok,
    FrameLimit,
    LaneLength,
    Capacity,
};

struct Result {
    Status status;
    std::uint32_t count;
};

[[nodiscard]] inline Result materialize(const keel::params::Lane& lane, std::uint32_t frames,
                                        std::span<Event> output) noexcept {
    if (frames > kMaxFrames) {
        return {Status::FrameLimit, 0};
    }
    if (lane.frames() != frames) {
        return {Status::LaneLength, 0};
    }
    if (output.size() < frames) {
        return {Status::Capacity, 0};
    }
    for (std::uint32_t frame = 0; frame < frames; ++frame) {
        output[frame] = {frame, 0, lane.at(frame)};
    }
    return {Status::Ok, frames};
}

}
