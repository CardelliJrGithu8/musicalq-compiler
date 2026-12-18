// Warm two exact C167 scenes once, then advance both by one window per request.
#define wmain captureMain
#include "product_probe.cpp"
#undef wmain

#include <windows.h>
#include <cwchar>
#include <string_view>

namespace {

constexpr unsigned windowBlocks = 16;

struct Rig {
    base::NonRealtime nrt;
    processor::HostLink link;
    processor::testing::Host host{nrt, processor::Instance::create<Earthquake>(nrt, link), 1024};
    base::SamplePosition position = 0;

    Rig(bool synthetic, std::span<const std::byte> preset) {
        require(host.configure(rate, frames, audio::ChannelLayout::stereo()).ok(), "configure steady instrument");
        if (synthetic) {
            stress(host);
            for (std::uint32_t voice = 0; voice < 16; ++voice) {
                require(host.eventsIn().push(events::Event::makeNoteOn(0, note(voice), 0.8f)), "steady poly note");
            }
        } else {
            require(host.instance().loadBytes(preset, processor::StateContext::Preset).ok(), "load steady preset");
            require(host.eventsIn().push(events::Event::makeNoteOn(0, note(8), 0.8f)), "steady mono note");
        }
        require(host.instance().modelAs<Earthquake>()->engineVersion() == 5, "steady Engine 5");
        advance(12);
    }

    void advance(unsigned count) {
        for (unsigned i = 0; i < count; ++i) {
            require(host.process(frames, position) == processor::ProcessStatus::Continue, "steady processing");
            position += frames;
        }
    }

    void window(std::uint32_t scene, std::uint32_t sequence) {
        LARGE_INTEGER begin{}, end{};
        ULONG64 before = 0, after = 0;
        require(QueryThreadCycleTime(GetCurrentThread(), &before) && QueryPerformanceCounter(&begin), "start clocks");
        advance(windowBlocks);
        require(QueryPerformanceCounter(&end) && QueryThreadCycleTime(GetCurrentThread(), &after), "stop clocks");
        require(end.QuadPart > begin.QuadPart && after > before, "monotonic clocks");
        require((_mm_getcsr() & ~0x3fu) == fpMode, "steady FP controls");
        const auto left = std::bit_cast<std::uint32_t>(host.output().data(0)[frames - 1]);
        const auto right = std::bit_cast<std::uint32_t>(host.output().data(1)[frames - 1]);
        std::printf("%u,%u,%lld,%llu,%08x,%08x\n", sequence, scene, end.QuadPart - begin.QuadPart,
                    static_cast<unsigned long long>(after - before), left, right);
    }
};

} // namespace

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[1], L"--steady") != 0) {
        return captureMain(argc, argv);
    }
    DWORD_PTR available = 0, system = 0;
    require(GetProcessAffinityMask(GetCurrentProcess(), &available, &system) && available, "steady affinity mask");
    const DWORD_PTR cpu = available & (~available + 1);
    require(SetThreadAffinityMask(GetCurrentThread(), cpu) != 0, "steady CPU pin");
    LARGE_INTEGER frequency{};
    require(QueryPerformanceFrequency(&frequency) && frequency.QuadPart > 0, "steady counter frequency");
    const auto previous = _mm_getcsr();
    _mm_setcsr(fpMode);
    const auto preset = readPreset(argv[2]);
    Rig metal(false, preset);
    Rig stressRig(true, preset);
    std::printf("ready,%llu,%lld,%u\n", static_cast<unsigned long long>(cpu), frequency.QuadPart, windowBlocks);
    require(std::fflush(stdout) == 0, "flush ready");

    std::uint32_t sequence = 0;
    char request[16]{};
    while (std::fgets(request, static_cast<int>(sizeof(request)), stdin) != nullptr) {
        const std::string_view command(request);
        if (command == "quit\n") {
            _mm_setcsr(previous);
            return 0;
        }
        require(command == "tick\n" && sequence < 64, "steady measurement command");
        metal.window(0, sequence);
        stressRig.window(1, sequence);
        require(std::fflush(stdout) == 0, "flush windows");
        ++sequence;
    }
    require(false, "timing controller closed the input");
    return 1;
}
