#include "c159_cooperation_host.hpp"

#include <keel/base/roles.hpp>
#include <keel/processor/instance.hpp>
#include <keel/processor/testing/host.hpp>

#include <array>
#include <bit>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <limits>
#include <span>
#include <type_traits>

static_assert(KEEL_GUARDED == 1 && KEEL_CHECKS_ENABLED == 1);
static_assert(sizeof(void*) == 8 && sizeof(wchar_t) == 2 && std::endian::native == std::endian::little);

namespace {

namespace core = musicalqcompiler::headless;
using core::Api;
using core::Event;
using core::Model;
using core::Snapshot;
using core::kFrames;
using core::kLeft;
using core::kPoison;
using core::kRight;
using core::kUnset;
using core::stop;
using core::value;
using core::word;
using keel::processor::ProcessStatus;
constexpr std::uint32_t kMaxRecords = 64;
constexpr std::uint32_t kExpectedRecords = 63;
std::uint32_t records = 0;
std::uint32_t checks = 0;
std::uint32_t failures = 0;

void check(bool ok, const char* label) {
    ++checks;
    if (!ok) {
        ++failures;
        if (failures <= 64) {
            std::fprintf(stderr, "C159 failure %s check=%u\n", label, checks);
        }
    }
}

void write_bytes(const void* buffer, std::size_t bytes) {
    const auto* at = static_cast<const unsigned char*>(buffer);
    const HANDLE output = GetStdHandle(STD_OUTPUT_HANDLE);
    while (bytes != 0) {
        const DWORD request = static_cast<DWORD>(bytes);
        DWORD done = 0;
        if (!WriteFile(output, at, request, &done, nullptr) || done == 0 || done > request) {
            stop("stdout", 2);
        }
        at += done;
        bytes -= done;
    }
}

struct HostBuffers {
    std::array<std::uint32_t, kFrames> input{};
    std::array<std::uint32_t, kFrames> output{};
};

struct Record {
    std::array<std::uint32_t, 36> meta{};
    std::array<std::uint32_t, kFrames> lane{};
    Snapshot before{};
    Snapshot after{};
    HostBuffers hostBefore{};
    HostBuffers hostAfter{};
};
static_assert(sizeof(Snapshot) == 2574 * 4 && sizeof(HostBuffers) == 1024 * 4);
static_assert(sizeof(Record) == 7744 * 4 && alignof(Record) == 4 && std::is_trivially_copyable_v<Record>);
static_assert(offsetof(Record, lane) == 36 * 4 && offsetof(Record, before) == 548 * 4);
static_assert(offsetof(Record, after) == 3122 * 4 && offsetof(Record, hostBefore) == 5696 * 4);
static_assert(offsetof(Record, hostAfter) == 6720 * 4);
static_assert(kMaxRecords * sizeof(Record) + 256 + 8192 == 1990912);
static_assert(kMaxRecords * sizeof(Record) + 256 + 8192 < 2 * 1024 * 1024);

void preflight(const Api& api, std::uint32_t fingerprint, std::uint64_t imageBytes) {
    std::array<std::uint32_t, 14> ordinary{};
    std::array<std::uint32_t, 7> events{};
    ordinary.fill(kPoison);
    events.fill(kPoison);
    ordinary.front() = events.front() = kLeft;
    ordinary.back() = events.back() = kRight;
    std::array<std::uint32_t, 64> header{};
    header[0] = 0x39353143;
    header[1] = 0x3254554f;
    header[2] = 2;
    header[3] = static_cast<std::uint32_t>(header.size());
    header[4] = sizeof(Record) / 4;
    header[5] = kMaxRecords;
    header[6] = kFrames;
    header[7] = fingerprint;
    header[8] = 24;
    header[9] = static_cast<std::uint32_t>(imageBytes);
    header[10] = static_cast<std::uint32_t>(imageBytes >> 32);
    header[12] = _mm_getcsr();
    header[11] = api.query(ordinary.data() + 1, 48);
    header[13] = _mm_getcsr();
    header[15] = _mm_getcsr();
    header[14] = api.queryEvents(events.data() + 1, 20);
    header[16] = _mm_getcsr();
    header[17] = KEEL_GUARDED;
    header[18] = KEEL_CHECKS_ENABLED;
    header[19] = _mm_getcsr();
    for (std::size_t i = 0; i < ordinary.size(); ++i) {
        header[20 + i] = ordinary[i];
    }
    for (std::size_t i = 0; i < events.size(); ++i) {
        header[34 + i] = events[i];
    }
    write_bytes(header.data(), sizeof(header));
    constexpr std::array<std::uint32_t, 12> expected{1, 48, 24, 4, 1, 1, 1, 4096, 0, 0, 8000, 192000};
    constexpr std::array<std::uint32_t, 5> eventExpected{1, 20, 12, 4, 4096};
    bool valid = header[11] == 0 && header[14] == 0 && header[12] == header[13] && header[15] == header[16] &&
        ordinary.front() == kLeft && ordinary.back() == kRight && events.front() == kLeft && events.back() == kRight;
    for (std::size_t i = 0; i < expected.size(); ++i) {
        valid = valid && ordinary[i + 1] == expected[i];
    }
    for (std::size_t i = 0; i < eventExpected.size(); ++i) {
        valid = valid && events[i + 1] == eventExpected[i];
    }
    if (!valid) {
        stop("guarded ordinary/event query contract", 4);
    }
}

std::uint32_t gain_word(std::uint32_t sourceFrame) noexcept {
    if (sourceFrame == 0 || sourceFrame == 64 || sourceFrame >= 448) {
        return 0x3f000000;
    }
    if (sourceFrame < 64) {
        return 0x3e800000;
    }
    return sourceFrame < 257 ? 0x3f800000 : 0x40000000;
}

std::uint32_t input_word(std::uint32_t sourceFrame) noexcept {
    const bool even = sourceFrame % 2 == 0;
    switch (gain_word(sourceFrame)) {
        case 0x3e800000: return even ? 0x40800000u : 0xc0000000u;
        case 0x3f000000: return even ? 0x40000000u : 0xbf800000u;
        case 0x3f800000: return even ? 0x3f800000u : 0xbf000000u;
        default: return even ? 0x3f000000u : 0xbe800000u;
    }
}

std::uint32_t output_word(std::uint32_t sourceFrame) noexcept {
    return sourceFrame % 2 == 0 ? 0x3f800000u : 0x3f000000u;
}

std::uint32_t memory_word(std::uint32_t sourceFrame) noexcept {
    return sourceFrame % 2 == 0 ? 0x3f800000u : 0u;
}

struct Point {
    std::uint32_t sourceFrame;
    std::uint32_t gain;
};
constexpr std::array<Point, 5> kPoints{{{64, 0x3f000000}, {65, 0x3e800000}, {65, 0x3f800000},
    {257, 0x40000000}, {448, 0x3f000000}}};

class Harness {
public:
    Harness(const keel::base::NonRealtime& nrt, const Api& api, std::uint32_t fingerprint,
            std::uint32_t profile, std::uint32_t capacity, bool shared)
        : host(nrt, keel::processor::Instance::create<Model>(nrt, keel::processor::nullHostLink(), api, fingerprint)),
          profile_(profile), capacity_(capacity), shared_(shared), fingerprint_(fingerprint) {
        model = host.instance().modelAs<Model>();
        if (model == nullptr) {
            stop("real Instance Model type", 4);
        }
        const auto gain = host.instance().parameters().indexOf(core::kGain);
        if (!gain.has_value()) {
            stop("augmented stable gain Id", 4);
        }
        model->gainIndex = *gain;
        model->bypassIndex = host.instance().bypassParameter();
        host.setInPlace(shared_);
        check(host.instance().parameters().size() == 2 && model->gainIndex != model->bypassIndex, "augmented table");
        check(!Model::spec().has(keel::processor::CapabilityInPlace), "normalizing Model capability unchanged");
    }

    void configure() {
        const Snapshot before = model->snapshot();
        const HostBuffers hostBefore = buffers();
        const std::uint32_t previous = model->calls;
        const std::uint32_t mx = _mm_getcsr();
        const auto status = host.configure(48000.0, capacity_, keel::audio::ChannelLayout::mono());
        const std::uint32_t afterMx = _mm_getcsr();
        emit(2, 0, 0, before, hostBefore, previous, status.ok() ? 0u : status.error().code, mx, afterMx);
        check(status.ok(), "real Host configure");
        check(model->raw == 0 && model->mxBefore == model->mxAfter && !model->failed, "native prepare result/MXCSR");
        check(model->state.values[0] == 1096107009 && model->state.values[1] == capacity_ &&
            model->state.values[2] == 0x473b8000 && model->state.values[3] == fingerprint_, "literal prepared header");
        check(model->state.values[4] == 0x80000000 && model->state.values[5] == 0x3f000000, "literal prepared defaults");
        if (!status.ok()) {
            stop("recorded configure failure", 4);
        }
        sharing();
        guards();
    }

    void queue(std::uint32_t offset, std::uint32_t gain) {
        if (queuedAttempts >= 32) {
            stop("finite queued response capacity", 4);
        }
        const bool accepted = host.instance().automation().push({offset, model->gainIndex, value(gain),
            keel::params::PointKind::Value, {}});
        if (accepted) {
            queuedAccepted |= std::uint32_t{1} << queuedAttempts;
        }
        ++queuedAttempts;
    }

    void process(std::uint32_t frames, std::uint32_t position) {
        if (frames > capacity_ || position > 512 || (frames != 0 && position + frames > 513)) {
            stop("finite practical fixture geometry", 4);
        }
        auto in = host.input();
        auto out = host.output();
        if (frames != 0) {
            for (std::uint32_t frame = 0; frame < capacity_; ++frame) {
                out.at(0, frame) = value(kPoison);
            }
            for (std::uint32_t frame = 0; frame < capacity_; ++frame) {
                in.at(0, frame) = value(frame < frames ? input_word(position + frame) : kPoison);
            }
        }
        const Snapshot before = model->snapshot();
        const HostBuffers hostBefore = buffers();
        const std::uint32_t previous = model->calls;
        const std::uint32_t saved = _mm_getcsr();
        _mm_setcsr(0x1fbf);
        const std::uint32_t mx = _mm_getcsr();
        const ProcessStatus status = host.process(frames, position);
        const std::uint32_t afterMx = _mm_getcsr();
        _mm_setcsr(saved);
        const HostBuffers hostAfter = buffers();
        emit(1, frames, position, before, hostBefore, previous, static_cast<std::uint32_t>(status), mx, afterMx);
        check(status == ProcessStatus::Continue, "actual Host status");
        check(model->calls == previous + 1, "actual Model dispatch count");
        check(mx == 0x1fbf && afterMx == 0x1fbf, "selected saturated Host MXCSR");
        check(model->raw == 0 && !model->failed && model->mxBefore == 0x9fff && model->mxAfter == 0x9fff,
              "direct Native full incoming word");
        check(model->eventCount == frames, "exact materialized count");
        check(model->callbackInputEqual == (frames == 0 && shared_ ? 1u : 0u), "actual callback physical bases");
        check(model->callbackOverlap == 0, "actual callback range nonoverlap");
        check(model->state.values[4] == (frames == 0 ? 0x3f800000u : memory_word(position + frames - 1)),
              "phase-sensitive literal memory");
        check(model->state.values[5] == (frames == 0 ? 0x3e800000u : gain_word(position + frames - 1)),
              "literal carried native gain");
        if (frames == 0) {
            check(position == 1 && before.state[5] == 0x3f800000 && before.state[6] == 0x3f000000,
                  "zero follows nonzero-memory prelude");
            check(model->setStatus == 0 && model->syncWord == 0x3e800000 && model->adapterStatus == kUnset &&
                model->setMxBefore == 0x9fff && model->setMxAfter == 0x9fff, "zero scalar sync/no sampled Lane");
            const Snapshot after = model->snapshot();
            check(after.input == before.input && after.output == before.output && after.events == before.events,
                  "zero preserves complete private storage");
            check(hostBefore.input == hostAfter.input && hostBefore.output == hostAfter.output,
                  "zero preserves complete caller Host storage");
        } else {
            check(model->adapterStatus == 0 && model->setStatus == kUnset && model->setMxBefore == 0 && model->setMxAfter == 0,
                  "positive unchanged Lane route");
        }
        for (std::uint32_t frame = 0; frame < kFrames; ++frame) {
            const bool active = frame < frames;
            const std::uint32_t expectedInput = active ? input_word(position + frame) : kPoison;
            const std::uint32_t expectedOutput = active ? output_word(position + frame) : kPoison;
            const std::uint32_t preludeInput = frame == 0 ? 0x40000000u : kPoison;
            const std::uint32_t preludeOutput = frame == 0 ? 0x3f800000u : kPoison;
            const std::uint32_t expectedHostInputBefore = frames == 0 ? (shared_ ? preludeOutput : preludeInput) : expectedInput;
            const std::uint32_t expectedHostOutputBefore = frames == 0 ? preludeOutput : (shared_ ? expectedInput : kPoison);
            const std::uint32_t expectedHostInputAfter = frames == 0 ? expectedHostInputBefore :
                (shared_ ? expectedOutput : expectedInput);
            const std::uint32_t expectedHostOutputAfter = frames == 0 ? preludeOutput : expectedOutput;
            check(hostBefore.input[frame] == expectedHostInputBefore, "complete Host input before");
            check(hostBefore.output[frame] == expectedHostOutputBefore, "complete Host output before");
            check(hostAfter.input[frame] == expectedHostInputAfter, "complete Host input after");
            check(hostAfter.output[frame] == expectedHostOutputAfter, "complete Host output after");
            check(model->laneWords[frame] == (active ? gain_word(position + frame) : kPoison), "literal Lane/tail");
            check(word(model->input.values[frame]) == (frames == 0 ? preludeInput : expectedInput), "complete Native input");
            check(word(model->output.values[frame]) == (frames == 0 ? preludeOutput : expectedOutput), "complete Native output");
            const Event& event = model->events.values[frame];
            const bool retainedPrelude = frames == 0 && frame == 0;
            check(event.frame == (active ? frame : (retainedPrelude ? 0u : kPoison)) &&
                event.parameter == (active || retainedPrelude ? 0u : kPoison) &&
                word(event.value) == (active ? gain_word(position + frame) : (retainedPrelude ? 0x3f000000u : kPoison)),
                  "complete Native Event/tail");
        }
        sharing();
        guards();
    }

    void close() {
        const Snapshot before = model->snapshot();
        const HostBuffers hostBefore = buffers();
        const std::uint32_t previous = model->calls;
        const std::uint32_t mx = _mm_getcsr();
        host.instance().deactivate();
        model->release();
        const std::uint32_t afterMx = _mm_getcsr();
        emit(6, 0, 513, before, hostBefore, previous, 0, mx, afterMx);
        check(model->raw == 0 && model->mxBefore == model->mxAfter && !model->failed, "native release result");
        const HostBuffers hostAfter = buffers();
        check(hostBefore.input == hostAfter.input && hostBefore.output == hostAfter.output, "release Host storage unchanged");
        sharing();
        guards();
    }

private:
    HostBuffers buffers() {
        HostBuffers result{};
        result.input.fill(kPoison);
        result.output.fill(kPoison);
        if (host.maxFrames() == 0 || host.maxFrames() > kFrames || host.inputBusCount() != 1 || host.outputBusCount() != 1) {
            return result;
        }
        const auto in = host.input();
        const auto out = host.output();
        if (in.numChannels() != 1 || out.numChannels() != 1 ||
            in.numFrames() != host.maxFrames() || out.numFrames() != host.maxFrames()) {
            return result;
        }
        for (std::uint32_t frame = 0; frame < host.maxFrames(); ++frame) {
            result.input[frame] = word(in.at(0, frame));
            result.output[frame] = word(out.at(0, frame));
        }
        return result;
    }

    void sharing() {
        const auto in = host.input();
        const auto out = host.output();
        check(host.sharedOutputs() == (shared_ ? 1u : 0u), "actual configured Host sharing");
        check((in.data(0) == out.data(0)) == shared_, "actual full-capacity Host bases");
        check(in.aliases(out) == shared_, "actual nonempty full-capacity Host ranges");
    }

    void guards() const {
        check(model->state.left == kLeft && model->state.right == kRight, "state guards");
        check(model->input.left == kLeft && model->input.right == kRight, "Native input guards");
        check(model->output.left == kLeft && model->output.right == kRight, "Native output guards");
        check(model->events.left == kLeft && model->events.right == kRight, "Native Event guards");
    }

    void emit(std::uint32_t kind, std::uint32_t frames, std::uint32_t position,
              const Snapshot& before, const HostBuffers& hostBefore, std::uint32_t previous,
              std::uint32_t status, std::uint32_t callerBefore, std::uint32_t callerAfter) {
        if (records >= kMaxRecords - 1) {
            stop("finite raw record capacity", 4);
        }
        Record record{};
        std::uint32_t actualShared = kUnset;
        std::uint32_t actualHostEqual = kUnset;
        if (host.maxFrames() != 0 && host.inputBusCount() == 1 && host.outputBusCount() == 1) {
            actualShared = static_cast<std::uint32_t>(host.sharedOutputs());
            actualHostEqual = host.input().data(0) == host.output().data(0) ? 1u : 0u;
        }
        record.meta = {kind, records + 1, profile_, shared_ ? 1u : 0u, frames, position, 0, status,
            model->raw, model->adapterStatus, model->eventCount, previous, model->calls,
            model->configures, model->resets, model->flushes, model->setStatus, callerBefore, callerAfter,
            model->mxBefore, model->mxAfter, model->syncWord, model->gainIndex, model->bypassIndex,
            model->capacity, fingerprint_, model->setMxBefore, model->setMxAfter,
            model->failed ? 1u : 0u, model->prepared ? 1u : 0u, queuedAttempts, queuedAccepted,
            actualShared, actualHostEqual, model->callbackInputEqual, model->callbackOverlap};
        record.lane = model->laneWords;
        record.before = before;
        record.after = model->snapshot();
        record.hostBefore = hostBefore;
        record.hostAfter = buffers();
        ++records;
        write_bytes(&record, sizeof(record));
        for (std::uint32_t attempt = 0; attempt < queuedAttempts; ++attempt) {
            check((queuedAccepted & (std::uint32_t{1} << attempt)) != 0, "checked actual queue response");
        }
        queuedAttempts = queuedAccepted = 0;
    }

    keel::processor::testing::Host host;
    Model* model = nullptr;
    std::uint32_t profile_;
    std::uint32_t capacity_;
    bool shared_;
    std::uint32_t fingerprint_;
    std::uint32_t queuedAttempts = 0;
    std::uint32_t queuedAccepted = 0;
};

void profile(const keel::base::NonRealtime& nrt, const Api& api, std::uint32_t fingerprint,
             std::uint32_t id, std::uint32_t capacity, bool shared) {
    Harness test(nrt, api, fingerprint, id, capacity, shared);
    test.configure();
    test.process(1, 0);
    test.queue(0, 0x3e800000);
    test.process(0, 1);
    for (std::uint32_t start = 1; start <= 512; start += capacity) {
        for (const Point& point : kPoints) {
            if (point.sourceFrame >= start && point.sourceFrame < start + capacity) {
                test.queue(point.sourceFrame - start, point.gain);
            }
        }
        test.process(capacity, start);
    }
    test.close();
}

}

int wmain(int argc, wchar_t** argv) {
    const std::uint32_t initialMxcsr = _mm_getcsr();
    _mm_setcsr(0x1f80);
    std::array<unsigned char, 32> expected{};
    std::uint64_t imageBytes = 0;
    std::uint64_t fingerprint = 0;
    if (argc != 5 || !core::absolute_path(argv[1]) || !core::digest_words(argv[2], expected) ||
        !core::decimal(argv[3], imageBytes) || imageBytes == 0 || !core::decimal(argv[4], fingerprint) ||
        fingerprint > std::numeric_limits<std::uint32_t>::max()) {
        stop("arguments ABSOLUTE_DLL SHA256 BYTES FINGERPRINT", 2);
    }
    core::HeldModule module;
    module.open(argv[1], expected, imageBytes);
    const auto expectedFingerprint = static_cast<std::uint32_t>(fingerprint);
    preflight(module.api, expectedFingerprint, imageBytes);
    keel::base::NonRealtime nrt;
    check(keel::processor::isValid(Model::spec()), "actual static processor Spec");
    std::uint32_t id = 0;
    for (const std::uint32_t capacity : std::array<std::uint32_t, 4>{64, 128, 256, 512}) {
        profile(nrt, module.api, expectedFingerprint, ++id, capacity, false);
        profile(nrt, module.api, expectedFingerprint, ++id, capacity, true);
    }
    check(id == 8 && records == kExpectedRecords - 1, "finite profile and operation census");
    Record summary{};
    summary.meta[0] = 9;
    summary.meta[1] = ++records;
    summary.meta[2] = records;
    summary.meta[3] = checks;
    summary.meta[4] = failures;
    write_bytes(&summary, sizeof(summary));
    module.close();
    _mm_setcsr(initialMxcsr);
    return failures == 0 ? 0 : 1;
}
