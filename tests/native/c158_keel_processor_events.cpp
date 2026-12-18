#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <bcrypt.h>

#include "c157_keel_lane_events.hpp"

#include <keel/base/result.hpp>
#include <keel/base/roles.hpp>
#include <keel/processor/instance.hpp>
#include <keel/processor/model.hpp>
#include <keel/processor/spec.hpp>
#include <keel/processor/testing/host.hpp>
#include <keel/rt/scope.hpp>

#include <array>
#include <bit>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cwchar>
#include <limits>
#include <memory>
#include <span>
#include <type_traits>
#include <vector>
#include <xmmintrin.h>

static_assert(KEEL_GUARDED == 1 && KEEL_CHECKS_ENABLED == 1);
static_assert(sizeof(void*) == 8 && sizeof(wchar_t) == 2);

namespace {

using keel::processor::ProcessStatus;
using musicalqcompiler::keel_bridge::Event;
using musicalqcompiler::keel_bridge::materialize;
using AdapterStatus = musicalqcompiler::keel_bridge::Status;
constexpr std::uint32_t kFrames = 512;
constexpr std::uint32_t kLeft = 0x13579bdf;
constexpr std::uint32_t kRight = 0x2468ace0;
constexpr std::uint32_t kPoison = 0x7fc0a5a5;
constexpr std::uint32_t kUnset = 0xffffffff;
constexpr std::uint32_t kMaxRecords = 64;
constexpr keel::params::Id kGain = keel::params::Id::of("musicalqcompiler.c158.gain");
std::uint32_t checks = 0;
std::uint32_t failures = 0;
std::uint32_t records = 0;

std::uint32_t word(float value) noexcept { return std::bit_cast<std::uint32_t>(value); }
float value(std::uint32_t bits) noexcept { return std::bit_cast<float>(bits); }

void check(bool ok, const char* label) {
    ++checks;
    if (!ok) {
        ++failures;
        if (failures <= 64) {
            std::fprintf(stderr, "C158 failure %s check=%u\n", label, checks);
        }
    }
}

[[noreturn]] void stop(const char* label, int code) {
    std::fprintf(stderr, "C158 refusal %s\n", label);
    std::fflush(stderr);
    ExitProcess(static_cast<UINT>(code));
}

void write_bytes(const void* buffer, std::size_t bytes) {
    const auto* at = static_cast<const unsigned char*>(buffer);
    HANDLE output = GetStdHandle(STD_OUTPUT_HANDLE);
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

bool absolute_path(const wchar_t* path) {
    if (path == nullptr || std::wcslen(path) < 4 || std::wcslen(path) >= 32760) {
        return false;
    }
    if (!((path[0] >= L'A' && path[0] <= L'Z') || (path[0] >= L'a' && path[0] <= L'z')) ||
        path[1] != L':' || path[2] != L'\\') {
        return false;
    }
    std::size_t start = 3;
    for (std::size_t i = start;; ++i) {
        const wchar_t ch = path[i];
        if (ch == L'/' || ch == L':' || ch == L'"' || ch == L'<' || ch == L'>' || ch == L'|' ||
            ch == L'?' || ch == L'*' || (ch != 0 && ch < 32)) {
            return false;
        }
        if (ch == L'\\' || ch == 0) {
            const std::size_t length = i - start;
            if (length == 0 || path[i - 1] == L'.' || path[i - 1] == L' ' ||
                (length == 1 && path[start] == L'.') ||
                (length == 2 && path[start] == L'.' && path[start + 1] == L'.')) {
                return false;
            }
            if (ch == 0) {
                return true;
            }
            start = i + 1;
        }
    }
}

bool ordinary_components(const wchar_t* path) {
    std::array<wchar_t, 32768> prefix{};
    const std::size_t length = std::wcslen(path);
    for (std::size_t i = 0; i <= length; ++i) {
        prefix[i] = path[i];
        if (i > 2 && (path[i] == L'\\' || path[i] == 0)) {
            prefix[i] = 0;
            const DWORD attributes = GetFileAttributesW(prefix.data());
            if (attributes == INVALID_FILE_ATTRIBUTES || (attributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0) {
                return false;
            }
            prefix[i] = path[i];
        }
    }
    return true;
}

bool decimal(const wchar_t* text, std::uint64_t& result) {
    result = 0;
    if (text == nullptr || *text == 0) {
        return false;
    }
    for (std::size_t i = 0; text[i] != 0; ++i) {
        if (text[i] < L'0' || text[i] > L'9') {
            return false;
        }
        const auto digit = static_cast<std::uint64_t>(text[i] - L'0');
        if (result > (std::numeric_limits<std::uint64_t>::max() - digit) / 10) {
            return false;
        }
        result = result * 10 + digit;
    }
    return true;
}

bool digest_words(const wchar_t* text, std::array<unsigned char, 32>& digest) {
    if (text == nullptr || std::wcslen(text) != 64) {
        return false;
    }
    for (std::size_t i = 0; i < 64; ++i) {
        const wchar_t ch = text[i];
        unsigned char digit = 0;
        if (ch >= L'0' && ch <= L'9') {
            digit = static_cast<unsigned char>(ch - L'0');
        } else if (ch >= L'a' && ch <= L'f') {
            digit = static_cast<unsigned char>(ch - L'a' + 10);
        } else {
            return false;
        }
        digest[i / 2] = static_cast<unsigned char>((digest[i / 2] << 4) | digit);
    }
    return true;
}

using Query = std::uint32_t (*)(void*, std::uint32_t) noexcept;
using Prepare = std::uint32_t (*)(void*, std::uint32_t, float, std::uint32_t) noexcept;
using Lifecycle = std::uint32_t (*)(void*) noexcept;
using SetParam = std::uint32_t (*)(void*, std::uint32_t, float) noexcept;
using Process = std::uint32_t (*)(void*, const void*, void*, std::uint32_t) noexcept;
using ProcessEvents = std::uint32_t (*)(void*, const void*, void*, std::uint32_t, const void*, std::uint32_t) noexcept;

struct Api {
    Query query{};
    Prepare prepare{};
    Lifecycle reset{};
    Lifecycle release{};
    SetParam set{};
    Process process{};
    Query queryEvents{};
    ProcessEvents processEvents{};
};

class HeldModule {
public:
    void open(const wchar_t* path, const std::array<unsigned char, 32>& expected, std::uint64_t bytes) {
        if (!absolute_path(path) || !ordinary_components(path)) {
            stop("ordinary absolute image path", 3);
        }
        file_ = CreateFileW(path, GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING,
                            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT, nullptr);
        if (file_ == INVALID_HANDLE_VALUE) {
            stop("image read hold", 3);
        }
        BY_HANDLE_FILE_INFORMATION info{};
        LARGE_INTEGER size{};
        std::array<wchar_t, 32768> finalPath{};
        const DWORD finalLength = GetFinalPathNameByHandleW(file_, finalPath.data(),
            static_cast<DWORD>(finalPath.size()), FILE_NAME_NORMALIZED | VOLUME_NAME_DOS);
        if (!GetFileInformationByHandle(file_, &info) || !GetFileSizeEx(file_, &size) ||
            (info.dwFileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_REPARSE_POINT)) != 0 ||
            info.nNumberOfLinks != 1 || size.QuadPart <= 0 || static_cast<std::uint64_t>(size.QuadPart) != bytes ||
            finalLength == 0 || finalLength >= finalPath.size() ||
            std::wcsncmp(finalPath.data(), L"\\\\?\\", 4) != 0 || std::wcscmp(finalPath.data() + 4, path) != 0) {
            stop("held image identity", 3);
        }
        BCRYPT_ALG_HANDLE algorithm = nullptr;
        BCRYPT_HASH_HANDLE hash = nullptr;
        DWORD objectBytes = 0;
        DWORD returned = 0;
        if (BCryptOpenAlgorithmProvider(&algorithm, BCRYPT_SHA256_ALGORITHM, nullptr, 0) < 0 ||
            BCryptGetProperty(algorithm, BCRYPT_OBJECT_LENGTH, reinterpret_cast<PUCHAR>(&objectBytes),
                              sizeof(objectBytes), &returned, 0) < 0 || returned != sizeof(objectBytes) ||
            objectBytes == 0) {
            stop("SHA256 provider", 3);
        }
        std::vector<unsigned char> object(objectBytes);
        if (BCryptCreateHash(algorithm, &hash, object.data(), objectBytes, nullptr, 0, 0) < 0) {
            stop("SHA256 creation", 3);
        }
        std::array<unsigned char, 65536> chunk{};
        std::uint64_t seen = 0;
        for (;;) {
            DWORD got = 0;
            if (!ReadFile(file_, chunk.data(), static_cast<DWORD>(chunk.size()), &got, nullptr)) {
                stop("held image read", 3);
            }
            if (got == 0) {
                break;
            }
            if (BCryptHashData(hash, chunk.data(), got, 0) < 0 || seen > bytes || got > bytes - seen) {
                stop("held image hash", 3);
            }
            seen += got;
        }
        std::array<unsigned char, 32> actual{};
        const bool hashed = BCryptFinishHash(hash, actual.data(), static_cast<ULONG>(actual.size()), 0) >= 0;
        const bool destroyed = BCryptDestroyHash(hash) >= 0;
        const bool closed = BCryptCloseAlgorithmProvider(algorithm, 0) >= 0;
        if (!hashed || !destroyed || !closed || seen != bytes || actual != expected) {
            stop("image SHA256 mismatch before load", 3);
        }
        module_ = LoadLibraryExW(path, nullptr, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
        std::array<wchar_t, 32768> loaded{};
        const DWORD loadedLength = module_ == nullptr ? 0 :
            GetModuleFileNameW(module_, loaded.data(), static_cast<DWORD>(loaded.size()));
        if (module_ == nullptr || loadedLength == 0 || loadedLength >= loaded.size() ||
            std::wcscmp(loaded.data(), path) != 0) {
            stop("loaded image exact path", 3);
        }
        api.query = owned<Query>("aud_query");
        api.prepare = owned<Prepare>("aud_prepare");
        api.reset = owned<Lifecycle>("aud_reset");
        api.release = owned<Lifecycle>("aud_release");
        api.set = owned<SetParam>("aud_set_param");
        api.process = owned<Process>("aud_process");
        api.queryEvents = owned<Query>("aud_query_events");
        api.processEvents = owned<ProcessEvents>("aud_process_events");
        if (GetProcAddress(module_, "aud_completion_info_v1") != nullptr ||
            GetProcAddress(module_, "aud_completion_read_v1") != nullptr) {
            stop("ordinary event export profile", 3);
        }
    }

    void close() {
        if (module_ == nullptr || !FreeLibrary(module_)) {
            stop("module unload", 3);
        }
        module_ = nullptr;
        if (file_ == INVALID_HANDLE_VALUE || !CloseHandle(file_)) {
            stop("continuous image hold close", 3);
        }
        file_ = INVALID_HANDLE_VALUE;
    }

    Api api{};

private:
    template <class T>
    T owned(const char* name) {
        const FARPROC address = GetProcAddress(module_, name);
        HMODULE owner = nullptr;
        if (address == nullptr || !GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
            GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, std::bit_cast<LPCWSTR>(address), &owner) || owner != module_) {
            stop("export owner", 3);
        }
        return std::bit_cast<T>(address);
    }

    HANDLE file_ = INVALID_HANDLE_VALUE;
    HMODULE module_ = nullptr;
};

struct StateBuffer {
    std::uint32_t left = kLeft;
    std::array<std::uint32_t, 6> values{};
    std::uint32_t right = kRight;
};
struct AudioBuffer {
    std::uint32_t left = kLeft;
    std::array<float, kFrames> values{};
    std::uint32_t right = kRight;
};
struct EventBuffer {
    std::uint32_t left = kLeft;
    std::array<Event, kFrames> values{};
    std::uint32_t right = kRight;
};
struct Snapshot {
    std::array<std::uint32_t, 8> state{};
    std::array<std::uint32_t, 514> input{};
    std::array<std::uint32_t, 514> output{};
    std::array<std::uint32_t, 1538> events{};
};
struct Record {
    std::array<std::uint32_t, 32> meta{};
    std::array<std::uint32_t, kFrames> lane{};
    Snapshot before{};
    Snapshot after{};
    std::array<std::uint32_t, kFrames> hostInput{};
    std::array<std::uint32_t, kFrames> hostOutput{};
};
static_assert(sizeof(StateBuffer) == 32 && sizeof(AudioBuffer) == 2056 && sizeof(EventBuffer) == 6152);
static_assert(sizeof(Snapshot) == 2574 * 4 && sizeof(Record) == 6716 * 4);
static_assert(std::is_trivially_copyable_v<Record> && alignof(Record) == 4);
static_assert(kMaxRecords * sizeof(Record) + 64 * 4 + 8192 < 2 * 1024 * 1024);

void preflight(const Api& api, std::uint32_t fingerprint, std::uint64_t imageBytes) {
    std::array<std::uint32_t, 14> ordinary{};
    std::array<std::uint32_t, 7> events{};
    ordinary.fill(kPoison);
    events.fill(kPoison);
    ordinary.front() = events.front() = kLeft;
    ordinary.back() = events.back() = kRight;
    std::array<std::uint32_t, 64> header{};
    header[0] = 0x38353143;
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

class Model final : public keel::processor::ModelBase {
public:
    Model(const Api& api, std::uint32_t fingerprint) : api_(api), fingerprint_(fingerprint) {
        poison();
    }

    static const keel::processor::Spec& spec() {
        static const keel::params::Table table = [] {
            keel::params::Table::Builder builder;
            builder.add({.id = kGain, .name = "Gain", .shortName = "Gain", .unit = "",
                .mapping = keel::params::Mapping::linear(0.0f, 2.0f), .defaultPlain = 0.5f,
                .smoothing = {keel::params::Smoothing::None, 0.0f}, .flags = keel::params::Automatable});
            return builder.build();
        }();
        static constexpr std::array layouts{keel::audio::ChannelLayout::mono()};
        static const std::array buses{
            keel::processor::BusSpec{"Input", keel::processor::BusDirection::Input,
                keel::processor::BusKind::Main, layouts, false, keel::processor::BusSpec::kNoPair},
            keel::processor::BusSpec{"Output", keel::processor::BusDirection::Output,
                keel::processor::BusKind::Main, layouts, false, 0}};
        static const keel::processor::Spec result = [] {
            keel::processor::Spec result{};
            result.id = "com.musicalqcompiler.c158";
            result.name = "C158 CooperationEffect";
            result.vendor = "MusicalQCompiler";
            result.version = {0, 1, 0};
            result.categories = keel::processor::CategoryAudioEffect;
            result.buses = buses;
            result.parameters = &table;
            result.stateSchema = {"musicalqcompiler.c158", 1};
            result.controlInterval = 4;
            return result;
        }();
        return result;
    }

    keel::base::Status configure(const keel::processor::Configure& configure) {
        ++configures;
        if (configure.nrt == nullptr || configure.sampleFormat != keel::audio::SampleFormat::Float32 ||
            configure.maxFrames == 0 || configure.maxFrames > kFrames || configure.buses.size() != 2 ||
            configure.buses[0].layout != keel::audio::ChannelLayout::mono() ||
            configure.buses[1].layout != keel::audio::ChannelLayout::mono() ||
            !configure.buses[0].active || !configure.buses[1].active || gainIndex == kUnset ||
            (configure.sampleRate != 48000.0 && configure.sampleRate != 96000.0)) {
            return keel::base::baseError(keel::base::BaseError::Unsupported, "C158 finite configure profile");
        }
        capacity = configure.maxFrames;
        poison();
        mxBefore = _mm_getcsr();
        raw = api_.prepare(state.values.data(), 24, static_cast<float>(configure.sampleRate), capacity);
        mxAfter = _mm_getcsr();
        prepared = raw == 0;
        failed = !prepared || mxBefore != mxAfter || state.values[0] != 1096107009 ||
            state.values[1] != capacity || state.values[2] != word(static_cast<float>(configure.sampleRate)) ||
            state.values[3] != fingerprint_ || state.values[4] != 0x80000000 || state.values[5] != word(0.5f);
        if (failed) {
            return keel::base::baseError(keel::base::BaseError::Corrupt, "C158 native prepare contract");
        }
        return keel::base::Status::success();
    }

    void reset() noexcept {
        ++resets;
        mxBefore = _mm_getcsr();
        raw = api_.reset(state.values.data());
        mxAfter = _mm_getcsr();
        failed = failed || raw != 0 || mxBefore != mxAfter;
    }

    void flush(const keel::events::Stream& inputEvents, keel::events::Stream& outputEvents) noexcept {
        static_cast<void>(inputEvents);
        static_cast<void>(outputEvents);
        ++flushes;
        raw = kUnset;
        mxBefore = mxAfter = _mm_getcsr();
    }

    ProcessStatus process(keel::processor::Block& block) noexcept {
        ++calls;
        raw = kUnset;
        setStatus = kUnset;
        setMxBefore = setMxAfter = 0;
        adapterStatus = kUnset;
        eventCount = 0;
        syncWord = kPoison;
        laneWords.fill(kPoison);
        if (failed || !prepared || block.params == nullptr || block.frames > capacity ||
            block.params->frames() != block.frames || block.inputs.size() != 1 || block.outputs.size() != 1 ||
            block.inputs[0].audio.numChannels() != 1 || block.outputs[0].audio.numChannels() != 1 ||
            block.inputs[0].audio.numFrames() != block.frames || block.outputs[0].audio.numFrames() != block.frames) {
            failed = true;
            silence(block);
            return ProcessStatus::Error;
        }
        if (block.frames == 0) {
            syncWord = word(block.params->value(gainIndex));
            setMxBefore = _mm_getcsr();
            setStatus = api_.set(state.values.data(), 0, value(syncWord));
            setMxAfter = _mm_getcsr();
            if (setStatus != 0 || setMxBefore != setMxAfter) {
                failed = true;
                return ProcessStatus::Error;
            }
        } else {
            reset_io();
            for (std::uint32_t frame = 0; frame < block.frames; ++frame) {
                input.values[frame] = block.inputs[0].audio.at(0, frame);
            }
            const keel::params::Lane lane = block.lane(gainIndex);
            const auto converted = materialize(lane, block.frames, events.values);
            adapterStatus = static_cast<std::uint32_t>(converted.status);
            eventCount = converted.count;
            if (converted.status != AdapterStatus::Ok) {
                failed = true;
                silence(block);
                return ProcessStatus::Error;
            }
            for (std::uint32_t frame = 0; frame < block.frames; ++frame) {
                laneWords[frame] = word(lane.at(frame));
            }
        }
        mxBefore = _mm_getcsr();
        raw = api_.processEvents(state.values.data(), block.frames == 0 ? nullptr : input.values.data(),
                                block.frames == 0 ? nullptr : output.values.data(), block.frames,
                                block.frames == 0 ? nullptr : events.values.data(), eventCount);
        mxAfter = _mm_getcsr();
        if (raw != 0 || mxBefore != mxAfter) {
            failed = true;
            silence(block);
            return ProcessStatus::Error;
        }
        for (std::uint32_t frame = 0; frame < block.frames; ++frame) {
            block.outputs[0].audio.at(0, frame) = output.values[frame];
        }
        return ProcessStatus::Continue;
    }

    void release() {
        if (!prepared) {
            stop("release without prepare", 4);
        }
        mxBefore = _mm_getcsr();
        raw = api_.release(state.values.data());
        mxAfter = _mm_getcsr();
        prepared = false;
        failed = failed || raw != 0 || mxBefore != mxAfter;
    }

    Snapshot snapshot() const noexcept {
        return {std::bit_cast<std::array<std::uint32_t, 8>>(state),
                std::bit_cast<std::array<std::uint32_t, 514>>(input),
                std::bit_cast<std::array<std::uint32_t, 514>>(output),
                std::bit_cast<std::array<std::uint32_t, 1538>>(events)};
    }

    StateBuffer state{};
    AudioBuffer input{};
    AudioBuffer output{};
    EventBuffer events{};
    std::array<std::uint32_t, kFrames> laneWords{};
    std::uint32_t gainIndex = kUnset;
    std::uint32_t bypassIndex = kUnset;
    std::uint32_t capacity = 0;
    std::uint32_t calls = 0;
    std::uint32_t configures = 0;
    std::uint32_t resets = 0;
    std::uint32_t flushes = 0;
    std::uint32_t raw = kUnset;
    std::uint32_t setStatus = kUnset;
    std::uint32_t setMxBefore = 0;
    std::uint32_t setMxAfter = 0;
    std::uint32_t adapterStatus = kUnset;
    std::uint32_t eventCount = 0;
    std::uint32_t mxBefore = 0;
    std::uint32_t mxAfter = 0;
    std::uint32_t syncWord = kPoison;
    bool failed = false;
    bool prepared = false;

private:
    void reset_io() noexcept {
        input.values.fill(value(kPoison));
        output.values.fill(value(kPoison));
        events.values.fill(Event{kPoison, kPoison, value(kPoison)});
    }

    void poison() noexcept {
        state.values.fill(kPoison);
        reset_io();
        laneWords.fill(kPoison);
    }

    static void silence(keel::processor::Block& block) noexcept {
        for (auto& bus : block.outputs) {
            for (std::uint32_t channel = 0; channel < bus.audio.numChannels(); ++channel) {
                for (std::uint32_t frame = 0; frame < bus.audio.numFrames(); ++frame) {
                    bus.audio.at(channel, frame) = 0.0f;
                }
            }
        }
    }

    const Api& api_;
    std::uint32_t fingerprint_;
};
static_assert(keel::processor::Model<Model>);

constexpr std::array<float, 16> kInput{1.0f, 0.5f, -1.0f, 2.0f, 0.0f, -0.5f, 1.0f, -2.0f,
    0.25f, 1.0f, 0.0f, -1.0f, 2.0f, -0.25f, 0.5f, 0.0f};
constexpr std::array<float, 16> kGainTrace{0.5f, 0.5f, 1.0f, 1.0f, 1.0f, 0.25f, 0.25f, 0.25f,
    0.0f, 0.0f, 2.0f, 2.0f, 0.5f, 0.5f, 0.5f, 1.0f};
constexpr std::array<float, 16> kOutput{0.5f, 0.75f, -0.5f, 1.25f, 1.625f, 0.6875f, 0.53125f, -0.109375f,
    -0.3046875f, -0.15234375f, -0.076171875f, -2.0380859375f, -1.01904296875f,
    -0.134521484375f, 0.1202392578125f, 0.18511962890625f};
constexpr std::array<float, 16> kMemory{0.5f, 0.5f, -0.75f, 1.625f, 0.8125f, 0.28125f, 0.390625f,
    -0.3046875f, -0.15234375f, -0.076171875f, -0.0380859375f, -2.01904296875f,
    -0.009521484375f, -0.1297607421875f, 0.18511962890625f, 0.092559814453125f};
struct Point {
    std::uint32_t frame;
    float gain;
};
constexpr std::array<Point, 8> kPoints{{{0, 0.5f}, {2, 0.25f}, {2, 1.0f}, {5, 0.25f},
    {8, 0.0f}, {10, 2.0f}, {12, 0.5f}, {15, 1.0f}}};

class Harness {
public:
    Harness(const keel::base::NonRealtime& nrt, const Api& api, std::uint32_t fingerprint, std::uint32_t slot)
        : host(nrt, keel::processor::Instance::create<Model>(nrt, keel::processor::nullHostLink(), api, fingerprint)),
          slot_(slot), fingerprint_(fingerprint) {
        model = host.instance().modelAs<Model>();
        if (model == nullptr) {
            stop("real Instance model type", 4);
        }
        const auto gain = host.instance().parameters().indexOf(kGain);
        if (!gain.has_value()) {
            stop("augmented stable gain Id", 4);
        }
        model->gainIndex = *gain;
        model->bypassIndex = host.instance().bypassParameter();
        check(host.instance().parameters().size() == 2 && model->gainIndex != model->bypassIndex, "augmented table");
    }

    void configure(std::uint32_t scenario, double rate = 48000.0, std::uint32_t capacity = kFrames,
                   bool reactivate = false) {
        const Snapshot before = model->snapshot();
        const std::uint32_t previous = model->calls;
        const std::uint32_t mx = _mm_getcsr();
        const auto status = reactivate ? host.reactivate(rate, capacity, keel::audio::ChannelLayout::mono()) :
            host.configure(rate, capacity, keel::audio::ChannelLayout::mono());
        const std::uint32_t afterMx = _mm_getcsr();
        emit(2, scenario, 0, 0, before, previous, status.ok() ? 0u : status.error().code, mx, afterMx);
        check(status.ok(), "real Host configure/reactivate");
        check(model->mxBefore == model->mxAfter && !model->failed, "configure native MXCSR/result");
        check(model->state.values[3] == fingerprint_ && model->state.values[4] == 0x80000000, "prepare/reset identity memory");
        check(model->state.values[5] == word(0.5f) || reactivate, "prepare defaults");
    }

    void queue(std::uint32_t frame, float gain) {
        if (queuedAttempts >= 32) {
            stop("finite queued response capacity", 4);
        }
        const bool accepted = host.instance().automation().push({frame, model->gainIndex, gain,
            keel::params::PointKind::Value, {}});
        if (accepted) {
            queuedAccepted |= std::uint32_t{1} << queuedAttempts;
        }
        ++queuedAttempts;
    }

    void process(std::uint32_t scenario, std::uint32_t frames, std::int64_t position,
                 std::span<const float> inputValues, std::span<const float> expectedGains,
                 std::span<const float> expectedOutput, float expectedMemory, float expectedGain,
                 bool active = true) {
        if (frames > host.maxFrames() || inputValues.size() != frames || expectedGains.size() != frames ||
            expectedOutput.size() != frames) {
            stop("finite host fixture geometry", 4);
        }
        auto in = host.input();
        auto out = host.output();
        for (std::uint32_t frame = 0; frame < host.maxFrames(); ++frame) {
            in.at(0, frame) = frame < frames ? inputValues[frame] : value(kPoison);
            out.at(0, frame) = value(kPoison);
        }
        const Snapshot before = model->snapshot();
        const std::uint32_t previous = model->calls;
        const std::uint32_t saved = _mm_getcsr();
        _mm_setcsr(0x1fbf);
        const std::uint32_t mx = _mm_getcsr();
        const ProcessStatus status = host.process(frames, position);
        const std::uint32_t afterMx = _mm_getcsr();
        _mm_setcsr(saved);
        emit(active ? 1u : 5u, scenario, frames, position, before, previous,
             static_cast<std::uint32_t>(status), mx, afterMx);
        check(mx == 0x1fbf && mx == afterMx, "finite masked all-sticky Host MXCSR");
        check(status == (active ? ProcessStatus::Continue : ProcessStatus::Error), "real Instance status");
        check(model->calls == previous + (active ? 1u : 0u), "actual Model dispatch count");
        if (!active) {
            check(model->snapshot().state == before.state, "inactive native state untouched");
        } else {
            check(model->raw == 0 && model->mxBefore == model->mxAfter && !model->failed, "raw native callback result");
            check(model->eventCount == frames, "exact materialization count");
            check(model->state.values[4] == word(expectedMemory), "literal deferred memory");
            check(model->state.values[5] == word(expectedGain), "literal carried native parameter");
            if (frames == 0) {
                check(model->setStatus == 0 && model->setMxBefore == model->setMxAfter &&
                      model->syncWord == word(expectedGain) && model->adapterStatus == kUnset,
                      "zero scalar sync without Lane");
                const Snapshot after = model->snapshot();
                check(after.input == before.input && after.output == before.output && after.events == before.events,
                      "zero callee leaves all signal buffers untouched");
            } else {
                check(model->adapterStatus == 0 && model->setStatus == kUnset, "positive Lane adapter route");
            }
        }
        for (std::uint32_t frame = 0; frame < host.maxFrames(); ++frame) {
            check(word(in.at(0, frame)) == (frame < frames ? word(inputValues[frame]) : kPoison), "host input immutability");
            check(word(out.at(0, frame)) == (frame < frames ? word(expectedOutput[frame]) : kPoison), "host literal output/tail");
        }
        if (active) {
            for (std::uint32_t frame = 0; frame < kFrames; ++frame) {
                check(model->laneWords[frame] == (frame < frames ? word(expectedGains[frame]) : kPoison), "literal Lane words/tail");
                const std::uint32_t expectedNativeOutput = frames == 0 ? before.output[frame + 1] :
                    (frame < frames ? word(expectedOutput[frame]) : kPoison);
                check(word(model->output.values[frame]) == expectedNativeOutput,
                      "native literal output/tail");
                const Event& event = model->events.values[frame];
                const std::uint32_t expectedFrame = frames == 0 ? before.events[1 + frame * 3] :
                    (frame < frames ? frame : kPoison);
                const std::uint32_t expectedParameter = frames == 0 ? before.events[2 + frame * 3] :
                    (frame < frames ? 0u : kPoison);
                const std::uint32_t expectedValue = frames == 0 ? before.events[3 + frame * 3] :
                    (frame < frames ? word(expectedGains[frame]) : kPoison);
                check(event.frame == expectedFrame && event.parameter == expectedParameter && word(event.value) == expectedValue,
                      "complete event record/tail");
            }
        }
        guards();
    }

    void flush(std::uint32_t scenario) {
        const Snapshot before = model->snapshot();
        const std::uint32_t previous = model->calls;
        const std::uint32_t mx = _mm_getcsr();
        host.instance().flush(host.eventsIn(), host.eventsOut());
        emit(4, scenario, 0, 0, before, previous, 0, mx, _mm_getcsr());
        const Snapshot after = model->snapshot();
        check(before.state == after.state && before.input == after.input && before.output == after.output &&
            before.events == after.events && previous == model->calls, "explicit flush defers native sync");
        guards();
    }

    void reset(std::uint32_t scenario) {
        const Snapshot before = model->snapshot();
        const std::uint32_t previous = model->calls;
        const std::uint32_t mx = _mm_getcsr();
        {
            keel::rt::RealtimeScope scope(host.threadContext());
            host.instance().reset();
        }
        emit(3, scenario, 0, 0, before, previous, 0, mx, _mm_getcsr());
        check(model->state.values[4] == 0x80000000 && model->state.values[5] == before.state[6],
              "reset clears signal preserves parameter");
        check(model->raw == 0 && model->mxBefore == model->mxAfter && !model->failed, "reset raw result");
        guards();
    }

    void close(std::uint32_t scenario) {
        host.instance().deactivate();
        const Snapshot before = model->snapshot();
        const std::uint32_t previous = model->calls;
        const std::uint32_t mx = _mm_getcsr();
        model->release();
        emit(6, scenario, 0, 0, before, previous, 0, mx, _mm_getcsr());
        check(model->raw == 0 && model->mxBefore == model->mxAfter && !model->failed, "release raw result");
        guards();
    }

    keel::processor::testing::Host host;
    Model* model = nullptr;

private:
    void guards() const {
        check(model->state.left == kLeft && model->state.right == kRight, "state guards");
        check(model->input.left == kLeft && model->input.right == kRight, "input guards");
        check(model->output.left == kLeft && model->output.right == kRight, "output guards");
        check(model->events.left == kLeft && model->events.right == kRight, "event guards");
    }

    void emit(std::uint32_t kind, std::uint32_t scenario, std::uint32_t frames, std::int64_t position,
              const Snapshot& before, std::uint32_t previous, std::uint32_t status,
              std::uint32_t callerBefore, std::uint32_t callerAfter) {
        if (records >= kMaxRecords - 1) {
            stop("finite raw record capacity", 4);
        }
        Record record{};
        const std::uint64_t unsignedPosition = static_cast<std::uint64_t>(position);
        record.meta = {kind, records + 1, slot_, scenario, frames, static_cast<std::uint32_t>(unsignedPosition),
            static_cast<std::uint32_t>(unsignedPosition >> 32), status, model->raw, model->adapterStatus,
            model->eventCount, previous, model->calls, model->configures, model->resets, model->flushes,
            model->setStatus, callerBefore, callerAfter, model->mxBefore, model->mxAfter, model->syncWord,
            model->gainIndex, model->bypassIndex, model->capacity, fingerprint_, model->setMxBefore, model->setMxAfter,
            model->failed ? 1u : 0u, model->prepared ? 1u : 0u, queuedAttempts, queuedAccepted};
        record.lane = model->laneWords;
        record.before = before;
        record.after = model->snapshot();
        record.hostInput.fill(kPoison);
        record.hostOutput.fill(kPoison);
        if (host.maxFrames() != 0) {
            auto in = host.input();
            auto out = host.output();
            for (std::uint32_t frame = 0; frame < host.maxFrames(); ++frame) {
                record.hostInput[frame] = word(in.at(0, frame));
                record.hostOutput[frame] = word(out.at(0, frame));
            }
        }
        ++records;
        write_bytes(&record, sizeof(record));
        for (std::uint32_t attempt = 0; attempt < queuedAttempts; ++attempt) {
            check((queuedAccepted & (std::uint32_t{1} << attempt)) != 0, "checked real automation push");
        }
        queuedAttempts = queuedAccepted = 0;
    }

    std::uint32_t slot_;
    std::uint32_t fingerprint_;
    std::uint32_t queuedAttempts = 0;
    std::uint32_t queuedAccepted = 0;
};

void trace(const keel::base::NonRealtime& nrt, const Api& api, std::uint32_t fingerprint,
           std::uint32_t scenario, std::span<const std::uint32_t> partitions) {
    Harness test(nrt, api, fingerprint, scenario);
    test.configure(scenario);
    std::uint32_t start = 0;
    for (const std::uint32_t frames : partitions) {
        for (const Point& point : kPoints) {
            if (point.frame >= start && point.frame < start + frames) {
                test.queue(point.frame - start, point.gain);
            }
        }
        test.process(scenario, frames, start, std::span(kInput).subspan(start, frames),
            std::span(kGainTrace).subspan(start, frames), std::span(kOutput).subspan(start, frames),
            kMemory[start + frames - 1], kGainTrace[start + frames - 1]);
        start += frames;
    }
    check(start == kInput.size(), "whole finite trace consumed");
    test.close(scenario);
}

void lifecycle(const keel::base::NonRealtime& nrt, const Api& api, std::uint32_t fingerprint) {
    Harness test(nrt, api, fingerprint, 4);
    test.configure(4);
    constexpr std::array<float, 1> one{1.0f};
    constexpr std::array<float, 1> half{0.5f};
    constexpr std::array<float, 1> quarter{0.25f};
    constexpr std::array<float, 1> two{2.0f};
    constexpr std::array<float, 1> zero{0.0f};
    test.process(4, 1, 0, one, half, half, 0.5f, 0.5f);
    test.queue(0, 0.25f);
    test.queue(0, 2.0f);
    test.process(5, 0, 1, {}, {}, {}, 0.5f, 2.0f);
    test.process(6, 1, 1, one, two, std::array{2.5f}, 2.25f, 2.0f);
    test.queue(0, 0.25f);
    test.flush(7);
    test.process(8, 0, 2, {}, {}, {}, 2.25f, 0.25f);
    test.process(9, 1, 2, one, quarter, std::array{2.5f}, 1.375f, 0.25f);
    test.queue(0, 1.0f);
    test.flush(10);
    test.process(11, 1, 3, one, one, std::array{2.375f}, 1.6875f, 1.0f);
    test.reset(12);
    test.process(13, 1, 4, one, one, one, 1.0f, 1.0f);
    test.configure(14, 48000.0, kFrames, true);
    check(test.model->configures == 1 && test.model->resets == 2 && test.model->state.values[5] == word(1.0f),
          "same config uses reset preserves native gain");
    test.process(15, 1, 5, one, one, one, 1.0f, 1.0f);
    test.configure(16, 96000.0, 256, true);
    check(test.model->configures == 2 && test.model->resets == 2 && test.model->state.values[5] == word(0.5f),
          "changed config prepares defaults");
    test.process(17, 1, 6, one, one, one, 1.0f, 1.0f);
    test.host.instance().deactivate();
    test.process(18, 1, 7, one, one, zero, 1.0f, 1.0f, false);
    test.close(19);
}

void divergent(const keel::base::NonRealtime& nrt, const Api& api, std::uint32_t fingerprint) {
    Harness first(nrt, api, fingerprint, 5);
    Harness second(nrt, api, fingerprint, 6);
    first.configure(20);
    second.configure(20);
    constexpr std::array<float, 1> one{1.0f};
    constexpr std::array<float, 1> half{0.5f};
    constexpr std::array<float, 1> quarter{0.25f};
    constexpr std::array<float, 1> two{2.0f};
    first.queue(0, 0.25f);
    second.queue(0, 2.0f);
    first.process(21, 1, 0, one, quarter, quarter, 0.25f, 0.25f);
    second.process(21, 1, 0, one, two, two, 2.0f, 2.0f);
    first.process(22, 1, 1, one, quarter, half, 0.375f, 0.25f);
    second.process(22, 1, 1, one, two, std::array{4.0f}, 3.0f, 2.0f);
    first.queue(0, 1.0f);
    first.process(23, 0, 2, {}, {}, {}, 0.375f, 1.0f);
    check(second.model->state.values[4] == word(3.0f) && second.model->state.values[5] == word(2.0f),
          "second instance unaffected by first zero sync");
    first.close(24);
    second.close(24);
}

}

int wmain(int argc, wchar_t** argv) {
    const std::uint32_t initialMxcsr = _mm_getcsr();
    _mm_setcsr(0x1f80);
    std::array<unsigned char, 32> expected{};
    std::uint64_t imageBytes = 0;
    std::uint64_t fingerprint = 0;
    if (argc != 5 || !absolute_path(argv[1]) || !digest_words(argv[2], expected) ||
        !decimal(argv[3], imageBytes) || imageBytes == 0 || !decimal(argv[4], fingerprint) ||
        fingerprint > std::numeric_limits<std::uint32_t>::max()) {
        stop("arguments ABSOLUTE_DLL SHA256 BYTES FINGERPRINT", 2);
    }
    HeldModule module;
    module.open(argv[1], expected, imageBytes);
    const auto expectedFingerprint = static_cast<std::uint32_t>(fingerprint);
    preflight(module.api, expectedFingerprint, imageBytes);
    keel::base::NonRealtime nrt;
    check(keel::processor::isValid(Model::spec()), "actual static processor Spec");
    constexpr std::array<std::uint32_t, 1> whole{16};
    constexpr std::array<std::uint32_t, 16> singles{1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1};
    constexpr std::array<std::uint32_t, 4> uneven{3, 1, 7, 5};
    trace(nrt, module.api, expectedFingerprint, 1, whole);
    trace(nrt, module.api, expectedFingerprint, 2, singles);
    trace(nrt, module.api, expectedFingerprint, 3, uneven);
    lifecycle(nrt, module.api, expectedFingerprint);
    divergent(nrt, module.api, expectedFingerprint);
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
