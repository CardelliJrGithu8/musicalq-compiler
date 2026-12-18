// Import the verified C167 scene setup and capture entry from the isolated build.
#define wmain captureMain
#include "product_probe.cpp"
#undef wmain

#include <windows.h>
#include <cwchar>

namespace {

void measure(std::uint32_t scene, std::span<const std::byte> preset) {
    base::NonRealtime nrt;
    processor::HostLink link;
    processor::testing::Host host(nrt, processor::Instance::create<Earthquake>(nrt, link), 1024);
    require(host.configure(rate, frames, audio::ChannelLayout::stereo()).ok(), "configure timed instrument");
    if (scene == 0) {
        require(host.instance().loadBytes(preset, processor::StateContext::Preset).ok(), "load timed preset");
        require(host.eventsIn().push(events::Event::makeNoteOn(0, note(8), 0.8f)), "timed mono note");
    } else {
        stress(host);
        for (std::uint32_t voice = 0; voice < 16; ++voice) {
            require(host.eventsIn().push(events::Event::makeNoteOn(0, note(voice), 0.8f)), "timed poly note");
        }
    }
    require(host.instance().modelAs<Earthquake>()->engineVersion() == 5, "timed Engine 5");
    base::SamplePosition position = 0;
    const auto previous = _mm_getcsr();
    _mm_setcsr(fpMode);
    for (unsigned i = 0; i < 12; ++i) {
        require(host.process(frames, position) == processor::ProcessStatus::Continue, "timed preroll");
        position += frames;
    }

    constexpr unsigned measuredBlocks = 128;
    LARGE_INTEGER frequency{}, begin{}, end{};
    require(QueryPerformanceFrequency(&frequency) && frequency.QuadPart > 0, "counter frequency");
    require(QueryPerformanceCounter(&begin), "start clock");
    for (unsigned i = 0; i < measuredBlocks; ++i) {
        require(host.process(frames, position) == processor::ProcessStatus::Continue, "timed processing");
        position += frames;
    }
    require(QueryPerformanceCounter(&end) && end.QuadPart > begin.QuadPart, "stop clock");
    const auto after = _mm_getcsr();
    _mm_setcsr(previous);
    require((after & ~0x3fu) == fpMode, "timed FP controls");
    const auto left = std::bit_cast<std::uint32_t>(host.output().data(0)[frames - 1]);
    const auto right = std::bit_cast<std::uint32_t>(host.output().data(1)[frames - 1]);
    std::printf("%u,%lld,%lld,%u,%08x,%08x\n", scene,
        frequency.QuadPart, end.QuadPart - begin.QuadPart, measuredBlocks, left, right);
}

} // namespace

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[1], L"--measure") != 0) {
        return captureMain(argc, argv);
    }
    DWORD_PTR available = 0, system = 0;
    require(GetProcessAffinityMask(GetCurrentProcess(), &available, &system) && available != 0, "query CPU mask");
    const DWORD_PTR cpu = available & (~available + 1);
    require(SetThreadAffinityMask(GetCurrentThread(), cpu) != 0, "pin measurement thread");
    std::printf("cpu,%llu\n", static_cast<unsigned long long>(cpu));
    const auto preset = readPreset(argv[2]);
    measure(0, preset);
    measure(1, preset);
    return 0;
}
