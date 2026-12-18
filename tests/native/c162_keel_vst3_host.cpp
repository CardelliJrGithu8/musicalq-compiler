#include "c159_cooperation_host.hpp"
#include <keel/formats/vst3/plugin.hpp>
#include <keel/base/rt_guard.hpp>
#include <keel/rt/scope.hpp>
#include <pluginterfaces/vst/ivstaudioprocessor.h>
#include <pluginterfaces/vst/ivstcomponent.h>
#include <pluginterfaces/vst/ivsteditcontroller.h>
#include <pluginterfaces/vst/ivsthostapplication.h>
#include <pluginterfaces/vst/ivstparameterchanges.h>
#include <pluginterfaces/vst/ivstprocesscontext.h>
#include "../../vendor/keel-nhc-9e7c1208-processor/source/formats/vst3/src/main_thread.hpp"
#include <algorithm>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <memory>

namespace {
namespace core = musicalqcompiler::headless;
namespace fv = keel::formats::vst3;
namespace St = Steinberg;
namespace Vst = Steinberg::Vst;
using u32 = std::uint32_t;
using core::kUnset;
using core::kPoison;
using core::word;
using core::value;
static_assert(KEEL_GUARDED==1 && KEEL_CHECKS_ENABLED==1);
constexpr u32 kFingerprint = 6623332;
constexpr u32 kCapacity = 64;
constexpr u32 kRecords = 18;
constexpr u32 kMaxRecords = 24;
constexpr u32 kGainId = 0x4adc429d;
constexpr u32 kBypassId = 0x591fd9f2;
constexpr std::array<float, 6> kStepGain{0.5f,0.5f,0.5f,1.5f,1.5f,0.25f};
constexpr std::array<float, 6> kCurveGain{0.75f,1.0f,1.25f,1.5f,1.5f,0.25f};
constexpr std::array<float, 6> kStepOutput{0.5f,1.0f,1.25f,2.375f,3.4375f,2.71875f};
constexpr std::array<float, 6> kCurveOutput{0.75f,1.75f,2.625f,3.4375f,3.96875f,2.984375f};
enum class Policy : u32 { PointTargets=0, NormalizedHostCurves=1 };
static_assert(static_cast<u32>(keel::processor::AutomationPolicy::PointTargets)==0 &&
              static_cast<u32>(keel::processor::AutomationPolicy::NormalizedHostCurves)==1);
constexpr u32 kProviderTag = 0x9e7c1208;
constexpr double kRate = 48000.0;
constexpr double kRefusedRate = 48000.0 + 0x1p-20;
static_assert(kRefusedRate > kRate && static_cast<float>(kRefusedRate)==48000.0f);
static_assert(std::bit_cast<std::uint64_t>(kRefusedRate)==0x40e7700000020000ull);

// Both Specs are immutable; the selected pointer is bound once before any factory/worker exists.
const keel::processor::Spec& selected_spec(Policy policy) {
    static const keel::processor::Spec point = [] {
        auto spec=core::Model::spec();
        spec.id="com.musicalqcompiler.c162.point"; spec.name="C162 PointTargets";
        spec.automationPolicy=keel::processor::AutomationPolicy::PointTargets;
        spec.processingLimits={true,kRate,kRate,kCapacity};
        return spec;
    }();
    static const keel::processor::Spec curves = [] {
        auto spec=core::Model::spec();
        spec.id="com.musicalqcompiler.c162.curves"; spec.name="C162 NormalizedHostCurves";
        spec.automationPolicy=keel::processor::AutomationPolicy::NormalizedHostCurves;
        spec.processingLimits={true,kRate,kRate,kCapacity};
        return spec;
    }();
    return policy==Policy::PointTargets?point:curves;
}
bool parse_policy(const wchar_t* text,Policy& policy) {
    if (std::wcscmp(text,L"point")==0) {policy=Policy::PointTargets;return true;}
    if (std::wcscmp(text,L"curves")==0) {policy=Policy::NormalizedHostCurves;return true;}
    return false;
}
const keel::processor::Spec* factorySpec = nullptr;
u32 records = 0, checks = 0, failures = 0;

void check(bool ok, const char* label) {
    ++checks;
    if (!ok) {
        ++failures;
        if (failures <= 64) std::fprintf(stderr,"C162 failure %.80s check=%u\n",label,checks);
    }
}
void require(bool ok, const char* label) {
    if (!ok) core::stop(label,4);
}
void write_bytes(const void* data, std::size_t bytes) {
    const auto* p = static_cast<const unsigned char*>(data);
    while (bytes != 0) {
        DWORD done = 0;
        if (!WriteFile(GetStdHandle(STD_OUTPUT_HANDLE),p,static_cast<DWORD>(bytes),&done,nullptr) ||
            done == 0 || done > bytes) core::stop("C162 stdout",2);
        p += done;
        bytes -= done;
    }
}
template<std::size_t N> void pair(std::array<u32,N>& a, std::size_t at, std::uint64_t x) {
    a[at] = static_cast<u32>(x); a[at+1] = static_cast<u32>(x >> 32);
}
template<std::size_t N> void real(std::array<u32,N>& a, std::size_t at, double x) {
    pair(a,at,std::bit_cast<std::uint64_t>(x));
}

template<class Derived, class Interface> class HostObject : public Interface {
public:
    St::tresult PLUGIN_API queryInterface(const St::TUID requested, void** out) override {
        if (out == nullptr) return St::kInvalidArgument;
        *out = nullptr;
        if (St::FUnknownPrivate::iidEqual(requested,St::FUnknown::iid) ||
            St::FUnknownPrivate::iidEqual(requested,Interface::iid)) {
            *out = static_cast<Interface*>(this); ++refs; return St::kResultOk;
        }
        return St::kNoInterface;
    }
    St::uint32 PLUGIN_API addRef() override { return ++refs; }
    St::uint32 PLUGIN_API release() override { return refs == 0 ? 0 : --refs; }
    St::uint32 refs = 1;
};
class HostApp final : public HostObject<HostApp,Vst::IHostApplication> {
public:
    St::tresult PLUGIN_API getName(Vst::String128 name) override {
        constexpr char16_t text[] = u"MusicalQCompiler C162";
        for (std::size_t i=0;i<std::size(text);++i) name[i] = text[i];
        return St::kResultOk;
    }
    St::tresult PLUGIN_API createInstance(St::TUID,St::TUID,void** out) override {
        if (out != nullptr) *out = nullptr;
        return St::kNotImplemented;
    }
};
class ValueQueue final : public HostObject<ValueQueue,Vst::IParamValueQueue> {
public:
    Vst::ParamID PLUGIN_API getParameterId() override { return kGainId; }
    St::int32 PLUGIN_API getPointCount() override { return count; }
    St::tresult PLUGIN_API getPoint(St::int32 index,St::int32& offset,Vst::ParamValue& x) override {
        ++reads;
        if (index != 0 || count != 1) return St::kResultFalse;
        offset = frame; x = normalized; return St::kResultOk;
    }
    St::tresult PLUGIN_API addPoint(St::int32 offset,Vst::ParamValue x,St::int32& index) override {
        if (count != 0) return St::kResultFalse;
        count = 1; frame = offset; normalized = x; index = 0; return St::kResultOk;
    }
    St::int32 count = 0, frame = 0;
    Vst::ParamValue normalized = 0;
    u32 reads = 0;
};
class ParamChanges final : public HostObject<ParamChanges,Vst::IParameterChanges> {
public:
    St::int32 PLUGIN_API getParameterCount() override { return queue.count; }
    Vst::IParamValueQueue* PLUGIN_API getParameterData(St::int32 index) override {
        return index == 0 && queue.count == 1 ? &queue : nullptr;
    }
    Vst::IParamValueQueue* PLUGIN_API addParameterData(const Vst::ParamID& id,St::int32& index) override {
        if (id != kGainId) return nullptr;
        index = 0; return &queue;
    }
    void set(St::int32 frame,double normalized) {
        queue.count = 0; queue.reads = 0;
        St::int32 index = -1;
        require(queue.addPoint(frame,normalized,index) == St::kResultOk && index == 0,"C162 queue construction");
    }
    void clear() { queue.count = 0; queue.frame = 0; queue.normalized = 0; queue.reads = 0; }
    ValueQueue queue;
};

struct ContextFacts {
    ContextFacts() { words.fill(kUnset); words[0]=0; words[1]=0; }
    void observe(const keel::processor::Block& b) noexcept {
        const u32 count = words[1]+1;
        words.fill(0); words[0]=1; words[1]=count; words[2]=b.frames;
        pair(words,3,static_cast<std::uint64_t>(b.position)); words[5]=b.flags;
        words[6]=b.rt != nullptr; words[7]=b.params != nullptr; words[8]=b.transport != nullptr;
        words[35]=b.workers != nullptr;
        if (b.transport == nullptr) return;
        const auto& t=*b.transport;
        const std::array<u32,10> flags{t.hasTempo,t.hasTimeSignature,t.hasPosition,t.hasMusicalPosition,
            t.hasBarPosition,t.hasLoop,t.playing,t.recording,t.looping,t.preroll};
        std::copy(flags.begin(),flags.end(),words.begin()+9);
        real(words,19,t.bpm); words[21]=static_cast<u32>(t.timeSignature.numerator);
        words[22]=static_cast<u32>(t.timeSignature.denominator);
        real(words,23,t.ppqPosition); real(words,25,t.barStartPpq);
        real(words,27,t.loopStartPpq); real(words,29,t.loopEndPpq);
        pair(words,31,static_cast<std::uint64_t>(t.samplePosition)); real(words,33,t.secondsPosition);
    }
    std::array<u32,64> words{};
};
class FormatModel final : public keel::processor::ModelBase {
public:
    FormatModel(const core::Api& api,u32 fp) : inner(api,fp) {}
    static const keel::processor::Spec& spec() {
        require(factorySpec!=nullptr,"C162 immutable Spec binding"); return *factorySpec;
    }
    keel::base::Status configure(const keel::processor::Configure& c) { return inner.configure(c); }
    void reset() noexcept { inner.reset(); }
    void flush(const keel::events::Stream& in,keel::events::Stream& out) noexcept { inner.flush(in,out); }
    keel::processor::ProcessStatus process(keel::processor::Block& block) noexcept {
        context.observe(block);
        // Const observational read after canonical Instance render; inner retains its own getter.
        const auto lane=block.lane(inner.gainIndex);
        laneFacts={1,static_cast<u32>(lane.kind()),lane.frames(),laneFacts[3]+1};
        return inner.process(block);
    }
    core::Model inner;
    ContextFacts context;
    std::array<u32,4> laneFacts{0,kUnset,kUnset,0};
};
const core::Api* factoryApi = nullptr;
std::unique_ptr<keel::processor::Instance> make_instance(const keel::base::NonRealtime& nrt,
                                                       keel::processor::HostLink& host) {
    require(factoryApi != nullptr && factorySpec != nullptr,"C162 immutable factory binding");
    auto instance = keel::processor::Instance::create<FormatModel>(nrt,host,*factoryApi,kFingerprint);
    {
        keel::base::LockGuard lock(instance->controlMutex());
        auto* model = instance->modelAs<FormatModel>();
        require(model != nullptr,"C162 concrete Model");
        model->inner.gainIndex = instance->parameters().indexOf(core::kGain).value_or(kUnset);
        model->inner.bypassIndex = instance->bypassParameter();
        require(model->inner.gainIndex == 0 && model->inner.bypassIndex == 1,"C162 parameter indices");
    }
    return instance;
}

class AudioWorker {
public:
    enum class Command : u32 { Probe,Set,Process,Stop };
    explicit AudioWorker(const keel::base::NonRealtime& nrt) : context_(nrt,{}) {}
    void start() {
        require(!running(),"C162 single worker");
        ready_=CreateEventW(nullptr,FALSE,FALSE,nullptr); done_=CreateEventW(nullptr,FALSE,FALSE,nullptr);
        require(ready_ != nullptr && done_ != nullptr,"C162 worker events");
        thread_=CreateThread(nullptr,0,&entry,this,0,&threadId);
        require(thread_ != nullptr && threadId != GetCurrentThreadId(),"C162 Audio role thread");
    }
    bool running() const { return thread_ != nullptr; }
    void dispatch(Command command) {
        require(running(),"C162 active worker");
        command_=command;
        require(SetEvent(ready_) && WaitForSingleObject(done_,5000)==WAIT_OBJECT_0,"C162 serialized handoff");
    }
    void stop() {
        dispatch(Command::Stop);
        require(WaitForSingleObject(thread_,5000)==WAIT_OBJECT_0,"C162 join Audio role");
        require(CloseHandle(thread_) && CloseHandle(ready_) && CloseHandle(done_),"C162 worker handles");
        thread_=ready_=done_=nullptr;
    }
    std::array<u32,4> probe() {
        if (!running() || instance == nullptr) return {0,kUnset,kUnset,kUnset};
        dispatch(Command::Probe); return audio;
    }
    Vst::IAudioProcessor* processor=nullptr;
    keel::processor::Instance* instance=nullptr;
    Vst::ProcessData* data=nullptr;
    St::TBool setting=0;
    St::tresult result=St::kResultOk;
    u32 before=0,after=0,commands=0,probes=0,processes=0,sets=0;
    DWORD threadId=0;
    std::array<u32,4> audio{0,kUnset,kUnset,kUnset};
private:
    static DWORD WINAPI entry(void* p) { return static_cast<AudioWorker*>(p)->loop(); }
    DWORD loop() {
        for (;;) {
            require(WaitForSingleObject(ready_,5000)==WAIT_OBJECT_0,"C162 worker wait");
            const Command command=command_;
            if (command==Command::Stop) { require(SetEvent(done_),"C162 worker stop signal"); return 0; }
            ++commands; _mm_setcsr(0x1fbf); before=_mm_getcsr();
            if (command==Command::Probe) {
                require(instance != nullptr,"C162 probe Instance");
                audio={0,kUnset,kUnset,kUnset};
                if (instance->isConfigured()) {
                    keel::rt::RealtimeScope scope(context_); ++probes;
                    audio={1,word(instance->pipeline().value(0)),instance->pipeline().loads(),instance->automation().size()};
                }
            } else if (command==Command::Set) {
                require(processor != nullptr,"C162 setProcessing interface");
                ++sets; result=processor->setProcessing(setting);
            } else {
                require(processor != nullptr && data != nullptr,"C162 process interface/data");
                ++processes; result=processor->process(*data);
            }
            after=_mm_getcsr(); require(SetEvent(done_),"C162 worker completion");
        }
    }
    keel::rt::RealtimeThreadContext context_;
    Command command_=Command::Probe;
    HANDLE ready_=nullptr,done_=nullptr,thread_=nullptr;
};

struct GuardedHostAudio {
    u32 left=core::kLeft;
    std::array<float,kCapacity> values{};
    u32 right=core::kRight;
};
struct HostWords {
    std::array<u32,66> input{};
    std::array<u32,66> output{};
};
struct Record {
    std::array<u32,256> meta{};
    std::array<u32,512> lane{};
    core::Snapshot before{},after{};
    HostWords hostBefore{},hostAfter{};
    std::array<u32,64> contextBefore{},contextAfter{};
};
static_assert(sizeof(GuardedHostAudio)==66*4 && sizeof(HostWords)==132*4);
static_assert(sizeof(Record)==6308*4 && alignof(Record)==4 && std::is_trivially_copyable_v<Record>);
static_assert(offsetof(Record,lane)==256*4 && offsetof(Record,before)==768*4);
static_assert(offsetof(Record,after)==3342*4 && offsetof(Record,hostBefore)==5916*4);
static_assert(offsetof(Record,hostAfter)==6048*4 && offsetof(Record,contextBefore)==6180*4);
static_assert(offsetof(Record,contextAfter)==6244*4);
static_assert(kRecords*sizeof(Record)+256==454432);
static_assert(kMaxRecords*sizeof(Record)+256==605824);
static_assert(kMaxRecords*sizeof(Record)+256+8192==614016 && 614016<2*1024*1024);

void preflight(const core::Api& api,std::uint64_t imageBytes,Policy policy) {
    std::array<u32,14> ordinary{}; std::array<u32,7> events{};
    ordinary.fill(kPoison); events.fill(kPoison);
    ordinary.front()=events.front()=core::kLeft; ordinary.back()=events.back()=core::kRight;
    std::array<u32,64> h{};
    h[0]=0x32363143;h[1]=0x3254554f;h[2]=2;h[3]=64;h[4]=sizeof(Record)/4;h[5]=kMaxRecords;
    h[6]=512;h[7]=kFingerprint;h[8]=24;pair(h,9,imageBytes);
    h[12]=_mm_getcsr();h[11]=api.query(ordinary.data()+1,48);h[13]=_mm_getcsr();
    h[15]=_mm_getcsr();h[14]=api.queryEvents(events.data()+1,20);h[16]=_mm_getcsr();
    h[17]=KEEL_GUARDED;h[18]=KEEL_CHECKS_ENABLED;h[19]=_mm_getcsr();
    std::copy(ordinary.begin(),ordinary.end(),h.begin()+20);
    std::copy(events.begin(),events.end(),h.begin()+34);
    h[41]=kCapacity;h[42]=kRecords;h[43]=2;h[44]=6;h[45]=3;h[46]=1;h[47]=kGainId;h[48]=kBypassId;
    h[49]=2574;h[50]=132;h[51]=64;h[52]=256;h[53]=5;h[54]=3;h[55]=1;h[56]=1;
    pair(h,57,keel::base::guard::totalViolations());h[59]=keel::base::rtreg::registeredCount();
    const auto& spec=selected_spec(policy);const auto& limits=spec.processingLimits;
    require(limits.enabled && limits.minSampleRate==kRate && limits.maxSampleRate==kRate &&
            limits.maxFrames==kCapacity,"C162 fixed processing limits");
    h[60]=static_cast<u32>(spec.automationPolicy);h[61]=limits.enabled?1u:0u;
    h[62]=static_cast<u32>(limits.minSampleRate);h[63]=kProviderTag;
    write_bytes(h.data(),sizeof(h));
    constexpr std::array<u32,12> expected{1,48,24,4,1,1,1,4096,0,0,8000,192000};
    constexpr std::array<u32,5> eventExpected{1,20,12,4,4096};
    bool ok=h[11]==0 && h[14]==0 && h[12]==h[13] && h[15]==h[16] &&
        ordinary.front()==core::kLeft && ordinary.back()==core::kRight &&
        events.front()==core::kLeft && events.back()==core::kRight;
    for (std::size_t i=0;i<expected.size();++i) ok=ok && ordinary[i+1]==expected[i];
    for (std::size_t i=0;i<eventExpected.size();++i) ok=ok && events[i+1]==eventExpected[i];
    require(ok,"C162 guarded ABI queries");
}

class Fixture {
public:
    Fixture(const keel::base::NonRealtime& nrt,const core::Api& api,Policy selected)
        : policy(selected),worker(nrt) {
        require(factoryApi==nullptr && factorySpec==nullptr,"C162 exclusive binding");
        factorySpec=&selected_spec(policy);factoryApi=&api;
        mainThread=GetCurrentThreadId(); attachedBase=fv::detail::attachedOnThisThread();
        tickingBase=fv::detail::tickingOnThisThread()?1u:0u;
        require(attachedBase==0 && tickingBase==0,"C162 clean MainThread baseline");
        definition.spec=&FormatModel::spec(); definition.create=&make_instance;
        definition.versionText="0.1.0";definition.subCategories="Fx";
        constexpr std::array<char,16> id{'M','Q','C','1','6','2','H','e','a','d','l','e','s','s','0','1'};
        std::copy(id.begin(),id.end(),definition.classId);
        input.values.fill(value(kPoison));output.values.fill(value(kPoison));
        inPointer=input.values.data();outPointer=output.values.data();
        inBus.numChannels=1;inBus.channelBuffers32=&inPointer;
        outBus.numChannels=1;outBus.channelBuffers32=&outPointer;
        data.processMode=Vst::kRealtime;data.symbolicSampleSize=Vst::kSample32;
        data.numInputs=1;data.numOutputs=1;data.inputs=&inBus;data.outputs=&outBus;
        data.inputParameterChanges=&changes;
    }
    void run() {
        {
            auto r=begin(1);factory=fv::createFactory(definition);
            require(factory!=nullptr && factory->countClasses()==1,"C162 factory class");
            const auto result=factory->createInstance(definition.classId,Vst::IComponent::iid,
                                                      reinterpret_cast<void**>(&component));
            r.meta[4]=static_cast<u32>(result);
            require(result==St::kResultOk && component!=nullptr,"C162 actual factory createInstance");
            require(component->queryInterface(Vst::IAudioProcessor::iid,reinterpret_cast<void**>(&processor))==St::kResultOk &&
                component->queryInterface(Vst::IEditController::iid,reinterpret_cast<void**>(&controller))==St::kResultOk,
                "C162 SDK interfaces");
            instance=fv::instanceOf(component);require(instance!=nullptr,"C162 real Instance");
            {keel::base::LockGuard lock(instance->controlMutex());model=instance->modelAs<FormatModel>();}
            require(model!=nullptr,"C162 real wrapped Model");available=true;
            worker.processor=processor;worker.instance=instance;worker.start();
            Vst::ParameterInfo gain{},bypass{};
            mapping[0]=static_cast<u32>(controller->getParameterCount());
            mapping[1]=static_cast<u32>(controller->getParameterInfo(0,gain));
            mapping[2]=gain.id;mapping[3]=static_cast<u32>(gain.stepCount);mapping[4]=static_cast<u32>(gain.flags);
            real(mapping,5,gain.defaultNormalizedValue);
            real(mapping,7,controller->normalizedParamToPlain(gain.id,0.25));
            real(mapping,9,controller->plainParamToNormalized(gain.id,1.5));
            mapping[11]=static_cast<u32>(controller->getParameterInfo(1,bypass));mapping[12]=bypass.id;
            check(mapping[0]==2 && mapping[1]==0 && gain.id==kGainId && gain.stepCount==0 &&
                gain.defaultNormalizedValue==0.25 && mapping[11]==0 && bypass.id==kBypassId &&
                controller->normalizedParamToPlain(gain.id,0.25)==0.5 &&
                controller->plainParamToNormalized(gain.id,1.5)==0.75,"SDK mapping versus Native index");
            finish(r);
        }
        {auto r=begin(2);r.meta[4]=static_cast<u32>(component->initialize(&host));finish(r);}
        audio_set(3,1,St::kResultFalse);
        process(4,1,0,nullptr,0,0,St::kResultFalse);
        {
            auto r=begin(5);
            Vst::ProcessSetup setup{Vst::kRealtime,Vst::kSample32,kCapacity,kRate};
            r.meta[160]=model->inner.configures;
            r.meta[4]=static_cast<u32>(processor->setupProcessing(setup));
            real(r.meta,150,setup.sampleRate);r.meta[152]=static_cast<u32>(setup.maxSamplesPerBlock);
            setup.sampleRate=kRefusedRate;
            real(r.meta,153,setup.sampleRate);r.meta[155]=static_cast<u32>(setup.maxSamplesPerBlock);
            r.meta[148]=static_cast<u32>(processor->setupProcessing(setup));
            setup.sampleRate=kRate;setup.maxSamplesPerBlock=kCapacity+1;
            real(r.meta,156,setup.sampleRate);r.meta[158]=static_cast<u32>(setup.maxSamplesPerBlock);
            r.meta[149]=static_cast<u32>(processor->setupProcessing(setup));r.meta[159]=3;
            r.meta[161]=model->inner.configures;
            const auto after=model->inner.snapshot();
            r.meta[162]=r.before.state==after.state && r.before.input==after.input &&
                r.before.output==after.output && r.before.events==after.events;
            check(r.meta[148]==static_cast<u32>(St::kResultFalse) &&
                  r.meta[149]==static_cast<u32>(St::kResultFalse),"binary64 rate and capacity refusal");
            check(r.meta[160]==0 && r.meta[161]==0 && r.meta[162]==1,
                  "setup probes leave Model and Native storage untouched");
            finish(r);
        }
        {auto r=begin(6);defaultNormalized=controller->getParamNormalized(kGainId);
         check(defaultNormalized==0.25,"initial SDK normalized default");finish(r);}
        {auto r=begin(7);r.meta[5]=1;r.meta[4]=static_cast<u32>(component->setActive(1));finish(r);}
        audio_set(8,1,St::kResultOk);
        Vst::ProcessContext initial{};
        initial.state=Vst::ProcessContext::kContTimeValid | Vst::ProcessContext::kTempoValid |
            Vst::ProcessContext::kTimeSigValid | Vst::ProcessContext::kProjectTimeMusicValid |
            Vst::ProcessContext::kBarPositionValid | Vst::ProcessContext::kCycleValid |
            Vst::ProcessContext::kPlaying | Vst::ProcessContext::kRecording | Vst::ProcessContext::kCycleActive;
        initial.sampleRate=48000;initial.projectTimeSamples=48000;initial.continousTimeSamples=0;
        initial.tempo=96;initial.timeSigNumerator=3;initial.timeSigDenominator=4;
        initial.projectTimeMusic=2.5;initial.barPositionMusic=2;initial.cycleStartMusic=2;initial.cycleEndMusic=4;
        process(9,4,0,&initial,3,0.75,St::kResultOk);
        {auto r=begin(10);fv::pumpMainThread(component);finish(r);}
        process(11,1,4,nullptr,0,0,St::kResultOk);
        process(12,0,5,nullptr,0,0.125,St::kResultOk,true);
        Vst::ProcessContext final{};
        final.state=0;final.sampleRate=48000;final.projectTimeSamples=96000;final.continousTimeSamples=1000;
        final.tempo=999;final.timeSigNumerator=13;final.timeSigDenominator=7;
        final.projectTimeMusic=9;final.barPositionMusic=8;final.cycleStartMusic=8;final.cycleEndMusic=16;
        process(13,1,5,&final,0,0,St::kResultOk);
        {
            auto r=begin(14);worker.setting=0;worker.dispatch(AudioWorker::Command::Set);
            worker_result(r);worker.stop();finish(r);
        }
        {auto r=begin(15);r.meta[4]=static_cast<u32>(component->setActive(0));finish(r);}
        {auto r=begin(16);r.meta[5]=1;{keel::base::LockGuard lock(instance->controlMutex());model->inner.release();}
         finish(r);}
        {auto r=begin(17);r.meta[4]=static_cast<u32>(component->terminate());available=false;finish(r);}
        {
            auto r=begin(18);
            r.meta[124]=controller->release();controller=nullptr;
            r.meta[125]=processor->release();processor=nullptr;
            r.meta[126]=component->release();component=nullptr;instance=nullptr;model=nullptr;
            r.meta[127]=factory->release();factory=nullptr;factoryApi=nullptr;factorySpec=nullptr;
            check(r.meta[124]==2 && r.meta[125]==1 && r.meta[126]==0 && r.meta[127]==0,"balanced COM references");
            check(host.refs==1 && !worker.running(),"borrowed host and joined worker");
            check(positiveFrames==6 && positiveCalls==3 && zeros==1 && worker.processes==5 && worker.sets==3,
                  "finite format callback census");
            check(policy==Policy::PointTargets?(stepMatches==6 && curveMatches==0):
                  (stepMatches==0 && curveMatches==6),"fixed policy literal trajectory");
            finish(r);
        }
        require(records==kRecords,"C162 exact record census");
    }
private:
    HostWords host_words() const {
        return {std::bit_cast<std::array<u32,66>>(input),std::bit_cast<std::array<u32,66>>(output)};
    }
    std::array<u32,8> control() {
        if (!available) return {0,kUnset,kUnset,kUnset,kUnset,kUnset,kUnset,kUnset};
        keel::base::LockGuard lock(instance->controlMutex());
        const auto& v=instance->values();const auto& m=model->inner;
        return {1,word(v.get(m.gainIndex)),word(v.get(m.bypassIndex)),v.loadsPublished(),instance->engine(),
            static_cast<u32>(instance->lifecycle()),v.inBatch()?1u:0u,v.gestureActive(m.gainIndex)?1u:0u};
    }
    std::array<u32,24> model_words() const {
        std::array<u32,24> a{};a.fill(kUnset);if (!available) return a;
        const auto& m=model->inner;
        return {m.raw,m.adapterStatus,m.eventCount,m.calls,m.configures,m.resets,m.flushes,m.setStatus,
            m.mxBefore,m.mxAfter,m.syncWord,m.setMxBefore,m.setMxAfter,m.failed?1u:0u,m.prepared?1u:0u,
            m.callbackInputEqual,m.callbackOverlap,m.gainIndex,m.bypassIndex,m.capacity,0,0,0,0};
    }
    void observation(Record& r,bool after) {
        auto& native=after?r.after:r.before;auto& context=after?r.contextAfter:r.contextBefore;
        const auto c=control();const auto a=available?worker.probe():std::array<u32,4>{0,kUnset,kUnset,kUnset};
        if (available) {native=model->inner.snapshot();context=model->context.words;}
        else {native.state.fill(kUnset);native.input.fill(kUnset);native.output.fill(kUnset);
              native.events.fill(kUnset);context.fill(kUnset);}
        std::copy(c.begin(),c.end(),r.meta.begin()+(after?56:48));
        std::copy(a.begin(),a.end(),r.meta.begin()+(after?68:64));
        const auto m=model_words();std::copy(m.begin(),m.end(),r.meta.begin()+(after?72:96));
        if (after) r.hostAfter=host_words();else r.hostBefore=host_words();
        const auto lane=available?model->laneFacts:std::array<u32,4>{0,kUnset,kUnset,kUnset};
        std::copy(lane.begin(),lane.end(),r.meta.begin()+(after?226:222));
        r.meta[after?12:11]=available?1u:0u;r.meta[after?14:13]=worker.running()?1u:0u;
    }
    Record begin(u32 kind,u32 frames=0,u32 position=0) {
        require(records<kMaxRecords && GetCurrentThreadId()==mainThread,"C162 bounded main control");
        Record r;r.meta[0]=kind;r.meta[1]=records+1;r.meta[2]=frames;r.meta[3]=position;
        r.meta[4]=kUnset;r.meta[18]=kUnset;
        for (u32 i=124;i<128;++i) r.meta[i]=kUnset;
        observation(r,false);_mm_setcsr(0x1f80);r.meta[7]=_mm_getcsr();return r;
    }
    void finish(Record& r) {
        if (r.meta[6]==0) r.meta[8]=_mm_getcsr();
        observation(r,true);
        if (available) r.lane=model->inner.laneWords;else r.lane.fill(kUnset);
        r.meta[9]=failures;r.meta[10]=checks;r.meta[21]=kGainId;r.meta[22]=kBypassId;
        r.meta[23]=0;r.meta[24]=kCapacity;r.meta[25]=attachedBase;r.meta[26]=tickingBase;
        r.meta[27]=fv::detail::attachedOnThisThread();r.meta[28]=fv::detail::tickingOnThisThread()?1u:0u;
        r.meta[29]=worker.threadId!=0 && worker.threadId!=mainThread;r.meta[30]=host.refs;
        r.meta[31]=positiveFrames;std::copy(mapping.begin(),mapping.end(),r.meta.begin()+32);
        r.meta[45]=GetCurrentThreadId()==mainThread;
        real(r.meta,46,defaultNormalized);
        r.meta[120]=worker.commands;r.meta[121]=worker.probes;r.meta[122]=worker.processes;r.meta[123]=worker.sets;
        for (std::size_t i=0;i<6;++i) {
            r.meta[176+i]=word(kStepOutput[i]);r.meta[182+i]=word(kCurveOutput[i]);
            r.meta[188+i]=word(kStepGain[i]);r.meta[194+i]=word(kCurveGain[i]);
        }
        r.meta[200]=positiveFrames==6?(curveMatches==6?1u:0u):kUnset;
        r.meta[201]=stepMatches;r.meta[202]=curveMatches;r.meta[203]=positiveCalls;r.meta[204]=zeros;
        r.meta[205]=changes.queue.reads;r.meta[206]=changes.refs;r.meta[207]=changes.queue.refs;
        pair(r.meta,208,keel::base::guard::totalViolations());
        for (u32 i=0;i<static_cast<u32>(keel::base::guard::Violation::Count);++i)
            pair(r.meta,210+i*2,keel::base::guard::violationCount(static_cast<keel::base::guard::Violation>(i)));
        r.meta[220]=keel::base::rtreg::registeredCount();
        r.meta[221]=keel::base::rtreg::isCurrentThreadRealtime()?1u:0u;
        check(input.left==core::kLeft && input.right==core::kRight && output.left==core::kLeft &&
              output.right==core::kRight,"Host guard words");
        if (r.meta[4]!=kUnset) check(r.meta[4]==static_cast<u32>((r.meta[0]==3 || r.meta[0]==4)?St::kResultFalse:St::kResultOk),
                                    "exact SDK lifecycle status");
        if (available) check(!model->inner.failed,"inner Native failure flag");
        check(keel::base::guard::totalViolations()==0 && r.meta[220]==0 && r.meta[221]==0,
              "observed guard counters and closed realtime scopes");
        check(r.meta[27]==((r.meta[0]>=2 && r.meta[0]<17)?attachedBase+1:attachedBase),"MainThread client count");
        check(r.meta[28]==((r.meta[0]>=2 && r.meta[0]<17)?1u:tickingBase),"MainThread timer lifecycle");
        r.meta[9]=failures;r.meta[10]=checks;++records;
        write_bytes(&r,sizeof(r));
    }
    void worker_result(Record& r) {
        r.meta[4]=static_cast<u32>(worker.result);r.meta[6]=1;r.meta[7]=worker.before;r.meta[8]=worker.after;
    }
    void audio_set(u32 kind,St::TBool setting,St::tresult expected) {
        auto r=begin(kind);worker.setting=setting;worker.dispatch(AudioWorker::Command::Set);worker_result(r);
        check(worker.result==expected,"setProcessing role/status");finish(r);
    }
    static void incoming(std::array<u32,256>& m,const Vst::ProcessContext* c) {
        if (c==nullptr) return;
        m[128]=1;m[129]=c->state;real(m,130,c->sampleRate);
        pair(m,132,static_cast<std::uint64_t>(c->projectTimeSamples));
        pair(m,134,static_cast<std::uint64_t>(c->continousTimeSamples));
        real(m,136,c->tempo);m[138]=static_cast<u32>(c->timeSigNumerator);m[139]=static_cast<u32>(c->timeSigDenominator);
        real(m,140,c->projectTimeMusic);real(m,142,c->barPositionMusic);
        real(m,144,c->cycleStartMusic);real(m,146,c->cycleEndMusic);
    }
    void process(u32 kind,u32 frames,u32 position,Vst::ProcessContext* context,St::int32 offset,
                 double normalized,St::tresult expected,bool zeroQueue=false) {
        if (frames!=0) {output.values.fill(value(kPoison));input.values.fill(value(kPoison));
            for (u32 i=0;i<frames;++i) input.values[i]=1;}
        changes.clear();if (kind==9 || zeroQueue) changes.set(offset,normalized);
        data.numSamples=static_cast<St::int32>(frames);data.processContext=context;
        inBus.silenceFlags=0;outBus.silenceFlags=0;
        auto r=begin(kind,frames,position);incoming(r.meta,context);
        r.meta[15]=context!=nullptr;r.meta[16]=context==nullptr?0:context->state;
        r.meta[17]=static_cast<u32>(changes.queue.count);
        if (changes.queue.count!=0) {r.meta[18]=static_cast<u32>(offset);real(r.meta,19,normalized);}
        r.meta[5]=(kind==9 || kind==11 || kind==13)?1u:0u;
        const auto previous=r.before;
        worker.data=&data;worker.dispatch(AudioWorker::Command::Process);worker_result(r);
        check(worker.result==expected,"process SDK result");
        if (expected==St::kResultOk && frames!=0) {
            ++positiveCalls;
            for (u32 i=0;i<frames;++i) {
                const auto& expectedOutput=policy==Policy::PointTargets?kStepOutput:kCurveOutput;
                const auto& expectedGain=policy==Policy::PointTargets?kStepGain:kCurveGain;
                check(word(output.values[i])==word(expectedOutput[positiveFrames+i]),"independent dyadic output");
                check(model->inner.laneWords[i]==word(expectedGain[positiveFrames+i]),"independent dyadic Lane");
                stepMatches+=word(output.values[i])==word(kStepOutput[positiveFrames+i]);
                curveMatches+=word(output.values[i])==word(kCurveOutput[positiveFrames+i]);
            }
            positiveFrames+=frames;
            check(model->context.words[1]==positiveCalls && model->context.words[2]==frames &&
                  model->context.words[3]==position && model->context.words[4]==0,"fresh Block context");
            check(model->inner.callbackInputEqual==0 && model->inner.callbackOverlap==0,"positive callback separation");
            const u32 expectedKind=policy==Policy::NormalizedHostCurves?2u:(kind==11?0u:1u);
            check(model->laneFacts==std::array<u32,4>{1,expectedKind,frames,positiveCalls},
                  "actual canonical Lane kind and frames");
            // Prospective exact word: admit actual budget/FP instruction ordering before execution.
            const u32 expectedMx=policy==Policy::NormalizedHostCurves?0x1fa0u:0x9fffu;
            check(model->inner.mxBefore==expectedMx && model->inner.mxAfter==expectedMx,
                  "policy-specific nested Native MXCSR");
        } else {
            if (expected==St::kResultOk) ++zeros;
            const auto after=model->inner.snapshot();
            check(previous.state==after.state && previous.input==after.input && previous.output==after.output &&
                  previous.events==after.events,"zero or inactive retains full Native storage");
            check(r.hostBefore.input==host_words().input && r.hostBefore.output==host_words().output,
                  "zero or inactive preserves caller audio");
        }
        if (expected==St::kResultOk && frames==0) {
            const u32 expectedMx=policy==Policy::NormalizedHostCurves?0x1f80u:0x9fffu;
            check(model->inner.mxBefore==expectedMx && model->inner.mxAfter==expectedMx &&
                  model->inner.raw==kUnset,"flush scope is current but Native return is unset");
        }
        check(worker.before==0x1fbfu && worker.after==0x1fbfu,"complete Audio caller MXCSR restoration");
        for (u32 i=frames;i<kCapacity;++i) check(word(output.values[i])==
            (frames==0?r.hostBefore.output[i+1]:kPoison),"complete Host output tail");
        finish(r);
    }
    const Policy policy;
    AudioWorker worker;
    fv::Definition definition;
    HostApp host;
    St::IPluginFactory* factory=nullptr;
    Vst::IComponent* component=nullptr;
    Vst::IAudioProcessor* processor=nullptr;
    Vst::IEditController* controller=nullptr;
    keel::processor::Instance* instance=nullptr;
    FormatModel* model=nullptr;
    bool available=false;
    u32 mainThread=0,attachedBase=0,tickingBase=0;
    u32 positiveFrames=0,positiveCalls=0,zeros=0,stepMatches=0,curveMatches=0;
    double defaultNormalized=0;
    std::array<u32,13> mapping{};
    GuardedHostAudio input,output;
    float* inPointer=nullptr;
    float* outPointer=nullptr;
    Vst::AudioBusBuffers inBus{},outBus{};
    Vst::ProcessData data{};
    ParamChanges changes;
};
}

int wmain(int argc,wchar_t** argv) {
    const u32 initial=_mm_getcsr();_mm_setcsr(0x1f80);
    std::array<unsigned char,32> digest{};std::uint64_t bytes=0,fingerprint=0;
    Policy policy=Policy::PointTargets;
    if (argc!=6 || !core::absolute_path(argv[1]) || !core::digest_words(argv[2],digest) ||
        !core::decimal(argv[3],bytes) || bytes!=5632 || !core::decimal(argv[4],fingerprint) || fingerprint!=kFingerprint ||
        !parse_policy(argv[5],policy))
        core::stop("C162 arguments ABSOLUTE_DLL SHA256 BYTES FINGERPRINT point|curves",2);
    core::HeldModule module;module.open(argv[1],digest,bytes);_mm_setcsr(0x1f80);
    preflight(module.api,bytes,policy);
    {keel::base::NonRealtime nrt;Fixture fixture(nrt,module.api,policy);fixture.run();}
    module.close();_mm_setcsr(initial);return failures==0?0:1;
}
