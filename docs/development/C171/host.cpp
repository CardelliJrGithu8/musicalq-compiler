#include <windows.h>

#include <earthquake/identity.hpp>
#include <earthquake/plugin/earthquake.hpp>
#include <pluginterfaces/base/ibstream.h>
#include <pluginterfaces/base/ipluginbase.h>
#include <pluginterfaces/vst/ivstattributes.h>
#include <pluginterfaces/vst/ivstaudioprocessor.h>
#include <pluginterfaces/vst/ivstcomponent.h>
#include <pluginterfaces/vst/ivsteditcontroller.h>
#include <pluginterfaces/vst/ivstevents.h>
#include <pluginterfaces/vst/ivsthostapplication.h>
#include <pluginterfaces/vst/ivstparameterchanges.h>
#include <pluginterfaces/vst/ivstprocesscontext.h>
#include <pluginterfaces/vst/vstpresetkeys.h>
#include <pluginterfaces/vst/vstspeaker.h>

#include <algorithm>
#include <array>
#include <bit>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <immintrin.h>
#include <span>
#include <thread>
#include <tuple>
#include <utility>
#include <vector>

namespace {
namespace St = Steinberg;
namespace Vst = Steinberg::Vst;
using Earthquake = earthquake::plugin::Earthquake;
using Id = keel::params::Id;
using Word = std::uint32_t;

#include "pinned_keel_host_objects.inc"

constexpr int kFrames = 4096;
constexpr int kNoteOn = 13;
constexpr int kNoteOff = 2205;
constexpr double kRate = 48000.0;
constexpr unsigned kMode = 0x9fc0;
constexpr Word kMidiParamBase = 0x7f000000;

struct Automation {
    int sample;
    float plain;
};

constexpr std::array kAutomation{Automation{29, 12.0f}, Automation{61, 78.0f}, Automation{129, 43.0f},
                                Automation{1027, 90.0f}, Automation{2233, 31.0f}};

void require(bool yes, const char* error) {
    if (!yes) {
        std::fprintf(stderr, "C171 host: %s\n", error);
        std::exit(1);
    }
}

template<class T> void write(std::FILE* stream, std::span<const T> data) {
    require(std::fwrite(data.data(), sizeof(T), data.size(), stream) == data.size(), "capture write");
}

std::vector<std::byte> presetBytes(const wchar_t* path) {
    std::FILE* file = nullptr;
    require(_wfopen_s(&file, path, L"rb") == 0 && file, "open preset");
    std::array<std::byte, 65536> bytes{};
    const auto size = std::fread(bytes.data(), 1, bytes.size(), file);
    require(size > 0 && size < bytes.size() && std::feof(file) && !std::ferror(file), "preset extent");
    require(std::fclose(file) == 0, "close preset");
    return {bytes.begin(), bytes.begin() + static_cast<std::ptrdiff_t>(size)};
}

template<class Proc> Proc ownExport(HMODULE image, const char* name) {
    const auto entry = GetProcAddress(image, name);
    HMODULE owner = nullptr;
    require(entry && GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
        GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, reinterpret_cast<LPCWSTR>(entry), &owner) && owner == image,
        "module-owned export");
    return std::bit_cast<Proc>(entry);
}

St::FUID productId(const std::array<Word, 4>& words) {
    return St::FUID(words[0], words[1], words[2], words[3]);
}

class Module {
public:
    explicit Module(const wchar_t* path) {
        image_ = LoadLibraryExW(path, nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
        require(image_ != nullptr, "LoadLibraryExW");
        const auto enter = ownExport<bool (*)()>(image_, "InitDll");
        exit_ = ownExport<bool (*)()>(image_, "ExitDll");
        require(enter(), "InitDll");
        factory = ownExport<GetFactoryProc>(image_, "GetPluginFactory")();
        require(factory != nullptr && factory->countClasses() == 1, "single product factory");
        St::PClassInfo record{};
        require(factory->getClassInfo(0, &record) == St::kResultOk, "component class info");
        require(std::strcmp(record.name, earthquake::identity::kDisplayName) == 0, "factory product name");
        require(std::strcmp(record.category, kVstAudioEffectClass) == 0, "factory class category");
        require(St::FUnknownPrivate::iidEqual(record.cid,
            productId(earthquake::identity::kVst3ComponentClassIdWords)), "component class ID");
        std::memcpy(cid, record.cid, sizeof(cid));
    }

    ~Module() {
        factory->release();
        require(exit_(), "ExitDll");
        require(FreeLibrary(image_) != 0, "FreeLibrary");
    }

    St::IPluginFactory* factory = nullptr;
    St::TUID cid{};

private:
    HMODULE image_ = nullptr;
    bool (*exit_)() = nullptr;
};

class Rig {
public:
    explicit Rig(const Module& module) {
        require(module.factory->createInstance(module.cid, Vst::IComponent::iid,
            reinterpret_cast<void**>(&component_)) == St::kResultOk && component_, "create component");
        require(component_->initialize(&host_) == St::kResultOk, "initialize");
        require(component_->queryInterface(Vst::IAudioProcessor::iid, reinterpret_cast<void**>(&processor_)) ==
            St::kResultOk && processor_, "processor interface");
        require(component_->queryInterface(Vst::IEditController::iid, reinterpret_cast<void**>(&controller_)) ==
            St::kResultOk && controller_, "controller interface");
        require(component_->getBusCount(Vst::kAudio, Vst::kInput) == 0 &&
            component_->getBusCount(Vst::kAudio, Vst::kOutput) == 1 &&
            component_->getBusCount(Vst::kEvent, Vst::kInput) == 1, "instrument bus contract");
        Vst::SpeakerArrangement stereo = Vst::SpeakerArr::kStereo;
        require(processor_->setBusArrangements(nullptr, 0, &stereo, 1) == St::kResultOk &&
            component_->activateBus(Vst::kAudio, Vst::kOutput, 0, 1) == St::kResultOk &&
            component_->activateBus(Vst::kEvent, Vst::kInput, 0, 1) == St::kResultOk, "activate stereo and events");
    }

    ~Rig() {
        require(component_->terminate() == St::kResultOk, "terminate");
        controller_->release();
        processor_->release();
        require(component_->release() == 0, "release component interfaces");
        require(host_.refs == 1, "release host reference");
    }

    void load(std::span<const std::byte> bytes, bool preset) {
        MemoryStream state;
        state.bytes.assign(bytes.begin(), bytes.end());
        state.withAttributes = true;
        state.attributes.stateType = preset ? Vst::StateType::kTrackPreset : Vst::StateType::kProject;
        require(component_->setState(&state) == St::kResultOk && state.position == state.bytes.size(), "load state");
        require(state.refs == 1, "release stream attributes interface");
    }

    std::vector<std::byte> save() {
        MemoryStream state;
        require(component_->getState(&state) == St::kResultOk && !state.bytes.empty() &&
            state.bytes.size() <= 6 * 1024 * 1024, "save project");
        return std::move(state.bytes);
    }

    void rejectBadState() {
        const auto saved = save();
        MemoryStream invalid;
        invalid.bytes = {std::byte{0x7f}};
        require(component_->setState(&invalid) != St::kResultOk, "reject malformed state");
        require(save() == saved, "malformed state leaves project intact");
    }

    void stress() {
        constexpr std::array values{
            std::pair{Earthquake::kVoiceModeId, 1.0f}, std::pair{Earthquake::kPolyphonyId, 16.0f},
            std::pair{Earthquake::kPressureAmountId, 0.0f}, std::pair{Earthquake::kBodyAmountId, 0.0f},
            std::pair{Earthquake::kViolenceMixId, 0.0f}, std::pair{Earthquake::kViolenceDriveId, 100.0f},
            std::pair{Earthquake::kViolenceCharacterId, 0.0f}, std::pair{Earthquake::kToneLevelId, 100.0f},
            std::pair{Earthquake::kToneFilterId, 1.0f}, std::pair{Earthquake::kToneCutoffId, 800.0f},
            std::pair{Earthquake::kToneEnvAmountId, 5.0f}, std::pair{Earthquake::kToneBLevelId, 70.0f},
            std::pair{Earthquake::kToneCrossId, 1.0f}, std::pair{Earthquake::kToneCrossAmountId, 100.0f}};
        for (const auto& [id, plain] : values) {
            const auto hostId = parameter(id);
            const auto value = controller_->plainParamToNormalized(hostId, plain);
            require(controller_->setParamNormalized(hostId, value) == St::kResultOk, "configure stress parameter");
            require(std::abs(controller_->normalizedParamToPlain(hostId, controller_->getParamNormalized(hostId)) -
                plain) <= 0.001, "stress native mapping");
        }
    }

    std::vector<Word> render(int bufferSize, int voices, bool automated) {
        Vst::ProcessSetup setup{Vst::kRealtime, Vst::kSample32, bufferSize, kRate};
        require(processor_->canProcessSampleSize(Vst::kSample32) == St::kResultOk &&
            processor_->setupProcessing(setup) == St::kResultOk &&
            component_->setActive(1) == St::kResultOk, "activate processing configuration");
        std::vector<Word> capture(2 * kFrames);
        const auto id = parameter(Earthquake::kToneCrossAmountId);
        std::array<double, kAutomation.size()> values{};
        for (std::size_t i = 0; i < values.size(); ++i) {
            values[i] = controller_->plainParamToNormalized(id, kAutomation[i].plain);
        }
        std::thread audio([&] {
            require(processor_->setProcessing(1) == St::kResultOk, "start Audio worker");
            const auto previousMode = _mm_getcsr();
            _mm_setcsr(kMode);
            for (int from = 0; from < kFrames; from += bufferSize) {
                process(from, bufferSize, voices, automated, id, values, capture);
            }
            _mm_setcsr(previousMode);
            require(processor_->setProcessing(0) == St::kResultOk, "stop Audio worker");
        });
        audio.join();
        require(component_->setActive(0) == St::kResultOk, "deactivate processing");
        return capture;
    }

private:
    Vst::ParamID parameter(Id id) const {
        const Vst::ParamID wanted = id.hash % kMidiParamBase;
        require(controller_->getParameterCount() > 0, "parameter enumeration");
        for (St::int32 i = 0; i < controller_->getParameterCount(); ++i) {
            Vst::ParameterInfo info{};
            require(controller_->getParameterInfo(i, info) == St::kResultOk, "parameter info");
            if (info.id == wanted) return wanted;
        }
        require(false, "pinned parameter ID");
        return 0;
    }

    void process(int from, int count, int voices, bool automated, Vst::ParamID id,
                 const std::array<double, kAutomation.size()>& values, std::vector<Word>& capture) {
        const int end = from + count;
        EventList events;
        for (const int pos : {kNoteOn, kNoteOff}) {
            if (pos < from || pos >= end) continue;
            for (int voice = 0; voice < voices; ++voice) {
                Vst::Event e{};
                e.busIndex = 0;
                e.sampleOffset = pos - from;
                const St::int16 pitch = static_cast<St::int16>(voices == 1 ? 36 : 28 + voice);
                if (pos == kNoteOn) {
                    e.type = Vst::Event::kNoteOnEvent;
                    e.noteOn.pitch = pitch;
                    e.noteOn.noteId = 100 + voice;
                    e.noteOn.velocity = 0.8f;
                } else {
                    e.type = Vst::Event::kNoteOffEvent;
                    e.noteOff.pitch = pitch;
                    e.noteOff.noteId = 100 + voice;
                    e.noteOff.velocity = 0.5f;
                }
                require(events.addEvent(e) == St::kResultOk, "write note event");
            }
        }
        ParamChanges automation;
        if (automated) {
            for (std::size_t i = 0; i < kAutomation.size(); ++i) {
                const int pos = kAutomation[i].sample;
                if (from <= pos && pos < end) automation.add(id, pos - from, values[i]);
            }
        }
        std::array<float, 516> left, right;
        constexpr Word guard = 0x7fc16371;
        left.fill(std::bit_cast<float>(guard));
        right.fill(std::bit_cast<float>(guard));
        std::array<float*, 2> channels{left.data() + 2, right.data() + 2};
        Vst::AudioBusBuffers outputs{};
        outputs.numChannels = 2;
        outputs.channelBuffers32 = channels.data();
        Vst::ProcessContext time{};
        time.state = Vst::ProcessContext::kPlaying | Vst::ProcessContext::kTempoValid |
            Vst::ProcessContext::kTimeSigValid | Vst::ProcessContext::kProjectTimeMusicValid |
            Vst::ProcessContext::kContTimeValid;
        time.sampleRate = kRate;
        time.tempo = 120.0;
        time.timeSigNumerator = time.timeSigDenominator = 4;
        time.projectTimeSamples = time.continousTimeSamples = from;
        time.projectTimeMusic = static_cast<double>(from) * 2.0 / kRate;
        Vst::ProcessData block{};
        block.processMode = Vst::kRealtime;
        block.symbolicSampleSize = Vst::kSample32;
        block.numSamples = count;
        block.numOutputs = 1;
        block.outputs = &outputs;
        block.inputEvents = &events;
        block.inputParameterChanges = &automation;
        block.processContext = &time;
        require(processor_->process(block) == St::kResultOk && (_mm_getcsr() & ~0x3fu) == kMode,
            "process and restore FP controls");
        for (const auto* plane : {&left, &right}) {
            require(std::bit_cast<Word>((*plane)[0]) == guard && std::bit_cast<Word>((*plane)[1]) == guard &&
                std::bit_cast<Word>((*plane)[static_cast<std::size_t>(count) + 2]) == guard &&
                std::bit_cast<Word>((*plane)[static_cast<std::size_t>(count) + 3]) == guard, "audio guards");
        }
        for (int frame = 0; frame < count; ++frame) {
            const auto dest = static_cast<std::size_t>(2 * (from + frame));
            for (std::size_t c = 0; c < channels.size(); ++c) {
                require(std::isfinite(channels[c][frame]), "finite complete output");
                capture[dest + c] = std::bit_cast<Word>(channels[c][frame]);
            }
        }
    }

    HostApp host_;
    Vst::IComponent* component_ = nullptr;
    Vst::IAudioProcessor* processor_ = nullptr;
    Vst::IEditController* controller_ = nullptr;
};

void testCase(const Module& module, std::FILE* stream, int scene, int capacity, std::span<const std::byte> preset) {
    Rig rig(module);
    if (scene == 0) rig.load(preset, true);
    else rig.stress();
    rig.rejectBadState();
    const auto original = rig.save();
    const int voices = scene == 0 ? 1 : 16;
    const auto first = rig.render(capacity, voices, true);
    const auto saved = rig.save();
    rig.load(original, false);
    require(rig.save() == original, "restored project bytes");
    const auto again = rig.render(capacity, voices, true);
    require(again == first && rig.save() == saved, "same-instance recall audio and state");
    rig.load(original, false);
    const auto dry = rig.render(capacity, voices, false);
    const auto withoutAutomation = rig.save();
    require(std::equal(first.begin(), first.begin() + 2 * kAutomation[0].sample, dry.begin()), "before automation");
    require(first != dry && saved != withoutAutomation, "audible and persistent automation");
    require(std::all_of(first.begin(), first.begin() + 2 * kNoteOn,
        [](Word bits) { return (bits & 0x7fffffff) == 0; }), "pre-note silence");
    const std::array<Word, 8> header{static_cast<Word>(scene), static_cast<Word>(capacity), kFrames,
        static_cast<Word>(original.size()), static_cast<Word>(saved.size()),
        static_cast<Word>(withoutAutomation.size()), 3, 1};
    write(stream, std::span<const Word>(header));
    write(stream, std::span<const std::byte>(original));
    write(stream, std::span<const std::byte>(saved));
    write(stream, std::span<const std::byte>(withoutAutomation));
    write(stream, std::span<const Word>(first));
    write(stream, std::span<const Word>(dry));
}

} // namespace

int wmain(int argc, wchar_t** argv) {
    static_assert(std::endian::native == std::endian::little);
    require(argc == 4, "expected module, preset and capture paths");
    const auto preset = presetBytes(argv[2]);
    std::FILE* stream = nullptr;
    require(_wfopen_s(&stream, argv[3], L"wbx") == 0 && stream, "create capture");
    const std::array<Word, 4> magic{0x31373143, 1, 2, 3};
    write(stream, std::span<const Word>(magic));
    {
        Module module(argv[1]);
        for (const int scene : {0, 1}) {
            for (const int capacity : {64, 128, 512}) testCase(module, stream, scene, capacity, preset);
        }
    }
    require(std::fclose(stream) == 0, "close capture");
    return 0;
}
