#pragma once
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

namespace musicalqcompiler::headless {

using keel::processor::ProcessStatus;
using musicalqcompiler::keel_bridge::Event;
using musicalqcompiler::keel_bridge::materialize;
using AdapterStatus = musicalqcompiler::keel_bridge::Status;
constexpr std::uint32_t kFrames = 512;
constexpr std::uint32_t kLeft = 0x13579bdf;
constexpr std::uint32_t kRight = 0x2468ace0;
constexpr std::uint32_t kPoison = 0x7fc0a5a5;
constexpr std::uint32_t kUnset = 0xffffffff;
constexpr keel::params::Id kGain = keel::params::Id::of("musicalqcompiler.c158.gain");
inline std::uint32_t word(float value) noexcept { return std::bit_cast<std::uint32_t>(value); }
inline float value(std::uint32_t bits) noexcept { return std::bit_cast<float>(bits); }

[[noreturn]] inline void stop(const char* label, int code) {
    std::fprintf(stderr, "C159 refusal %s\n", label);
    std::fflush(stderr);
    ExitProcess(static_cast<UINT>(code));
}

inline bool absolute_path(const wchar_t* path) {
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

inline bool ordinary_components(const wchar_t* path) {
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

inline bool decimal(const wchar_t* text, std::uint64_t& result) {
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

inline bool digest_words(const wchar_t* text, std::array<unsigned char, 32>& digest) {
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
static_assert(sizeof(StateBuffer) == 32 && sizeof(AudioBuffer) == 2056 && sizeof(EventBuffer) == 6152);
static_assert(sizeof(Snapshot) == 2574 * 4 && std::is_trivially_copyable_v<Snapshot> && alignof(Snapshot) == 4);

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
        callbackInputEqual = callbackOverlap = kUnset;
        if (failed || !prepared || block.params == nullptr || block.frames > capacity ||
            block.params->frames() != block.frames || block.inputs.size() != 1 || block.outputs.size() != 1 ||
            block.inputs[0].audio.numChannels() != 1 || block.outputs[0].audio.numChannels() != 1 ||
            block.inputs[0].audio.numFrames() != block.frames || block.outputs[0].audio.numFrames() != block.frames) {
            failed = true;
            silence(block);
            return ProcessStatus::Error;
        }
        callbackInputEqual = static_cast<std::uint32_t>(block.inputs[0].audio.data(0) == block.outputs[0].audio.data(0));
        callbackOverlap = static_cast<std::uint32_t>(block.inputs[0].audio.aliases(block.outputs[0].audio));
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
    std::uint32_t callbackInputEqual = kUnset;
    std::uint32_t callbackOverlap = kUnset;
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

}
