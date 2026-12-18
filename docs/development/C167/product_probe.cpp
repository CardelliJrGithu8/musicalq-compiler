#include "trace.hpp"

#include <earthquake/plugin/earthquake.hpp>
#include <keel/events/event.hpp>
#include <keel/processor/testing/host.hpp>

#include <array>
#include <bit>
#include <cstdio>
#include <cstdlib>
#include <immintrin.h>
#include <span>
#include <vector>

using earthquake::plugin::Earthquake;
using namespace keel;

namespace {

constexpr base::Frames frames = 512;
constexpr double rate = 48000.0;
constexpr std::uint32_t blocks = 8;
constexpr unsigned fpMode = 0x9fc0;

void require(bool ok, const char* error) {
    if (!ok) {
        std::fprintf(stderr, "C167 product probe: %s\n", error);
        std::exit(1);
    }
}

template<class T> void write(std::FILE* out, std::span<const T> data) {
    require(std::fwrite(data.data(), sizeof(T), data.size(), out) == data.size(), "capture write");
}

events::NoteId note(std::uint32_t voice) {
    events::NoteId id;
    id.key = static_cast<std::int16_t>(28 + voice);
    return id;
}

void automate(processor::testing::Host& host, params::Id parameter, float value) {
    const auto index = host.instance().parameters().indexOf(parameter);
    require(index.has_value(), "pinned automation target");
    host.pushAutomation(0, *index, value);
}

void stress(processor::testing::Host& host) {
    automate(host, Earthquake::kVoiceModeId, 1.0f);
    automate(host, Earthquake::kPolyphonyId, 16.0f);
    automate(host, Earthquake::kPressureAmountId, 0.0f);
    automate(host, Earthquake::kBodyAmountId, 0.0f);
    automate(host, Earthquake::kViolenceMixId, 0.0f);
    automate(host, Earthquake::kViolenceDriveId, 100.0f);
    automate(host, Earthquake::kViolenceCharacterId, 0.0f);
    automate(host, Earthquake::kToneLevelId, 100.0f);
    automate(host, Earthquake::kToneFilterId, 1.0f);
    automate(host, Earthquake::kToneCutoffId, 800.0f);
    automate(host, Earthquake::kToneEnvAmountId, 5.0f);
    automate(host, Earthquake::kToneBLevelId, 70.0f);
    automate(host, Earthquake::kToneCrossId, 1.0f);
    automate(host, Earthquake::kToneCrossAmountId, 100.0f);
}

std::vector<std::byte> readPreset(const wchar_t* path) {
    std::FILE* file = nullptr;
    require(_wfopen_s(&file, path, L"rb") == 0 && file, "open preset");
    std::array<std::byte, 65536> area{};
    const auto got = std::fread(area.data(), 1, area.size(), file);
    require(got > 0 && got < area.size() && std::feof(file) && std::fclose(file) == 0, "preset extent");
    return std::vector<std::byte>(area.begin(), area.begin() + static_cast<std::ptrdiff_t>(got));
}

void runScene(std::FILE* out, std::uint32_t scene, std::span<const std::byte> preset) {
    base::NonRealtime nrt;
    processor::HostLink link;
    processor::testing::Host host(nrt, processor::Instance::create<Earthquake>(nrt, link), 1024);
    require(host.configure(rate, frames, audio::ChannelLayout::stereo()).ok(), "configure instrument");
    if (scene == 0) {
        require(host.instance().loadBytes(preset, processor::StateContext::Preset).ok(), "load Metal Bass");
    } else {
        stress(host);
    }
    require(host.instance().modelAs<Earthquake>()->engineVersion() == 5, "engine version");
    const std::uint32_t voices = scene == 0 ? 1 : 16;
    std::vector<c167::Tick> ticks(16 * frames);
    for (std::uint32_t block = 0; block < blocks; ++block) {
        for (std::uint32_t voice = 0; voice < voices; ++voice) {
            const auto id = note(scene == 0 ? 8 : voice);
            if (block == 0) {
                require(host.eventsIn().push(events::Event::makeNoteOn(0, id, 0.8f)), "note on");
            } else if (block == 4) {
                require(host.eventsIn().push(events::Event::makeNoteOff(157, id)), "note off");
            }
        }
        c167::Block log{ticks.data(), ticks.size()};
        const auto savedMode = _mm_getcsr();
        _mm_setcsr(fpMode);
        c167::trace = &log;
        const auto status = host.process(frames, static_cast<base::SamplePosition>(block) * frames);
        c167::trace = nullptr;
        const auto after = _mm_getcsr();
        _mm_setcsr(savedMode);
        require((after & ~0x3fu) == fpMode, "FP controls returned");
        require(!log.overflow && status != processor::ProcessStatus::Error, "bounded valid block");
        const auto state = host.instance().saveBytes(processor::StateContext::Project);
        require(!state.empty() && state.size() <= 1024 * 1024, "state extent");
        const std::array<std::uint32_t, 8> header{scene, block, static_cast<std::uint32_t>(status),
            static_cast<std::uint32_t>(log.used), static_cast<std::uint32_t>(log.generated),
            static_cast<std::uint32_t>(log.outsideDomain), static_cast<std::uint32_t>(state.size()), 0};
        write(out, std::span<const std::uint32_t>(header));
        for (std::uint32_t channel = 0; channel < 2; ++channel) {
            write(out, std::span<const float>(host.output().data(channel), frames));
        }
        write(out, std::span<const std::byte>(state));
        write(out, std::span<const c167::Tick>(ticks.data(), log.used));
    }
}

} // namespace

int wmain(int argc, wchar_t** argv) {
    static_assert(std::endian::native == std::endian::little);
    require(argc == 3, "expected an admitted preset and a capture destination");
    const auto preset = readPreset(argv[1]);
    std::FILE* out = nullptr;
    require(_wfopen_s(&out, argv[2], L"wbx") == 0 && out, "create new capture");
    const std::array<std::uint32_t, 4> header{0x37363143, 1, 2, blocks};
    write(out, std::span<const std::uint32_t>(header));
    runScene(out, 0, preset);
    runScene(out, 1, preset);
    require(std::fclose(out) == 0, "close capture");
    return 0;
}
