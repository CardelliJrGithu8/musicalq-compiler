// Finite same-tick register-boundary comparison for the C163 Tone B fixture.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>

#include <keel/dsp/math.hpp>
#include <keel/simd/vec.hpp>

#include <array>
#include <bit>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

extern "C" __m128 __vectorcall mq_c164_quadsine(__m128) noexcept;

namespace {

using Word = std::uint32_t;
using F = keel::simd::Vec<float, 4>;
using Stream = std::array<float, 9252>;
constexpr Word kSourceWords = 9250;
constexpr Word kMode = 0x9fc0;
constexpr int kRepeats = 32;

void require(bool yes, const char* issue) {
    if (!yes) {
        std::fprintf(stderr, "C164 leaf: %s\n", issue);
        std::exit(1);
    }
}

Stream read_phases(const wchar_t* path) {
    std::FILE* file = nullptr;
    require(_wfopen_s(&file, path, L"rb") == 0 && file, "open phase stream");
    std::array<Word, kSourceWords> words{};
    require(std::fread(words.data(), 1, sizeof(words), file) == sizeof(words) &&
            std::fgetc(file) == EOF && !std::ferror(file), "phase extent");
    require(std::fclose(file) == 0, "close phase stream");
    Stream result{};
    for (Word i = 0; i < kSourceWords; ++i) {
        require(words[i] <= 0x3f800000 || words[i] == 0x80000000, "unit phase domain");
        result[i] = std::bit_cast<float>(words[i]);
    }
    return result;
}

__forceinline __m128 original(__m128 input) noexcept {
    namespace simd = keel::simd;
    const F t(input);
    F naive = F::zero();
#include "tone_b_sine_arm.inc"
    return naive.v;
}

__declspec(noinline) __m128 __vectorcall called_reference(__m128 input) noexcept {
    return original(input);
}

enum class Route { Inline, Called, Generated };

template<Route route>
__declspec(noinline) void pass(const Stream& input, Stream& output) noexcept {
    for (std::size_t i = 0; i < input.size(); i += 4) {
        const __m128 x = _mm_loadu_ps(input.data() + i);
        __m128 y;
        if constexpr (route == Route::Inline) {
            y = original(x);
        } else if constexpr (route == Route::Called) {
            y = called_reference(x);
        } else {
            y = mq_c164_quadsine(x);
        }
        _mm_storeu_ps(output.data() + i, y);
    }
}

void capture(const Stream& stream) {
    DWORD wrote = 0;
    require(WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), stream.data(),
                      static_cast<DWORD>(sizeof(stream)), &wrote, nullptr)
            && wrote == sizeof(stream), "capture words");
}

template<Route route>
long long timed(const Stream& input, Stream& output, volatile Word& consume) {
    LARGE_INTEGER begin{}, end{};
    _mm_setcsr(kMode);
    require(QueryPerformanceCounter(&begin), "start counter");
    for (int repeat = 0; repeat < kRepeats; ++repeat) {
        pass<route>(input, output);
        consume = std::bit_cast<Word>(output[11 * repeat]);
    }
    require(QueryPerformanceCounter(&end) && end.QuadPart > begin.QuadPart, "stop counter");
    require((_mm_getcsr() & ~0x3fu) == kMode, "caller FP controls");
    return end.QuadPart - begin.QuadPart;
}

} // namespace

int wmain(int argc, wchar_t** argv) {
    require(argc == 2, "expected a held phase stream");
    static_assert(sizeof(float) == 4 && std::endian::native == std::endian::little);
    const auto phases = read_phases(argv[1]);
    Stream output{};
    DWORD_PTR available = 0, system = 0;
    require(GetProcessAffinityMask(GetCurrentProcess(), &available, &system) && available, "affinity");
    const auto cpu = available & (~available + 1);
    const auto saved_mask = SetThreadAffinityMask(GetCurrentThread(), cpu);
    require(saved_mask != 0, "pin");
    const auto saved_mode = _mm_getcsr();
    _mm_setcsr(kMode);
    pass<Route::Inline>(phases, output);
    capture(output);
    _mm_setcsr(kMode);
    pass<Route::Called>(phases, output);
    capture(output);
    _mm_setcsr(kMode);
    pass<Route::Generated>(phases, output);
    capture(output);
    require((_mm_getcsr() & ~0x3fu) == kMode, "generated caller FP controls");

    LARGE_INTEGER frequency{};
    require(QueryPerformanceFrequency(&frequency), "frequency");
    std::fprintf(stderr, "qpc_hz,%lld,cpu_mask,%llu,groups,2313,repeats,%d\n",
                 frequency.QuadPart, static_cast<unsigned long long>(cpu), kRepeats);
    std::fputs("round,order,inline_ticks,called_ticks,generated_ticks\n", stderr);
    volatile Word consumed = 0;
    for (int round = 0; round < 12; ++round) {
        long long a, b, c;
        const char* order;
        switch (round % 3) {
        case 0:
            order = "ABC";
            a = timed<Route::Inline>(phases, output, consumed);
            b = timed<Route::Called>(phases, output, consumed);
            c = timed<Route::Generated>(phases, output, consumed);
            break;
        case 1:
            order = "BCA";
            b = timed<Route::Called>(phases, output, consumed);
            c = timed<Route::Generated>(phases, output, consumed);
            a = timed<Route::Inline>(phases, output, consumed);
            break;
        default:
            order = "CAB";
            c = timed<Route::Generated>(phases, output, consumed);
            a = timed<Route::Inline>(phases, output, consumed);
            b = timed<Route::Called>(phases, output, consumed);
            break;
        }
        std::fprintf(stderr, "%d,%s,%lld,%lld,%lld\n", round, order, a, b, c);
    }
    require(consumed != 0x7fc00000, "timing sentinel");
    _mm_setcsr(saved_mode);
    require(SetThreadAffinityMask(GetCurrentThread(), saved_mask) != 0, "restore affinity");
    return 0;
}
