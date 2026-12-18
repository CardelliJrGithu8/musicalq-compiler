// The build projects the accepted C171 host with a clock around its callback.
#define wmain parityMain
#include "host_with_clock.inc"
#undef wmain

#include <memory>
#include <string_view>

namespace {

constexpr int kWindow = 2048;
constexpr int kWarm = 8192;
constexpr std::array kBufferSizes{64, 128, 512};

struct Case {
    Case(const Module& module, std::span<const std::byte> preset, int scene, int frames)
        : rig(module), capacity(frames), voices(scene == 0 ? 1 : 16), audio(static_cast<std::size_t>(2 * frames)) {
        if (scene == 0) rig.load(preset, true);
        else rig.stress();
        rig.prepareTiming(capacity);
    }

    long long advance(int total) {
        long long ticks = 0;
        for (int frame = 0; frame < total; frame += capacity) {
            rig.processTiming(position, capacity, voices, audio, ticks);
            position += capacity;
        }
        return ticks;
    }

    Rig rig;
    int capacity;
    int voices;
    std::vector<Word> audio;
    int position = 0;
};

void timed(const wchar_t* image, const wchar_t* patch) {
    Module module(image);
    const auto preset = presetBytes(patch);
    std::vector<std::unique_ptr<Case>> cases;
    for (int scene = 0; scene < 2; ++scene) {
        for (int capacity : kBufferSizes) cases.push_back(std::make_unique<Case>(module, preset, scene, capacity));
    }
    std::thread audio([&] {
        DWORD_PTR available = 0, system = 0;
        require(GetProcessAffinityMask(GetCurrentProcess(), &available, &system) && available != 0, "timing mask");
        const DWORD_PTR cpu = available & (~available + 1);
        require(SetThreadAffinityMask(GetCurrentThread(), cpu) != 0, "pin timing worker");
        LARGE_INTEGER frequency{};
        require(QueryPerformanceFrequency(&frequency) && frequency.QuadPart > 0, "clock frequency");
        const auto previous = _mm_getcsr();
        _mm_setcsr(kMode);
        for (const auto& c : cases) {
            c->rig.setTimingActive(true);
            static_cast<void>(c->advance(kWarm));
        }
        std::printf("ready,%llu,%lld,%d\n", static_cast<unsigned long long>(cpu), frequency.QuadPart, kWindow);
        require(std::fflush(stdout) == 0, "flush ready");
        char request[16]{};
        int sequence = 0;
        for (;;) {
            require(std::fgets(request, static_cast<int>(sizeof(request)), stdin) != nullptr, "timing controller");
            const std::string_view command(request);
            if (command == "quit\n") break;
            require(command == "tick\n" && sequence < 64, "timing command");
            for (std::size_t i = 0; i < cases.size(); ++i) {
                auto& c = *cases[i];
                const long long ticks = c.advance(kWindow);
                const auto left = c.audio[c.audio.size() - 2];
                const auto right = c.audio.back();
                std::printf("%d,%zu,%d,%lld,%08x,%08x\n", sequence, i, c.capacity, ticks, left, right);
            }
            require(std::fflush(stdout) == 0, "flush timing windows");
            ++sequence;
        }
        for (const auto& c : cases) c->rig.setTimingActive(false);
        _mm_setcsr(previous);
    });
    audio.join();
    for (const auto& c : cases) c->rig.finishTiming();
}

} // namespace

int wmain(int argc, wchar_t** argv) {
    if (argc == 4 && std::wstring_view(argv[1]) == L"--steady") {
        timed(argv[2], argv[3]);
        return 0;
    }
    return parityMain(argc, argv);
}
