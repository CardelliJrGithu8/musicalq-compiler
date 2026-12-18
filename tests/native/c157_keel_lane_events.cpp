#include "c157_keel_lane_events.hpp"

#include <array>
#include <bit>
#include <cstdio>
#include <span>

static_assert(KEEL_GUARDED == 1 && KEEL_CHECKS_ENABLED == 1);

namespace {

using musicalqcompiler::keel_bridge::Event;
using musicalqcompiler::keel_bridge::Result;
using musicalqcompiler::keel_bridge::Status;
using musicalqcompiler::keel_bridge::materialize;
using keel::params::Lane;
using keel::params::Run;

constexpr std::uint32_t kLeft = 0x13579bdf;
constexpr std::uint32_t kRight = 0x2468ace0;
constexpr std::uint32_t kPoisonFrame = 0xdeadbeef;
constexpr std::uint32_t kPoisonParameter = 0x89abcdef;
constexpr std::uint32_t kPoisonValue = 0x7fc0a5a5;
constexpr std::size_t kSlots = 514;
std::uint32_t checks = 0;
std::uint32_t failures = 0;
std::uint32_t cases = 0;

struct Buffer {
    std::uint32_t left = kLeft;
    std::array<Event, kSlots> events{};
    std::uint32_t right = kRight;
};
static_assert(sizeof(Buffer) == 8 + kSlots * 12);

std::uint32_t word(float value) noexcept { return std::bit_cast<std::uint32_t>(value); }
float value(std::uint32_t bits) noexcept { return std::bit_cast<float>(bits); }

void check(bool ok, const char* label) {
    ++checks;
    if (!ok) {
        ++failures;
        if (failures <= 64) {
            std::fprintf(stderr, "FAIL %s\n", label);
        }
    }
}

Buffer buffer() {
    Buffer result;
    for (auto& event : result.events) {
        event = {kPoisonFrame, kPoisonParameter, value(kPoisonValue)};
    }
    return result;
}

bool equal(const Event& a, const Event& b) noexcept {
    return a.frame == b.frame && a.parameter == b.parameter && word(a.value) == word(b.value);
}

void dump(const char* label, const char* side, const Buffer& data) {
    std::printf("WORDS %s %s %08x", label, side, data.left);
    for (const auto& event : data.events) {
        std::printf(" %08x:%08x:%08x", event.frame, event.parameter, word(event.value));
    }
    std::printf(" %08x\n", data.right);
}

void dump_input(const char* label, const char* side, const Lane& lane) {
    std::printf("INPUT %s %s kind=%u frames=%u", label, side, static_cast<unsigned>(lane.kind()), lane.frames());
    if (lane.kind() == Lane::Kind::Constant) {
        std::printf(" constant=%08x", word(lane.constantValue()));
    } else if (lane.kind() == Lane::Kind::Samples) {
        for (const auto sample : lane.samples()) {
            std::printf(" %08x", word(sample));
        }
    } else {
        for (const auto& run : lane.runs()) {
            std::printf(" [%u:%u:%08x:%08x:%u]", run.start, run.length, word(run.from), word(run.to), run.phase);
        }
    }
    std::printf("\n");
}

Buffer exercise(const char* label, const Lane& lane, std::uint32_t frames, std::size_t capacity,
                Status expected_status, std::span<const std::uint32_t> expected) {
    ++cases;
    Buffer actual = buffer();
    const Buffer before = actual;
    check(capacity <= actual.events.size(), "test capacity physical extent");
    if (capacity > actual.events.size()) {
        return actual;
    }
    dump_input(label, "before", lane);
    const Result result = materialize(lane, frames, std::span<Event>(actual.events.data(), capacity));
    dump_input(label, "after", lane);
    std::printf("CASE %s kind=%u lane_frames=%u requested=%u capacity=%zu status=%u count=%u\n",
                label, static_cast<unsigned>(lane.kind()), lane.frames(), frames, capacity,
                static_cast<unsigned>(result.status), result.count);
    std::printf("EXPECTED %s status=%u count=%zu", label, static_cast<unsigned>(expected_status), expected.size());
    for (const auto bits : expected) {
        std::printf(" %08x", bits);
    }
    std::printf("\n");
    dump(label, "before", before);
    dump(label, "after", actual);
    std::fflush(stdout);
    check(result.status == expected_status, label);
    check(result.count == expected.size(), "exact emitted count");
    check(actual.left == kLeft && actual.right == kRight, "outer guards");
    for (std::size_t slot = 0; slot < actual.events.size(); ++slot) {
        if (slot < expected.size()) {
            check(actual.events[slot].frame == slot, "stable local frame order");
            check(actual.events[slot].parameter == 0, "only parameter zero");
            check(word(actual.events[slot].value) == expected[slot], label);
        } else {
            check(equal(actual.events[slot], before.events[slot]), "untouched failure/unused capacity");
        }
    }
    return actual;
}

void constants_and_bounds() {
    std::array<std::uint32_t, 512> quarter{};
    quarter.fill(0x3e800000);
    exercise("constant-1", Lane::constant(0.25f, 1), 1, 1, Status::Ok,
             std::span<const std::uint32_t>(quarter).first(1));
    exercise("constant-511", Lane::constant(0.25f, 511), 511, 512, Status::Ok,
             std::span<const std::uint32_t>(quarter).first(511));
    exercise("constant-512", Lane::constant(0.25f, 512), 512, 514, Status::Ok, quarter);
    constexpr std::array<std::uint32_t, 3> negative_zero{0x80000000, 0x80000000, 0x80000000};
    exercise("constant-negative-zero", Lane::constant(-0.0f, 3), 3, 514, Status::Ok, negative_zero);
    exercise("zero-exact", Lane::constant(-0.0f, 0), 0, 0, Status::Ok, {});
    const Result empty = materialize(Lane{}, 0, {});
    std::printf("EMPTY_NULL status=%u count=%u\n", static_cast<unsigned>(empty.status), empty.count);
    check(empty.status == Status::Ok && empty.count == 0, "zero empty output span");
    exercise("zero-mismatched-lane", Lane::constant(0.25f, 1), 0, 514, Status::LaneLength, {});
    exercise("length-before-capacity", Lane::constant(0.25f, 0), 1, 0, Status::LaneLength, {});
    exercise("short-lane-511", Lane::constant(0.25f, 511), 512, 514, Status::LaneLength, {});
    exercise("long-lane-513", Lane::constant(0.25f, 513), 512, 514, Status::LaneLength, {});
    exercise("capacity-zero", Lane::constant(0.25f, 1), 1, 0, Status::Capacity, {});
    exercise("capacity-511", Lane::constant(0.25f, 512), 512, 511, Status::Capacity, {});
    exercise("limit-513", Lane::constant(0.25f, 513), 513, 514, Status::FrameLimit, {});
    exercise("limit-before-length-capacity", Lane{}, 0xffffffffu, 0, Status::FrameLimit, {});
}

void sample_bits_and_borrowing() {
    constexpr std::array<std::uint32_t, 10> expected{
        0x00000000, 0x80000000, 0x3f800000, 0xbf800000, 0x3e800000,
        0x3f000000, 0x7fc12345, 0x00000001, 0x7f800000, 0xff800000,
    };
    struct Samples {
        std::uint32_t left = kLeft;
        std::array<float, 10> values{};
        std::uint32_t right = kRight;
    } samples;
    for (std::size_t i = 0; i < expected.size(); ++i) {
        samples.values[i] = value(expected[i]);
    }
    const Lane borrowed = Lane::samples(samples.values);
    exercise("samples-bit-copy", borrowed, 10, 514, Status::Ok, expected);
    check(samples.left == kLeft && samples.right == kRight, "sample source guards");
    for (std::size_t i = 0; i < expected.size(); ++i) {
        check(word(samples.values[i]) == expected[i], "borrowed Samples remains unchanged");
    }
    samples.values[0] = 0.5f;
    auto changed = expected;
    changed[0] = 0x3f000000;
    exercise("samples-live-borrow", borrowed, 10, 10, Status::Ok, changed);
    check(samples.left == kLeft && samples.right == kRight, "live sample source guards");
    for (std::size_t i = 0; i < changed.size(); ++i) {
        check(word(samples.values[i]) == changed[i], "same borrowed Samples remains unchanged");
    }
    exercise("samples-length-refusal", Lane::samples(samples.values), 9, 514, Status::LaneLength, {});
}

void runs_and_nominal_phase() {
    constexpr std::array<std::uint32_t, 12> expected{
        0x00000000, 0x3e800000, 0x3f000000, 0x3f400000,
        0x40000000, 0x40000000, 0x40000000, 0x40000000,
        0xbf800000, 0xbf400000, 0xbf000000, 0xbe800000,
    };
    const std::array<Run, 3> runs{{{0, 4, 0.0f, 1.0f, 0}, {4, 4, 2.0f, 2.0f, 0}, {8, 8, -1.0f, 1.0f, 0}}};
    for (const auto& run : runs) {
        std::printf("RUN stepped start=%u length=%u from=%08x to=%08x phase=%u\n",
                    run.start, run.length, word(run.from), word(run.to), run.phase);
    }
    const auto before = runs;
    const Lane lane = Lane::runs(runs, 12);
    const Buffer events = exercise("runs-stepped-truncated", lane, 12, 514, Status::Ok, expected);
    std::array<float, 12> rendered{};
    lane.render(rendered);
    std::printf("RENDER stepped");
    for (const auto sample : rendered) { std::printf(" %08x", word(sample)); }
    std::printf("\n");
    for (std::size_t i = 0; i < rendered.size(); ++i) {
        check(word(rendered[i]) == expected[i], "canonical render secondary literal check");
        check(word(rendered[i]) == word(events.events[i].value), "render secondary adapter agreement");
    }
    constexpr std::array<std::uint32_t, 6> continued{
        0x3e800000, 0x3ec00000, 0x3f000000, 0x3f200000, 0x3f400000, 0x3f600000,
    };
    const std::array<Run, 1> phase{{{0, 8, 0.0f, 1.0f, 2}}};
    exercise("runs-phase-two", Lane::runs(phase, 6), 6, 6, Status::Ok, continued);
    constexpr std::array<std::uint32_t, 3> end_hold{0x3f400000, 0x3f600000, 0x3f800000};
    const std::array<Run, 1> ending{{{0, 8, 0.0f, 1.0f, 6}}};
    exercise("runs-nominal-end", Lane::runs(ending, 3), 3, 514, Status::Ok, end_hold);
    constexpr std::array<std::uint32_t, 3> negative_zero{0x80000000, 0x80000000, 0x80000000};
    const std::array<Run, 1> equal_zeros{{{0, 8, -0.0f, 0.0f, 2}}};
    exercise("runs-equal-signed-zeros", Lane::runs(equal_zeros, 3), 3, 514, Status::Ok, negative_zero);
    for (std::size_t i = 0; i < runs.size(); ++i) {
        check(runs[i].start == before[i].start && runs[i].length == before[i].length
                  && word(runs[i].from) == word(before[i].from) && word(runs[i].to) == word(before[i].to)
                  && runs[i].phase == before[i].phase, "all borrowed Run fields remain unchanged");
    }
    exercise("runs-length-refusal", lane, 11, 514, Status::LaneLength, {});
    exercise("runs-capacity-refusal", lane, 12, 11, Status::Capacity, {});
}

void uneven_partitions() {
    constexpr std::array<std::uint32_t, 16> expected{
        0xbf800000, 0xbf600000, 0xbf400000, 0xbf200000, 0xbf000000, 0xbec00000, 0xbe800000, 0xbe000000,
        0x00000000, 0x3e000000, 0x3e800000, 0x3ec00000, 0x3f000000, 0x3f200000, 0x3f400000, 0x3f600000,
    };
    const std::array<Run, 1> whole_run{{{0, 16, -1.0f, 1.0f, 0}}};
    const Buffer whole = exercise("partition-whole", Lane::runs(whole_run, 16), 16, 514, Status::Ok, expected);
    constexpr std::array<std::uint32_t, 4> lengths{3, 1, 7, 5};
    constexpr std::array<const char*, 4> names{"partition-0", "partition-1", "partition-2", "partition-3"};
    std::size_t cursor = 0;
    for (std::size_t i = 0; i < lengths.size(); ++i) {
        const auto count = lengths[i];
        const std::array<Run, 1> part{{{0, 16, -1.0f, 1.0f, static_cast<std::uint32_t>(cursor)}}};
        std::printf("PARTITION case=%s nominal=16 phase=%zu frames=%u\n", names[i], cursor, count);
        const Buffer actual = exercise(names[i], Lane::runs(part, count), count, 514, Status::Ok,
                                       std::span<const std::uint32_t>(expected).subspan(cursor, count));
        for (std::size_t frame = 0; frame < count; ++frame) {
            check(word(actual.events[frame].value) == word(whole.events[cursor + frame].value),
                  "same nominal run matches uncut timeline");
        }
        cursor += count;
    }
    check(cursor == expected.size(), "uneven partitions cover exact timeline");
}

}

int main() {
    std::printf("C157_LANE_EVENTS revision=ad804e257f6bd7ea914b1722376835be28162d9c version=%d.%d.%d checks_enabled=%d guarded_definition=%d allocation_interposition=0 generated_DSP=0\n",
                KEEL_VERSION_MAJOR, KEEL_VERSION_MINOR, KEEL_VERSION_PATCH, KEEL_CHECKS_ENABLED, KEEL_GUARDED);
    constants_and_bounds();
    sample_bits_and_borrowing();
    runs_and_nominal_phase();
    uneven_partitions();
    std::printf("SUMMARY cases=%u checks=%u failures=%u no_runtime_allocation_claim=1 no_module_or_DSP_load=1\n", cases, checks, failures);
    if (std::fflush(stdout) != 0 || std::ferror(stdout) != 0) {
        return 2;
    }
    return failures == 0 ? 0 : 1;
}
