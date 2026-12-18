#include "c159_cooperation_host.hpp"

#include <keel/base/mutex.hpp>
#include <keel/state/binary_codec.hpp>
#include <keel/state/serializable.hpp>

#include <algorithm>
#include <cstring>
#include <string>

namespace {
namespace core = musicalqcompiler::headless;
using u32 = std::uint32_t;
using core::Model;
using core::Api;
using core::kFrames;
using core::kLeft;
using core::kRight;
using core::Snapshot;
using core::kPoison;
using core::kUnset;
using core::word;
using core::value;
using core::stop;
using keel::processor::StateContext;
constexpr u32 kCapacity = 16;
constexpr u32 kMaxRecords = 40;
constexpr u32 kExpectedRecords = 34;
constexpr u32 kBlobBytes = 4096;
constexpr u32 kMessageBytes = 128;
constexpr u32 kFingerprint = 6623332;
constexpr u32 W(float x) { return std::bit_cast<u32>(x); }
u32 records = 0;
u32 checks = 0;
u32 failures = 0;
std::array<u32, 16> census{};

void check(bool ok, const char* label) {
    ++checks;
    if (!ok) {
        ++failures;
        if (failures <= 64) std::fprintf(stderr, "C160 failure %.80s check=%u\n", label, checks);
    }
}

void write_bytes(const void* data, std::size_t bytes) {
    const auto* next = static_cast<const unsigned char*>(data);
    while (bytes != 0) {
        DWORD done = 0;
        const auto request = static_cast<DWORD>(bytes);
        if (!WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), next, request, &done, nullptr) || done == 0 || done > request)
            stop("C160 stdout", 2);
        next += done;
        bytes -= done;
    }
}

enum class Kind : u32 { Configure = 1, Set = 2, Save = 3, Load = 4, Process = 5,
                        Flush = 6, Queue = 7, Release = 8, Summary = 9 };
struct HostBuffers {
    std::array<u32, kCapacity> input{};
    std::array<u32, kCapacity> output{};
};
struct Record {
    std::array<u32, 192> meta{};
    std::array<std::array<u32, core::kFrames>, 2> lane{};
    std::array<Snapshot, 2> before{};
    std::array<Snapshot, 2> after{};
    std::array<HostBuffers, 2> hostBefore{};
    std::array<HostBuffers, 2> hostAfter{};
    std::array<std::byte, kBlobBytes> blob{};
    std::array<char, kMessageBytes> message{};
};
static_assert(sizeof(Snapshot) == 2574 * 4 && sizeof(HostBuffers) == 32 * 4);
static_assert(sizeof(Record) == 12696 * 4 && alignof(Record) == 4 && std::is_trivially_copyable_v<Record>);
static_assert(offsetof(Record, lane) == 192 * 4);
static_assert(offsetof(Record, before) == 1216 * 4 && offsetof(Record, after) == 6364 * 4);
static_assert(offsetof(Record, hostBefore) == 11512 * 4 && offsetof(Record, hostAfter) == 11576 * 4);
static_assert(offsetof(Record, blob) == 11640 * 4 && offsetof(Record, message) == 12664 * 4);
static_assert(40 * sizeof(Record) + 256 + 8192 == 2039808);
static_assert(40 * sizeof(Record) + 256 + 8192 < 2 * 1024 * 1024);
static_assert(64 * 112 + 512 <= 8192);

void preflight(const Api& api, std::uint32_t fingerprint, std::uint64_t imageBytes) {
    std::array<std::uint32_t, 14> ordinary{};
    std::array<std::uint32_t, 7> events{};
    ordinary.fill(kPoison);
    events.fill(kPoison);
    ordinary.front() = events.front() = kLeft;
    ordinary.back() = events.back() = kRight;
    std::array<std::uint32_t, 64> header{};
    header[0] = 0x30363143;
    header[1] = 0x3154554f;
    header[2] = 1;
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
    header[41] = kCapacity; header[42] = kExpectedRecords; header[43] = 2;
    header[44] = kBlobBytes; header[45] = kMessageBytes; header[46] = 27; header[47] = 13;
    header[48] = 3; header[49] = 3; header[50] = 1; header[51] = 6; header[52] = 4;
    header[53] = 2; header[54] = 5; header[55] = 2; header[56] = 23; header[57] = 110;
    header[58] = 7; header[59] = 192; header[60] = 2574; header[61] = 32;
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


bool equal(const Snapshot& a, const Snapshot& b) {
    return a.state == b.state && a.input == b.input && a.output == b.output && a.events == b.events;
}
bool equal(const HostBuffers& a, const HostBuffers& b) {
    return a.input == b.input && a.output == b.output;
}

struct Slot {
    Slot(const keel::base::NonRealtime& nrt, const core::Api& api)
        : host(nrt, keel::processor::Instance::create<Model>(nrt, keel::processor::nullHostLink(), api, kFingerprint)) {
        model = host.instance().modelAs<Model>();
        if (model == nullptr) stop("C160 real Model", 4);
        const auto gain = host.instance().parameters().indexOf(core::kGain);
        if (!gain.has_value()) stop("C160 stable gain Id", 4);
        model->gainIndex = *gain;
        model->bypassIndex = host.instance().bypassParameter();
        host.setInPlace(false);
    }
    HostBuffers buffers() {
        HostBuffers out;
        out.input.fill(kPoison); out.output.fill(kPoison);
        if (host.maxFrames() == 0) return out;
        if (host.maxFrames() != kCapacity || host.inputBusCount() != 1 || host.outputBusCount() != 1)
            stop("C160 Host geometry", 4);
        for (u32 i = 0; i < kCapacity; ++i) {
            out.input[i] = word(host.input().at(0, i));
            out.output[i] = word(host.output().at(0, i));
        }
        return out;
    }
    keel::processor::testing::Host host;
    Model* model = nullptr;
    u32 position = 0;
};

class Fixture {
public:
    Fixture(const keel::base::NonRealtime& nrt, const core::Api& api, const wchar_t* output)
        : a(nrt, api), b(nrt, api), output_(output) {}
    Slot& slot(u32 which) { return which == 0 ? a : b; }

    void configure(u32 which) {
        Record r = begin(Kind::Configure, which);
        Slot& s = slot(which);
        keel::base::Status status;
        {
            keel::base::LockGuard lock(s.host.instance().controlMutex());
            status = s.host.configure(48000.0, kCapacity, keel::audio::ChannelLayout::mono());
        }
        status_result(r, status);
        ++census[10]; ++census[13];
        r.meta[10] = 1;
        if (status.ok()) {
            for (u32 i = 0; i < kCapacity; ++i) {
                s.host.input().at(0, i) = value(kPoison);
                s.host.output().at(0, i) = value(kPoison);
            }
        }
        finish(r);
        check(status.ok(), "Host configure");
        check(s.model->prepared && !s.model->failed && s.model->raw == 0, "Native prepare");
        check(s.model->state.values[0] == 1096107009 && s.model->state.values[1] == kCapacity &&
              s.model->state.values[2] == W(48000.0f) && s.model->state.values[3] == kFingerprint, "Native header");
        check(s.model->state.values[4] == 0x80000000u && s.model->state.values[5] == W(0.5f), "Native fresh memory");
        if (!status.ok()) stop("C160 recorded configure failure", 4);
    }

    void set(u32 which, u32 gain) {
        Record r = begin(Kind::Set, which, 0, slot(which).position);
        r.meta[31] = gain;
        {
            keel::base::LockGuard lock(slot(which).host.instance().controlMutex());
            slot(which).host.instance().values().set(slot(which).model->gainIndex, value(gain));
        }
        finish(r);
        no_native(r);
        check(r.meta[64 + which*8 + 1] == gain, "Control set value");
        check(r.meta[64 + which*8 + 3] == r.meta[48 + which*8 + 3], "edit is not a load");
    }

    void save() {
        Record r = begin(Kind::Save, 0, 0, a.position);
        r.meta[37] = static_cast<u32>(StateContext::Project);
        {
            keel::base::LockGuard lock(a.host.instance().controlMutex());
            saved = a.host.instance().saveBytes(StateContext::Project);
        }
        ++census[4];
        r.meta[6] = 3; r.meta[7] = static_cast<u32>(saved.size());
        auto decoded = blob(r, saved, 1);
        if (decoded.ok() && saved.size() > keel::state::binary::kHeaderSize && saved.size() <= kBlobBytes) {
            truncated = saved; truncated.pop_back();
            auto futureTree = decoded.value();
            futureTree.child("musicalqcompiler.c158").set(keel::state::kVersionKey, std::int64_t{2});
            future = keel::state::binary::encode(futureTree);
        }
        finish(r);
        no_native(r);
        check(decoded.ok() && r.meta[18] == 1 && r.meta[19] == 1 && r.meta[20] == 2 &&
              r.meta[21] == 1 && r.meta[22] == 2 && r.meta[23] == W(0.25f) && r.meta[24] == 0 &&
              r.meta[25] == 5 && r.meta[26] == 1, "saved canonical envelope");
        check(!truncated.empty() && future.size() == saved.size(), "canonical control extents");
        u32 differences = 0;
        for (std::size_t i = 0; i < saved.size() && i < future.size(); ++i)
            if (saved[i] != future[i]) ++differences;
        check(differences == 1, "single canonical version-byte difference");
        if (!decoded.ok() || truncated.empty() || future.empty()) stop("C160 recorded save failure", 4);
        save_file(L"saved-project.klst", saved);
        save_file(L"truncated.klst", truncated);
        save_file(L"too-new.klst", future);
    }

    void load(u32 which, u32 id, StateContext context, u32 expectedCode) {
        const auto& bytes = id == 1 ? saved : (id == 2 ? truncated : future);
        Record r = begin(Kind::Load, which, 0, slot(which).position);
        r.meta[37] = static_cast<u32>(context);
        auto decoded = blob(r, bytes, id);
        static_cast<void>(decoded);
        keel::base::Status status;
        {
            keel::base::LockGuard lock(slot(which).host.instance().controlMutex());
            status = slot(which).host.instance().loadBytes(bytes, context);
        }
        status_result(r, status);
        ++census[5];
        ++census[status.ok() ? 6 : 7];
        finish(r);
        no_native(r);
        check(status.ok() == (expectedCode == 0), "actual load success/refusal");
        check(status.error().code == expectedCode &&
              static_cast<u32>(status.error().domain) == (expectedCode == 0 ? 0u : 1u), "actual load domain/code");
        if (expectedCode == 12) check(std::strcmp(r.message.data(), "binary state ends in the middle of a value") == 0,
                                     "truncated KLST causal diagnostic");
        if (expectedCode == 13) check(std::strcmp(r.message.data(), "module state was written by a newer build") == 0,
                                     "schema causal diagnostic");
        if (expectedCode != 0) {
            for (u32 i = 0; i < 16; ++i) check(r.meta[48 + i] == r.meta[64 + i], "refusal Control unchanged");
        } else {
            check(r.meta[64 + which*8 + 1] == W(0.25f) && r.meta[64 + which*8 + 2] == 0,
                  "recalled Control values");
            check(r.meta[64 + which*8 + 3] == r.meta[48 + which*8 + 3] + 1,
                  "successful load publication count");
        }
        for (u32 i = 0; i < 8; ++i) check(r.meta[80 + i] == r.meta[88 + i], "load has not rendered Audio");
    }

    void process(u32 which, u32 position, std::span<const u32> input, std::span<const u32> gains,
                 std::span<const u32> outputs, u32 memory, u32 zeroGain = kUnset,
                 u32 pointFrame = kUnset, u32 pointGain = kUnset) {
        if (input.size() > kCapacity || input.size() != gains.size() || input.size() != outputs.size())
            stop("C160 finite sample literals", 4);
        Slot& s = slot(which);
        const auto frames = static_cast<u32>(input.size());
        if (position != s.position) stop("C160 sequential position", 4);
        if (frames != 0) {
            for (u32 i = 0; i < kCapacity; ++i) {
                s.host.input().at(0, i) = value(i < frames ? input[i] : kPoison);
                s.host.output().at(0, i) = value(kPoison);
            }
        }
        Record r = begin(Kind::Process, which, frames, position);
        if (pointFrame != kUnset) push(r, which, pointFrame, pointGain);
        const auto result = s.host.process(frames, position);
        s.position += frames;
        r.meta[6] = 2; r.meta[7] = static_cast<u32>(result);
        r.meta[10] = frames == 0 ? 3u : 1u;
        if (frames == 0) { ++census[2]; census[13] += 2; }
        else { ++census[0]; census[1] += frames; ++census[13]; }
        finish(r);
        check(result == keel::processor::ProcessStatus::Continue && !s.model->failed, "actual process status");
        check(s.model->raw == 0 && s.model->eventCount == frames, "Native process result/count");
        check(s.model->callbackInputEqual == 0 && s.model->callbackOverlap == 0, "disjoint Host callback");
        check(s.model->state.values[4] == memory, "literal Native memory");
        if (frames == 0) {
            check(s.model->state.values[5] == zeroGain && s.model->syncWord == zeroGain &&
                  s.model->setStatus == 0 && s.model->adapterStatus == kUnset, "zero old Audio synchronization");
            check(equal(r.before[which], r.after[which]), "zero complete Native preservation");
            check(equal(r.hostBefore[which], r.hostAfter[which]), "zero complete Host preservation");
        } else {
            check(s.model->state.values[5] == gains.back() && s.model->adapterStatus == 0 &&
                  s.model->setStatus == kUnset, "positive Lane materializer");
        }
        for (u32 i = 0; i < core::kFrames; ++i) {
            check(s.model->laneWords[i] == (i < frames ? gains[i] : kPoison), "complete Lane/tail");
            if (frames != 0) {
                check(word(s.model->input.values[i]) == (i < frames ? input[i] : kPoison), "complete Native input/tail");
                check(word(s.model->output.values[i]) == (i < frames ? outputs[i] : kPoison), "literal Native output/tail");
                const auto& event = s.model->events.values[i];
                check(event.frame == (i < frames ? i : kPoison) &&
                      event.parameter == (i < frames ? 0u : kPoison) &&
                      word(event.value) == (i < frames ? gains[i] : kPoison), "complete Native event/tail");
            }
        }
        if (frames != 0) {
            for (u32 i = 0; i < kCapacity; ++i) {
                check(r.hostAfter[which].input[i] == (i < frames ? input[i] : kPoison), "Host input/tail");
                check(r.hostAfter[which].output[i] == (i < frames ? outputs[i] : kPoison), "Host output/tail");
            }
        }
    }

    void zero(u32 which, u32 position, u32 memory, u32 gain) {
        process(which, position, {}, {}, {}, memory, gain);
    }

    void flush(u32 which) {
        Record r = begin(Kind::Flush, which, 0, slot(which).position);
        {
            keel::rt::RealtimeScope scope(slot(which).host.threadContext());
            slot(which).host.instance().flush(slot(which).host.eventsIn(), slot(which).host.eventsOut());
        }
        ++census[3];
        finish(r);
        no_native(r);
        bool emptyInbox = true;
        for (u32 i = 0; i < 2; ++i) {
            const u32 valid = r.meta[80 + i * 4];
            const u32 inbox = r.meta[83 + i * 4];
            emptyInbox = emptyInbox && ((valid == 1 && inbox == 0) || (valid == 0 && inbox == kUnset));
        }
        check(emptyInbox, "empty-inbox explicit flush witness");
        for (u32 i = 0; i < 8; ++i) check(r.meta[80 + i] == r.meta[88 + i], "empty flush Audio unchanged");
    }

    void queue() {
        Record r = begin(Kind::Queue, 0, 0, 20);
        push(r, 0, 1, W(1.0f));
        r.meta[6] = 4; r.meta[7] = r.meta[29];
        finish(r);
        no_native(r);
        check(r.meta[29] == 1, "actual queued point accepted");
        check(r.meta[83] == 0 && r.meta[91] == 1, "retained inbox prequeue");
    }

    void release(u32 which) {
        Record r = begin(Kind::Release, which, 0, slot(which).position);
        {
            keel::base::LockGuard lock(slot(which).host.instance().controlMutex());
            slot(which).host.instance().deactivate();
            slot(which).model->release();
        }
        ++census[11]; ++census[13];
        r.meta[10] = 1;
        finish(r);
        check(slot(which).model->raw == 0 && !slot(which).model->prepared &&
              slot(which).model->state.values[0] == 0, "actual Native release");
    }

    void summary() {
        constexpr std::array<u32, 12> expected{13, 27, 3, 3, 1, 6, 4, 2, 5, 5, 2, 2};
        for (std::size_t i = 0; i < expected.size(); ++i) check(census[i] == expected[i], "finite actual operation census");
        check(records == 33 && census[12] == 106 && census[13] == 23 && census[14] == 7, "finite scopes/native/decode census");
        Record r = begin(Kind::Summary, 2);
        finish(r);
        check(records == kExpectedRecords && census[12] == 110, "complete streamed census");
    }

private:
    std::array<u32, 8> control(u32 which) {
        auto& s = slot(which);
        keel::base::LockGuard lock(s.host.instance().controlMutex());
        const auto& store = s.host.instance().values();
        return {1, word(store.get(s.model->gainIndex)), word(store.get(s.model->bypassIndex)),
                store.loadsPublished(), s.host.instance().engine(), static_cast<u32>(s.host.instance().lifecycle()),
                store.inBatch() ? 1u : 0u, store.gestureActive(s.model->gainIndex) ? 1u : 0u};
    }

    std::array<u32, 4> audio(u32 which) {
        auto& s = slot(which);
        if (!s.host.instance().isConfigured()) return {0, kUnset, kUnset, kUnset};
        keel::rt::RealtimeScope scope(s.host.threadContext());
        ++census[12];
        return {1, word(s.host.instance().pipeline().value(s.model->gainIndex)),
                s.host.instance().pipeline().loads(), s.host.instance().automation().size()};
    }

    Record begin(Kind kind, u32 target, u32 frames = 0, u32 position = 0) {
        if (records >= kMaxRecords) stop("C160 record bound", 4);
        Record r;
        r.meta[0] = static_cast<u32>(kind); r.meta[1] = records + 1; r.meta[2] = target;
        r.meta[3] = records + 1; r.meta[4] = frames; r.meta[5] = position;
        r.meta[7] = r.meta[8] = r.meta[9] = kUnset;
        for (u32 i = 15; i <= 26; ++i) r.meta[i] = kUnset;
        r.meta[30] = r.meta[31] = r.meta[37] = kUnset;
        r.meta[34] = kFingerprint; r.meta[35] = W(48000.0f); r.meta[36] = kCapacity;
        _mm_setcsr(0x1fbf);
        for (u32 i = 0; i < 2; ++i) {
            r.before[i] = slot(i).model->snapshot(); r.hostBefore[i] = slot(i).buffers();
            const auto c = control(i); const auto ainfo = audio(i);
            std::copy(c.begin(), c.end(), r.meta.begin() + 48 + i * 8);
            std::copy(ainfo.begin(), ainfo.end(), r.meta.begin() + 80 + i * 4);
        }
        r.meta[11] = _mm_getcsr();
        return r;
    }

    void finish(Record& r) {
        r.meta[12] = _mm_getcsr();
        for (u32 i = 0; i < 2; ++i) {
            auto& s = slot(i); const auto& m = *s.model;
            r.after[i] = m.snapshot(); r.hostAfter[i] = s.buffers(); r.lane[i] = m.laneWords;
            const auto c = control(i); const auto ainfo = audio(i);
            std::copy(c.begin(), c.end(), r.meta.begin() + 64 + i * 8);
            std::copy(ainfo.begin(), ainfo.end(), r.meta.begin() + 88 + i * 4);
            const std::array<u32, 24> observed{m.raw,m.adapterStatus,m.eventCount,m.calls,m.configures,m.resets,
                m.flushes,m.setStatus,m.mxBefore,m.mxAfter,m.syncWord,m.setMxBefore,m.setMxAfter,
                m.failed?1u:0u,m.prepared?1u:0u,m.callbackInputEqual,m.callbackOverlap,m.gainIndex,
                m.bypassIndex,m.capacity,0,0,0,0};
            std::copy(observed.begin(), observed.end(), r.meta.begin() + 96 + i * 24);
        }
        ++records; census[15] = records;
        std::copy(census.begin(), census.end(), r.meta.begin() + 144);
        r.meta[33] = failures;
        write_bytes(&r, sizeof(r));
        check(r.meta[11] == 0x1fbf && r.meta[12] == 0x1fbf, "saturated operation caller modes");
        for (u32 i = 0; i < 2; ++i) {
            const auto& m = *slot(i).model;
            check(m.state.left == core::kLeft && m.state.right == core::kRight &&
                  m.input.left == core::kLeft && m.input.right == core::kRight &&
                  m.output.left == core::kLeft && m.output.right == core::kRight &&
                  m.events.left == core::kLeft && m.events.right == core::kRight, "complete Native guards");
        }
        if (r.meta[2] < 2) {
            const u32 peer = 1u - r.meta[2];
            check(equal(r.before[peer], r.after[peer]), "complete peer Native preservation");
            check(equal(r.hostBefore[peer], r.hostAfter[peer]), "complete peer Host preservation");
            for (u32 i = 0; i < 8; ++i) check(r.meta[48 + peer*8+i] == r.meta[64 + peer*8+i], "peer Control preservation");
            for (u32 i = 0; i < 4; ++i) check(r.meta[80 + peer*4+i] == r.meta[88 + peer*4+i], "peer Audio preservation");
            const auto& m = *slot(r.meta[2]).model;
            if ((r.meta[10] & 1u) != 0) check(m.mxBefore == m.mxAfter && m.raw == 0, "current actual Native pair");
            if ((r.meta[10] & 2u) != 0) check(m.setMxBefore == m.setMxAfter && m.setStatus == 0, "current actual setter pair");
        }
    }

    void no_native(const Record& r) {
        check(r.meta[10] == 0, "no current Native observation");
        for (u32 i = 0; i < 2; ++i) {
            check(equal(r.before[i], r.after[i]), "NRT/flush complete Native preservation");
            check(equal(r.hostBefore[i], r.hostAfter[i]), "NRT/flush complete Host preservation");
        }
    }

    void push(Record& r, u32 which, u32 frame, u32 gain) {
        bool accepted = false;
        {
            keel::rt::RealtimeScope scope(slot(which).host.threadContext());
            accepted = slot(which).host.instance().automation().push({frame, slot(which).model->gainIndex,
                       value(gain), keel::params::PointKind::Value, {}});
        }
        ++census[8]; if (accepted) ++census[9];
        r.meta[28] = 1; r.meta[29] = accepted ? 1u : 0u; r.meta[30] = frame; r.meta[31] = gain;
    }

    static void message(Record& r, const char* text) {
        const std::size_t length = std::strlen(text);
        if (length >= r.message.size()) stop("C160 bounded static diagnostic", 4);
        std::copy_n(text, length, r.message.begin());
    }

    static void status_result(Record& r, keel::base::Status status) {
        r.meta[6] = 1; r.meta[7] = status.ok() ? 1u : 0u;
        r.meta[8] = static_cast<u32>(status.error().domain); r.meta[9] = status.error().code;
        if (!status.ok()) message(r, status.error().message);
    }

    keel::base::Result<keel::state::Tree> blob(Record& r, std::span<const std::byte> bytes, u32 id) {
        if (bytes.size() > kBlobBytes) stop("C160 canonical blob bound", 4);
        std::copy(bytes.begin(), bytes.end(), r.blob.begin());
        r.meta[13] = static_cast<u32>(bytes.size()); r.meta[14] = id;
        r.meta[27] = keel::state::binary::looksLikeBinary(bytes) ? 1u : 0u;
        ++census[14];
        auto decoded = keel::state::binary::decode(bytes);
        r.meta[15] = decoded.ok() ? 1u : 0u;
        r.meta[16] = static_cast<u32>(decoded.error().domain); r.meta[17] = decoded.error().code;
        if (decoded.ok()) {
            const auto& tree = decoded.value();
            const auto* params = tree.findChild("parameters");
            const auto* module = tree.findChild("musicalqcompiler.c158");
            r.meta[18] = tree.get<std::string>("format", "") == "keel-instance" ? 1u : 0u;
            r.meta[19] = static_cast<u32>(tree.get<std::int64_t>("formatVersion", -1));
            r.meta[20] = static_cast<u32>(tree.get<std::int64_t>("context", -1));
            r.meta[21] = module ? static_cast<u32>(module->get<std::int64_t>("version", -1)) : kUnset;
            r.meta[22] = params ? static_cast<u32>(params->size()) : kUnset;
            if (params) {
                const double gain = params->get<double>(core::kGain.view(), -1.0);
                const double bypass = params->get<double>(keel::params::kBypassId.view(), -1.0);
                r.meta[23] = gain >= 0.0 && gain <= 2.0 ? word(static_cast<float>(gain)) : kPoison;
                r.meta[24] = bypass >= 0.0 && bypass <= 1.0 ? word(static_cast<float>(bypass)) : kPoison;
            }
            r.meta[25] = static_cast<u32>(tree.size());
            r.meta[26] = module ? static_cast<u32>(module->size()) : kUnset;
        } else message(r, decoded.error().message);
        return decoded;
    }

    void save_file(const wchar_t* name, std::span<const std::byte> bytes) {
        if (bytes.size() > kBlobBytes) stop("C160 artifact byte bound", 4);
        const std::wstring path = output_ + L"\\" + name;
        const HANDLE file = CreateFileW(path.c_str(), GENERIC_WRITE, FILE_SHARE_READ, nullptr, CREATE_NEW,
                                        FILE_ATTRIBUTE_NORMAL, nullptr);
        if (file == INVALID_HANDLE_VALUE) stop("C160 exclusive canonical file", 4);
        DWORD written = 0;
        const bool ok = WriteFile(file, bytes.data(), static_cast<DWORD>(bytes.size()), &written, nullptr) != 0 &&
                        written == bytes.size() && FlushFileBuffers(file) != 0;
        const bool closed = CloseHandle(file) != 0;
        if (!ok || !closed) stop("C160 canonical file write", 4);
    }
    Slot a;
    Slot b;
    std::wstring output_;
    std::vector<std::byte> saved;
    std::vector<std::byte> truncated;
    std::vector<std::byte> future;
};

void run(Fixture& f) {
    constexpr std::array<u32, 1> one{W(1.0f)}, quarter{W(0.25f)};
    constexpr std::array<u32, 3> zeros{0,0,0}, ones3{W(1.0f),W(1.0f),W(1.0f)};
    f.configure(0);
    f.set(0, W(0.25f)); f.save(); f.set(0, W(1.0f));
    f.process(0,0,std::array{W(1.0f),0u,0u,W(0.875f)},std::array{W(1.0f),W(1.0f),W(1.0f),W(1.0f)},
              std::array{W(1.0f),W(1.0f),W(0.5f),W(1.125f)},W(1.0f));
    f.load(0,2,StateContext::Project,12); f.load(0,3,StateContext::Project,13);
    f.process(0,4,one,one,std::array{W(2.0f)},W(1.5f));
    f.process(0,5,zeros,ones3,std::array{W(1.5f),W(0.75f),W(0.375f)},W(3.0f/16.0f));
    f.load(0,1,StateContext::Project,0); f.zero(0,8,W(3.0f/16.0f),W(1.0f)); f.flush(0);
    f.configure(1); f.load(1,1,StateContext::Duplicate,0); f.zero(1,0,0x80000000u,W(0.5f)); f.flush(1);
    f.process(0,8,one,quarter,std::array{W(7.0f/16.0f)},W(11.0f/32.0f));
    f.process(1,0,one,quarter,quarter,W(0.25f));
    f.process(0,9,one,one,std::array{W(43.0f/32.0f)},W(75.0f/64.0f),kUnset,0,W(1.0f));
    f.process(0,10,std::array{0u,W(1.0f),0u},std::array{W(1.0f),W(0.5f),W(0.5f)},
              std::array{W(75.0f/64.0f),W(139.0f/128.0f),W(203.0f/256.0f)},W(203.0f/512.0f),kUnset,1,W(0.5f));
    f.process(1,1,one,one,std::array{W(1.25f)},W(1.125f),kUnset,0,W(1.0f));
    f.process(1,2,std::array{0u,W(1.0f),0u},std::array{W(1.0f),W(0.5f),W(0.5f)},
              std::array{W(1.125f),W(17.0f/16.0f),W(25.0f/32.0f)},W(25.0f/64.0f),kUnset,1,W(0.5f));
    f.load(0,1,StateContext::Project,0); f.zero(0,13,W(203.0f/512.0f),W(0.5f)); f.flush(0);
    f.process(0,13,ones3,std::array{W(0.5f),W(0.5f),W(0.5f)},
              std::array{W(459.0f/512.0f),W(1227.0f/1024.0f),W(2763.0f/2048.0f)},W(3787.0f/4096.0f));
    f.process(0,16,one,quarter,std::array{W(4811.0f/4096.0f)},W(5835.0f/8192.0f));
    f.process(0,17,zeros,std::array{W(0.25f),W(0.25f),W(0.25f)},
              std::array{W(5835.0f/8192.0f),W(5835.0f/16384.0f),W(5835.0f/32768.0f)},W(5835.0f/65536.0f));
    f.queue(); f.load(0,1,StateContext::Project,0);
    f.process(0,20,std::array{W(1.0f),W(1.0f)},std::array{W(0.25f),W(1.0f)},
              std::array{W(22219.0f/65536.0f),W(169675.0f/131072.0f)},W(300747.0f/262144.0f));
    f.release(0); f.release(1); f.summary();
}
}

int wmain(int argc, wchar_t** argv) {
    const u32 initial = _mm_getcsr();
    _mm_setcsr(0x1f80);
    std::array<unsigned char,32> expected{};
    std::uint64_t bytes = 0, fingerprint = 0;
    if (argc != 6 || !core::absolute_path(argv[1]) || !core::digest_words(argv[2],expected) ||
        !core::decimal(argv[3],bytes) || bytes != 5632 || !core::decimal(argv[4],fingerprint) ||
        fingerprint != kFingerprint || !core::absolute_path(argv[5]))
        stop("C160 arguments ABSOLUTE_DLL SHA256 BYTES FINGERPRINT FRESH_OUTPUT",2);
    core::HeldModule module;
    module.open(argv[1],expected,bytes);
    _mm_setcsr(0x1f80);
    preflight(module.api,kFingerprint,bytes);
    const std::wstring output = argv[5];
    const auto separator = output.find_last_of(L'\\');
    if (separator == std::wstring::npos || separator <= 2 ||
        !core::ordinary_components(output.substr(0,separator).c_str()))
        stop("C160 ordinary existing output parent",2);
    if (GetFileAttributesW(output.c_str()) != INVALID_FILE_ATTRIBUTES ||
        (GetLastError() != ERROR_FILE_NOT_FOUND && GetLastError() != ERROR_PATH_NOT_FOUND) ||
        !CreateDirectoryW(output.c_str(),nullptr))
        stop("C160 fresh exclusive output root",2);
    {
        keel::base::NonRealtime nrt;
        Fixture fixture(nrt,module.api,output.c_str());
        run(fixture);
    }
    module.close();
    _mm_setcsr(initial);
    return failures == 0 ? 0 : 1;
}

