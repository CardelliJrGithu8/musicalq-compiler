// Four-phase diagnostic for the EARTHQUAKE Tone B sine boundary.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>

#include <keel/dsp/math.hpp>
#include <keel/simd/vec.hpp>

#include <algorithm>
#include <array>
#include <bit>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <vector>

namespace {

using Word = std::uint32_t;
using F = keel::simd::Vec<float, 4>;
using Data = std::array<std::vector<float>, 4>;
constexpr Word kFrames = 2313;
constexpr Word kSamples = 9250;
constexpr Word kFingerprint = 4421119;
constexpr Word kMode = 0x9fc0;
constexpr std::array<Word, 12> kQuery{1, 48, 16, 4, 0, 4, 4, 4096, 0, 0, 8000, 192000};
static_assert(sizeof(float) == 4 && std::endian::native == std::endian::little);

[[noreturn]] void fail(const char* issue) {
    std::fprintf(stderr, "C163 quad: %s\n", issue);
    std::exit(1);
}

void require(bool yes, const char* issue) { if (!yes) fail(issue); }
Word bits(float value) { return std::bit_cast<Word>(value); }

Data read_phases(const wchar_t* path) {
    std::FILE* file = nullptr;
    require(_wfopen_s(&file, path, L"rb") == 0 && file, "open phase stream");
    std::array<Word, kSamples> words{};
    require(std::fread(words.data(), 1, sizeof(words), file) == sizeof(words) &&
            std::fgetc(file) == EOF && !std::ferror(file), "phase extent");
    require(std::fclose(file) == 0, "close phase stream");
    Data result;
    for (auto& lane : result) lane.resize(kFrames, 0.0f);
    for (Word i = 0; i < kSamples; ++i) {
        require(words[i] <= 0x3f800000 || words[i] == 0x80000000, "unit phase domain");
        result[i % 4][i / 4] = std::bit_cast<float>(words[i]);
    }
    return result;
}

template<class Function>
Function owned(HMODULE module, const char* name) {
    const FARPROC address = GetProcAddress(module, name);
    HMODULE owner = nullptr;
    require(address && GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
                                         GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                                         reinterpret_cast<LPCWSTR>(address), &owner) &&
            owner == module, name);
    return std::bit_cast<Function>(address);
}

using Process = Word (*)(void*, const float* const*, float* const*, Word);

__declspec(noinline) void packed_reference(const float* const* in, float* const* out, Word count) {
    namespace simd = keel::simd;
    for (Word i = 0; i < count; ++i) {
        const F t = F::fromLanes(in[0][i], in[1][i], in[2][i], in[3][i]);
        F naive = F::zero();
        // Extracted from the pinned product switch. It uses the canonical KEEL operations.
#include "tone_b_sine_arm.inc"
        for (int c = 0; c < 4; ++c) {
            out[c][i] = naive.lane(c);
        }
    }
}

struct Runner {
    Process process;
    const Data& phases;
    Data output;
    std::array<Word, 4> state;

    Runner(Process p, const Data& input) : process(p), phases(input), state{} {
        for (auto& lane : output) lane.resize(kFrames, 0.0f);
    }

    template<bool compiled>
    void pass(Word block) {
        for (Word at = 0; at < kFrames;) {
            const auto count = std::min(block, kFrames - at);
            const std::array<const float*, 4> in{phases[0].data() + at, phases[1].data() + at,
                                                 phases[2].data() + at, phases[3].data() + at};
            const std::array<float*, 4> out{output[0].data() + at, output[1].data() + at,
                                            output[2].data() + at, output[3].data() + at};
            if constexpr (compiled) {
                require(process(state.data(), in.data(), out.data(), count) == 0, "channel process");
            } else {
                packed_reference(in.data(), out.data(), count);
            }
            at += count;
        }
    }
};

void capture(const Data& lanes) {
    std::array<Word, kFrames * 4> result{};
    for (Word i = 0; i < kFrames; ++i) {
        for (int lane = 0; lane < 4; ++lane) result[i * 4 + lane] = bits(lanes[lane][i]);
    }
    DWORD wrote = 0;
    require(WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), result.data(), sizeof(result), &wrote, nullptr)
            && wrote == sizeof(result), "write sample words");
}

} // namespace

int wmain(int argc, wchar_t** argv) {
    require(argc == 3, "expected phase stream and held absolute module path");
    const auto phases = read_phases(argv[1]);
    const HMODULE hardware = LoadLibraryExW(argv[2], nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    require(hardware != nullptr, "load pinned channel module");
    const auto query = owned<Word (*)(void*, Word)>(hardware, "aud_query");
    const auto prepare = owned<Word (*)(void*, Word, float, Word)>(hardware, "aud_prepare");
    const auto release = owned<Word (*)(void*)>(hardware, "aud_release");
    Runner runner(owned<Process>(hardware, "aud_process_channels"), phases);
    std::array<Word, 12> bounds{};
    require(query(bounds.data(), sizeof(bounds)) == 0 && bounds == kQuery, "query contract");
    require(prepare(runner.state.data(), 16, 48000.0f, 4096) == 0, "prepare");
    const auto prepared = std::array<Word, 4>{1096107009, 4096, bits(48000.0f), kFingerprint};
    require(runner.state == prepared, "layout fingerprint");
    DWORD_PTR available = 0, system = 0;
    require(GetProcessAffinityMask(GetCurrentProcess(), &available, &system) && available, "probe affinity");
    const auto cpu = available & (~available + 1);
    const auto saved_mask = SetThreadAffinityMask(GetCurrentThread(), cpu);
    require(saved_mask != 0, "pin diagnostic thread");

    const auto mxcsr = _mm_getcsr();
    _mm_setcsr(kMode);
    runner.pass<false>(4096);
    capture(runner.output);
    for (const Word block : {1u, 64u, 512u, 4096u}) {
        _mm_setcsr(kMode);
        runner.pass<true>(block);
        require(_mm_getcsr() == kMode && runner.state == prepared, "caller mode and state");
        capture(runner.output);
    }

    LARGE_INTEGER frequency{};
    require(QueryPerformanceFrequency(&frequency) && frequency.QuadPart > 0, "counter frequency");
    std::fprintf(stderr, "qpc_hz,%lld,cpu_mask,%llu,frames,%u,stream_repetitions,8\n",
                 frequency.QuadPart, static_cast<unsigned long long>(cpu), kFrames);
    std::fputs("frames_per_call,pair,order,packed_reference_ticks,compiled_caller_ticks\n", stderr);
    volatile Word consumed = 0;
    for (const Word block : {1u, 64u, 512u}) {
        runner.pass<false>(block);
        runner.pass<true>(block);
        const auto measure = [&]<bool compiled>() {
            LARGE_INTEGER start{}, end{};
            _mm_setcsr(kMode);
            require(QueryPerformanceCounter(&start), "start counter");
            for (unsigned int repeat = 0; repeat < 8; ++repeat) {
                runner.pass<compiled>(block);
                consumed = bits(runner.output[repeat % 4][17 * repeat]);
            }
            require(QueryPerformanceCounter(&end) && end.QuadPart > start.QuadPart, "stop counter");
            return end.QuadPart - start.QuadPart;
        };
        for (unsigned int pair = 0; pair < 9; ++pair) {
            long long baseline = 0, generated = 0;
            if (pair % 2 == 0) {
                baseline = measure.operator()<false>();
                generated = measure.operator()<true>();
            } else {
                generated = measure.operator()<true>();
                baseline = measure.operator()<false>();
            }
            std::fprintf(stderr, "%u,%u,%s,%lld,%lld\n", block, pair, pair % 2 == 0 ? "AB" : "BA",
                         baseline, generated);
        }
    }
    require(bits(runner.output[0][0]) == 0 && consumed != 0x7fc00000, "timing output sentinel");
    _mm_setcsr(mxcsr);
    require(SetThreadAffinityMask(GetCurrentThread(), saved_mask) != 0, "restore affinity");
    require(release(runner.state.data()) == 0 && FreeLibrary(hardware), "release and unload");
    return 0;
}
