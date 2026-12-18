// Scalar pilot fixture. Run through the held-input C163 launcher.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>

#include <keel/dsp/math.hpp>

#include <algorithm>
#include <array>
#include <bit>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cwchar>
#include <vector>

namespace {

using Word = std::uint32_t;
constexpr Word kCapacity = 4096;
constexpr Word kMaxSamples = 32768;
constexpr Word kGuard = 0x7fc16300;
constexpr Word kFingerprint = 5227922;
constexpr Word kStateMagic = 1096107009;
constexpr Word kRate = 48000;
constexpr Word kNumericalWord = 0x9fc0;
constexpr std::array<Word, 12> kQuery{1, 48, 16, 4, 0, 1, 1, 4096, 0, 0, 8000, 192000};

static_assert(sizeof(float) == sizeof(Word) && std::endian::native == std::endian::little);

[[noreturn]] void fail(const char* why, std::size_t index = 0) {
    std::fprintf(stderr, "C163: %s at %zu\n", why, index);
    std::exit(1);
}

void require(bool ok, const char* why, std::size_t index = 0) {
    if (!ok) fail(why, index);
}

float sample(Word word) { return std::bit_cast<float>(word); }
Word bits(float value) { return std::bit_cast<Word>(value); }

std::vector<Word> read_phases(const wchar_t* path) {
    std::FILE* file = nullptr;
    require(_wfopen_s(&file, path, L"rb") == 0 && file, "open phase stream");
    std::vector<Word> phase(kMaxSamples);
    const auto bytes = std::fread(phase.data(), 1, phase.size() * sizeof(Word), file);
    const bool complete = std::fgetc(file) == EOF && !std::ferror(file);
    const int closed = std::fclose(file);
    require(complete && closed == 0 && bytes && bytes % sizeof(Word) == 0, "phase byte extent");
    phase.resize(bytes / sizeof(Word));
    for (std::size_t i = 0; i < phase.size(); ++i) {
        require(phase[i] <= 0x3f800000 || phase[i] == 0x80000000, "finite unit phase", i);
    }
    return phase;
}

void write_words(const Word* data, std::size_t count) {
    const auto bytes = static_cast<DWORD>(count * sizeof(Word));
    DWORD written = 0;
    require(WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), data, bytes, &written, nullptr)
            && written == bytes, "write evidence");
}

template<class Function>
Function symbol(HMODULE module, const char* name) {
    const FARPROC address = GetProcAddress(module, name);
    HMODULE owner = nullptr;
    require(address && GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
                                         GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                                         reinterpret_cast<LPCWSTR>(address), &owner)
            && owner == module, name);
    return std::bit_cast<Function>(address);
}

struct Api {
    using Query = Word (*)(void*, Word);
    using Prepare = Word (*)(void*, Word, float, Word);
    using Lifecycle = Word (*)(void*);
    using SetParam = Word (*)(void*, Word, float);
    using Process = Word (*)(void*, const void*, void*, Word);

    explicit Api(HMODULE module)
        : query(symbol<Query>(module, "aud_query")), prepare(symbol<Prepare>(module, "aud_prepare")),
          reset(symbol<Lifecycle>(module, "aud_reset")), release(symbol<Lifecycle>(module, "aud_release")),
          set(symbol<SetParam>(module, "aud_set_param")), process(symbol<Process>(module, "aud_process")) {}

    Query query;
    Prepare prepare;
    Lifecycle reset;
    Lifecycle release;
    SetParam set;
    Process process;
};

std::array<Word, 4> prepared_state() {
    return {kStateMagic, kCapacity, bits(static_cast<float>(kRate)), kFingerprint};
}

void compare(const Api& api, const std::vector<Word>& phase) {
    std::array<Word, kQuery.size() + 2> query{};
    query.fill(kGuard);
    require(api.query(query.data() + 1, 48) == 0, "query status");
    require(std::equal(kQuery.begin(), kQuery.end(), query.begin() + 1)
            && query.front() == kGuard && query.back() == kGuard, "query body and guards");
    write_words(query.data(), query.size());

    constexpr std::array<Word, 3> modes{0x1f80, 0x3fbf, 0xffc0};
    constexpr std::array<Word, 8> irregular{31, 127, 64, 513, 2, 1, 257, 1024};
    for (std::size_t route = 0; route < modes.size(); ++route) {
        std::array<Word, 6> state{};
        state.fill(kGuard);
        auto* storage = state.data() + 1;
        const auto check_state = [&] {
            const auto expected = prepared_state();
            require(state.front() == kGuard && state.back() == kGuard
                    && std::equal(expected.begin(), expected.end(), storage), "state body and guards", route);
        };
        require(api.prepare(storage, 16, static_cast<float>(kRate), kCapacity) == 0, "prepare", route);
        check_state();
        require(api.reset(storage) == 0, "reset", route);
        check_state();
        _mm_setcsr(modes[route]);
        require(api.process(storage, nullptr, nullptr, 0) == 0 && _mm_getcsr() == modes[route],
                "zero process or caller mode", route);
        check_state();

        std::array<float, kCapacity + 2> input{}, output{};
        std::vector<Word> captured;
        captured.reserve(phase.size());
        std::size_t at = 0;
        Word calls = 0;
        while (at < phase.size()) {
            const Word wanted = route == 0 ? kCapacity : route == 1 ? 1 : irregular[calls % irregular.size()];
            const Word count = static_cast<Word>(std::min<std::size_t>(phase.size() - at, wanted));
            input[0] = input[count + 1] = output[0] = output[count + 1] = sample(kGuard);
            for (Word i = 0; i < count; ++i) {
                input[i + 1] = sample(phase[at + i]);
                output[i + 1] = sample(kGuard);
            }
            _mm_setcsr(modes[route]);
            const Word status = api.process(storage, input.data() + 1, output.data() + 1, count);
            const Word restored = _mm_getcsr();
            require(status == 0 && restored == modes[route], "positive process or caller mode", at);
            check_state();
            require(bits(input[0]) == kGuard && bits(input[count + 1]) == kGuard &&
                    bits(output[0]) == kGuard && bits(output[count + 1]) == kGuard, "audio guards", at);
            for (Word i = 0; i < count; ++i) {
                require(bits(input[i + 1]) == phase[at + i], "input mutated", at + i);
                captured.push_back(bits(output[i + 1]));
            }
            at += count;
            ++calls;
        }
        require(api.release(storage) == 0, "release", route);
        auto released = prepared_state();
        released[0] = 0;
        require(std::equal(released.begin(), released.end(), storage) && state.front() == kGuard
                && state.back() == kGuard, "released state and guards", route);
        const Word refused = api.process(storage, nullptr, nullptr, 0);
        require(refused == 1 && _mm_getcsr() == modes[route], "released state refusal", route);
        require(std::equal(released.begin(), released.end(), storage) && state.front() == kGuard
                && state.back() == kGuard, "refused state mutation", route);
        const std::array<Word, 5> record{static_cast<Word>(route), calls, modes[route], refused,
                                          static_cast<Word>(captured.size())};
        write_words(record.data(), record.size());
        write_words(captured.data(), captured.size());
    }
}

} // namespace

int wmain(int argc, wchar_t** argv) {
    require(argc == 3 || argc == 4, "argument count");
    const bool reference = std::wcscmp(argv[1], L"reference") == 0;
    require(reference ? argc == 3 : argc == 4 && std::wcscmp(argv[1], L"module") == 0,
            "fixture mode");
    const auto phases = read_phases(argv[2]);
    const std::array<Word, 4> header{0x33363143, 1, reference ? 0u : 1u,
                                     static_cast<Word>(phases.size())};
    write_words(header.data(), header.size());
    const Word original = _mm_getcsr();
    if (reference) {
        std::vector<Word> values(phases.size());
        _mm_setcsr(kNumericalWord);
        for (std::size_t i = 0; i < phases.size(); ++i) {
            values[i] = bits(keel::dsp::fastSin(sample(phases[i])));
        }
        _mm_setcsr(original);
        write_words(values.data(), values.size());
    } else {
        const HMODULE module = LoadLibraryExW(argv[3], nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
        require(module != nullptr, "load pinned module");
        compare(Api(module), phases);
        _mm_setcsr(original);
        require(FreeLibrary(module) != FALSE, "unload pinned module");
    }
    return 0;
}
