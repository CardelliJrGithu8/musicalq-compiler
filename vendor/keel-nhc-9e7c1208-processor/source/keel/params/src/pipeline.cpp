#include <keel/params/pipeline.hpp>

#include <keel/base/assert.hpp>
#include <keel/rt/native_float_scope.hpp>

#include <cmath>
#include <cstddef>
#include <limits>

namespace keel::params {
namespace {

/// floor(a / b) for b > 0, exact for negative a.
[[nodiscard]] constexpr std::int64_t floorDiv(std::int64_t a, std::int64_t b) noexcept {
    std::int64_t quotient = a / b;
    if ((a % b != 0) && (a < 0)) {
        --quotient;
    }
    return quotient;
}

/// Smallest multiple of `interval` that is >= position.
[[nodiscard]] constexpr std::int64_t firstTickAtOrAfter(std::int64_t position, std::int64_t interval) noexcept {
    return floorDiv(position + interval - 1, interval) * interval;
}

/// The smoothing a parameter actually gets: a stepped mapping never glides, and a non-positive
/// time is None by another name.
[[nodiscard]] Smoothing effectiveSmoothing(const Spec& spec) noexcept {
    if (spec.mapping.isStepped()) {
        return Smoothing::None;
    }
    if (!(spec.smoothing.seconds > 0.0f)) {
        return Smoothing::None;
    }
    return spec.smoothing.kind;
}

[[nodiscard]] float legalPlain(const Mapping& mapping, float plain) noexcept {
    return mapping.isStepped() ? mapping.plainOfStep(mapping.stepOfPlain(plain)) : mapping.clampPlain(plain);
}

[[nodiscard]] float slewToward(float value, float target, float step) noexcept {
    const float delta = target - value;
    if (delta > step) {
        return value + step;
    }
    if (delta < -step) {
        return value - step;
    }
    return target;
}

} // namespace

// ---- Construction / lifecycle --------------------------------------------------------------------

Pipeline::Pipeline(ValueStore& store) : store_(&store), count_(store.size()) {}

Pipeline::~Pipeline() = default;

base::Status Pipeline::prepare(const base::NonRealtime& nrt, const PipelineConfig& config) {
    rt::NativeFloatScope normalizedFloat(config.normalizedHostCurves);
    if (!config.isValid()) {
        return base::baseError(base::BaseError::InvalidArgument,
                               "Pipeline::prepare: sample rate, block size, control interval or note slots invalid");
    }
    if (config.normalizedHostCurves) {
        if (!rt::NativeFloatScope::supported() || config.automationCapacity > static_cast<std::uint32_t>((std::numeric_limits<std::int32_t>::max)())) {
            return base::baseError(base::BaseError::Unsupported, "normalized host curves require a supported floating-point target and bounded point indices");
        }
        for (const Spec& spec : table().descriptors()) {
            if (!hasFlag(spec, BypassParameter) && !supportsNormalizedHostCurve(spec)) {
                return base::baseError(base::BaseError::Unsupported, "normalized host curves require linear continuous unsmoothed global parameters without modulation");
            }
        }
        const auto ticks = static_cast<std::uint64_t>(config.maxFrames) / config.controlInterval + 2u;
        if (ticks > (std::numeric_limits<std::uint32_t>::max)() ||
            static_cast<std::uint64_t>(config.noteSlots) * ticks > noteRuns_.max_size()) {
            return base::baseError(base::BaseError::Capacity, "normalized host preparation exceeds its addressable run domain");
        }
    }
    std::vector<std::uint32_t> oldRevisions;
    std::vector<double> oldCarries;
    std::vector<float> oldTargets;
    if (config.normalizedHostCurves && prepared_ && config_.normalizedHostCurves) {
        oldRevisions.reserve(count_);
        oldCarries.reserve(count_);
        oldTargets.reserve(count_);
        for (const Slot& slot : slots_) {
            oldRevisions.push_back(slot.normalizedRevision);
            oldCarries.push_back(slot.normalizedCarry);
            oldTargets.push_back(slot.target);
        }
    }
    config_ = config;
    const std::uint32_t n = count_;
    slots_.assign(n, Slot{});
    tickRuns_ = config.maxFrames / config.controlInterval + 2;
    active_.clear();
    active_.reserve(n);
    scratch_.assign(n, 0.0f);
    controlScratch_.assign(config.normalizedHostCurves ? n : 0u, 0.0f);
    revisionScratch_.assign(config.normalizedHostCurves ? n : 0u, 0u);
    notes_.assign(config.noteSlots, NoteSlot{});
    noteRuns_.assign(static_cast<std::size_t>(config.noteSlots) * tickRuns_, Run{});
    inbox_.emplace(nrt, n, config.automationCapacity);
    modulation_.emplace(nrt, n);

    lastSequence_ = store_->sequence_.load(std::memory_order_acquire); // before the values, as in reset()
    loads_ = store_->loads_.load(std::memory_order_acquire);
    if (config.normalizedHostCurves) {
        lastSequence_ -= 2u;
        if (!store_->copyValuesAndControlIfChanged(scratch_.data(), controlScratch_.data(), revisionScratch_.data(), lastSequence_, loads_)) {
            prepared_ = false;
            return base::baseError(base::BaseError::Busy, "normalized host curve preparation overlapped a control publication");
        }
    }
    std::uint32_t runTotal = 0;
    std::size_t normalizedTotal = 0;
    for (std::uint32_t i = 0; i < n; ++i) {
        Slot& slot = slots_[i];
        const Spec& spec = table().at(i);
        slot.mapping = spec.mapping;
        slot.flags = spec.flags;
        slot.normalizedCurve = config.normalizedHostCurves && !hasFlag(spec, BypassParameter);
        slot.kind = effectiveSmoothing(spec);
        // A smoothed parameter's points are targets its smoother reaches over ticks, and a PerNote
        // parameter's notes' lanes change at ticks: both keep the grid (ADR-0007, amended 2026-10-09).
        slot.stepsAtFrame = slot.kind == Smoothing::None && (slot.flags & static_cast<std::uint32_t>(PerNote)) == 0u;
        slot.seconds = spec.smoothing.seconds;
        configureSlot(slot);
        slot.target = store_->values_[i].load(std::memory_order_relaxed);
        if (slot.normalizedCurve) {
            slot.normalizedRevision = revisionScratch_[i];
            const bool oldAccepted = oldRevisions.size() == n && oldRevisions[i] == slot.normalizedRevision;
            slot.target = oldAccepted ? oldTargets[i] : controlScratch_[i];
            if (oldRevisions.empty()) {
                slot.target = scratch_[i];
            }
            slot.normalizedSampleBegin = normalizedTotal;
            if (config.maxFrames > normalizedSamples_.max_size() - normalizedTotal) {
                prepared_ = false;
                return base::baseError(base::BaseError::Capacity, "normalized host sample storage exceeds its addressable domain");
            }
            normalizedTotal += config.maxFrames;
        }
        slot.hostMod = 0.0f;
        snapSlot(slot);
        if (slot.normalizedCurve && oldRevisions.size() == n && oldRevisions[i] == slot.normalizedRevision) {
            slot.normalizedCarry = oldCarries[i];
        }
        // Room for one run per tick and two more, and for the steps of a parameter that takes them:
        // the rest pay nothing for steps they cannot take.
        slot.runBegin = runTotal;
        if (slot.normalizedCurve) {
            slot.runCapacity = 0;
        } else {
            const auto capacity = static_cast<std::uint64_t>(tickRuns_) + (slot.stepsAtFrame ? kStepsPerBlock : 0u);
            if (config.normalizedHostCurves && capacity > (std::numeric_limits<std::uint32_t>::max)() - runTotal) {
                prepared_ = false;
                return base::baseError(base::BaseError::Capacity, "normalized host preparation exceeds its addressable run domain");
            }
            slot.runCapacity = static_cast<std::uint32_t>(capacity);
        }
        runTotal += slot.runCapacity;
    }
    runs_.assign(runTotal, Run{});
    normalizedSamples_.assign(normalizedTotal, 0.0f);
    normalizedPoints_.assign(config.normalizedHostCurves ? config.automationCapacity : 0u, NormalizedPoint{});
    normalizedNext_.assign(normalizedPoints_.size(), AutomationInbox::kNone);
    normalizedHead_.assign(config.normalizedHostCurves ? n : 0u, AutomationInbox::kNone);
    normalizedTail_.assign(normalizedHead_.size(), AutomationInbox::kNone);
    normalizedLastFrame_.assign(normalizedHead_.size(), 0);
    normalizedSeen_.assign(normalizedHead_.size(), 0);
    discardNormalizedPoints();
    blockIndex_ = 0;
    blockStart_ = 0;
    frames_ = 0;
    prepared_ = true;
    return base::Status::success();
}

void Pipeline::reset() noexcept {
    if (!prepared_) {
        return;
    }
    rt::NativeFloatScope normalizedFloat(config_.normalizedHostCurves);
    if (config_.normalizedHostCurves) {
        lastSequence_ = store_->sequence_.load(std::memory_order_acquire) - 2u;
        refreshFromStore();
    }
    // A CLAP host resets on the audio thread, so a load may be publishing while this runs. The
    // sequence is read first: a publish that lands during the reads below then leaves it different,
    // and the next render copies the whole set through the seqlock instead of keeping a torn one
    // (the values used to be read first, which could keep one). The load count comes next, and the
    // store publishes it after the values it counts, so it never runs ahead of them (Block::loads).
    if (!config_.normalizedHostCurves) {
        lastSequence_ = store_->sequence_.load(std::memory_order_acquire);
        loads_ = store_->loads_.load(std::memory_order_acquire);
    }
    for (std::uint32_t i = 0; i < count_; ++i) {
        Slot& slot = slots_[i];
        if (!slot.normalizedCurve) {
            slot.target = store_->values_[i].load(std::memory_order_relaxed);
        }
        slot.hostMod = 0.0f;
        slot.notes = 0;
        snapSlot(slot);
    }
    active_.clear();
    inbox_->clear();
    modulation_->clear();
    for (NoteSlot& note : notes_) {
        note.used = false;
    }
    frames_ = 0;
    discardNormalizedPoints();
}

// ---- Per-slot helpers ----------------------------------------------------------------------------

void Pipeline::configureSlot(Slot& slot) noexcept {
    const auto interval = static_cast<dsp::Frames>(config_.controlInterval);
    slot.exp.configure(slot.seconds, config_.sampleRate, interval);
    slot.ramp.configure(slot.seconds, config_.sampleRate, interval);
    const double ticksForFullRange = static_cast<double>(slot.seconds) * config_.sampleRate / config_.controlInterval;
    slot.slewStep = ticksForFullRange > 0.0 ? static_cast<float>(1.0 / ticksForFullRange) : 1.0f;
}

void Pipeline::snapSlot(Slot& slot) noexcept {
    slot.targetN = slot.mapping.toNormalized(slot.target);
    slot.valueN = slot.targetN;
    slot.predictedN = slot.targetN;
    slot.exp.snap(slot.targetN);
    slot.ramp.snap(slot.targetN);
    slot.slewValue = slot.targetN;
    slot.hasLastTick = false;
    slot.hasPendingValue = false;
    slot.hasPendingHostMod = false;
    slot.constant = finalPlain(slot, slot.targetN, 0.0f, slot.hostMod);
    slot.segFrom = slot.constant;
    slot.segTo = slot.constant;
    slot.lastFinal = slot.constant;
    slot.lastMod = 0.0f;
    slot.runCount = 0;
    slot.cursor = AutomationInbox::kNone;
    slot.active = false;
    slot.touchedThisBlock = false;
    slot.changed = true; // the first block after prepare/reset reports every parameter
    if (slot.normalizedCurve) {
        slot.normalizedCarry = slot.mapping.linearNormalized64(slot.target);
    }
    slot.normalizedSamplesReady = false;
}

base::Status Pipeline::stageNormalizedPoints(std::span<const NormalizedPoint> points, Frames frames) noexcept {
    discardNormalizedPoints();
    if (!prepared_ || !config_.normalizedHostCurves) {
        return base::baseError(base::BaseError::NotPrepared, "normalized host curves are not prepared");
    }
    rt::NativeFloatScope normalizedFloat;
    if (frames > config_.maxFrames || points.size() > normalizedPoints_.size()) {
        return base::baseError(base::BaseError::Capacity, "normalized host curve block or point capacity exceeded");
    }
    for (auto& seen : normalizedSeen_) {
        seen = 0;
    }
    for (const NormalizedPoint& point : points) {
        if (point.param >= count_ || !slots_[point.param].normalizedCurve ||
            !std::isfinite(point.normalized) || point.normalized < 0.0 || point.normalized > 1.0 ||
            (frames == 0 ? point.frame != 0 : point.frame >= frames)) {
            return base::baseError(base::BaseError::InvalidArgument, "invalid normalized host curve point");
        }
        if (normalizedSeen_[point.param] != 0 && point.frame < normalizedLastFrame_[point.param]) {
            return base::baseError(base::BaseError::InvalidArgument, "normalized host curve points must be ordered per parameter");
        }
        normalizedSeen_[point.param] = 1;
        normalizedLastFrame_[point.param] = point.frame;
    }
    for (const NormalizedPoint& point : points) {
        const auto index = static_cast<std::int32_t>(normalizedPointCount_);
        normalizedPoints_[normalizedPointCount_] = point;
        normalizedNext_[normalizedPointCount_] = AutomationInbox::kNone;
        if (normalizedTail_[point.param] == AutomationInbox::kNone) {
            normalizedHead_[point.param] = index;
        } else {
            normalizedNext_[static_cast<std::size_t>(normalizedTail_[point.param])] = index;
        }
        normalizedTail_[point.param] = index;
        ++normalizedPointCount_;
    }
    normalizedFrames_ = frames;
    normalizedStaged_ = true;
    return base::Status::success();
}

void Pipeline::discardNormalizedPoints() noexcept {
    normalizedPointCount_ = 0;
    normalizedFrames_ = 0;
    normalizedStaged_ = false;
    for (auto& head : normalizedHead_) {
        head = AutomationInbox::kNone;
    }
    for (auto& tail : normalizedTail_) {
        tail = AutomationInbox::kNone;
    }
}

base::Status Pipeline::validateNormalizedBlock(Frames frames) const noexcept {
    if (!config_.normalizedHostCurves) {
        return base::Status::success();
    }
    if (!prepared_ || !normalizedStaged_) {
        return base::baseError(base::BaseError::NotPrepared, "normalized host curve batch was not staged");
    }
    if (frames > config_.maxFrames || frames != normalizedFrames_) {
        return base::baseError(base::BaseError::InvalidArgument, "normalized host curve batch does not match the block length");
    }
    for (const AutomationPoint& point : inbox_->points()) {
        if (point.param < count_ && slots_[point.param].normalizedCurve) {
            return base::baseError(base::BaseError::Unsupported, "plain-domain points cannot target normalized host curve parameters");
        }
    }
    return base::Status::success();
}

double Pipeline::normalizedValue(std::uint32_t param) const noexcept {
    return param < count_ && prepared_ && slots_[param].normalizedCurve ? slots_[param].normalizedCarry : 0.0;
}

std::uint32_t Pipeline::normalizedControlRevision(std::uint32_t param) const noexcept {
    return param < count_ && prepared_ && slots_[param].normalizedCurve ? slots_[param].normalizedRevision : 0u;
}

void Pipeline::setTarget(Slot& slot, float plain) noexcept {
    slot.target = plain;
    const float normalized = slot.mapping.toNormalized(plain);
    if (normalized == slot.targetN) {
        return; // retargeting an unchanged value would restart a linear ramp: block-plan dependence
    }
    slot.targetN = normalized;
    switch (slot.kind) {
    case Smoothing::None:
    case Smoothing::Slew:
        break;
    case Smoothing::Linear:
        slot.ramp.setTarget(normalized);
        break;
    case Smoothing::Exponential:
        slot.exp.setTarget(normalized);
        break;
    }
}

float Pipeline::advance(Slot& slot) noexcept {
    switch (slot.kind) {
    case Smoothing::None:
        return slot.targetN;
    case Smoothing::Linear:
        return slot.ramp.tick();
    case Smoothing::Exponential:
        return slot.exp.tick();
    case Smoothing::Slew:
        slot.slewValue = slewToward(slot.slewValue, slot.targetN, slot.slewStep);
        return slot.slewValue;
    }
    return slot.targetN;
}

float Pipeline::predict(const Slot& slot) const noexcept {
    switch (slot.kind) {
    case Smoothing::None:
        return slot.targetN;
    case Smoothing::Linear: {
        dsp::LinearRamp copy = slot.ramp; // trivially copyable: predicting is ticking a copy
        return copy.tick();
    }
    case Smoothing::Exponential: {
        dsp::ExpSmoother copy = slot.exp;
        return copy.tick();
    }
    case Smoothing::Slew:
        return slewToward(slot.slewValue, slot.targetN, slot.slewStep);
    }
    return slot.targetN;
}

float Pipeline::finalPlain(const Slot& slot, float normalized, float modulation, float hostMod) const noexcept {
    const bool plainModulation = (slot.flags & static_cast<std::uint32_t>(ModulatePlain)) != 0u;
    float plain = 0.0f;
    if (modulation == 0.0f || plainModulation) {
        // At the target the plain value is the authoritative one itself, not its round trip
        // through the normalized domain (which can differ by an ulp of the range).
        plain = (normalized == slot.targetN) ? slot.target : slot.mapping.toPlain(normalized);
        if (plainModulation) {
            plain += modulation;
        }
    } else {
        plain = slot.mapping.toPlain(detail::clamp01(normalized + modulation));
    }
    plain += hostMod;
    return slot.mapping.clampPlain(plain);
}

void Pipeline::activate(std::uint32_t param) noexcept {
    Slot& slot = slots_[param];
    if (slot.normalizedCurve) {
        return;
    }
    if (!slot.active) {
        slot.active = true;
        active_.push_back(param); // capacity reserved for every parameter: never reallocates
    }
}

void Pipeline::refreshFromStore() noexcept {
    const bool copied = config_.normalizedHostCurves
                            ? store_->copyValuesAndControlIfChanged(scratch_.data(), controlScratch_.data(), revisionScratch_.data(), lastSequence_, loads_)
                            : store_->copyValuesIfChanged(scratch_.data(), lastSequence_, loads_);
    if (!copied) {
        return;
    }
    for (std::uint32_t i = 0; i < count_; ++i) {
        Slot& slot = slots_[i];
        if (slot.normalizedCurve) {
            if (slot.normalizedRevision != revisionScratch_[i]) {
                slot.normalizedRevision = revisionScratch_[i];
                setTarget(slot, controlScratch_[i]);
                slot.normalizedCarry = slot.mapping.linearNormalized64(slot.target);
            }
            continue;
        }
        if (scratch_[i] != slot.target) {
            setTarget(slot, scratch_[i]);
            activate(i);
        }
    }
}

bool Pipeline::applyHostValue(std::uint32_t param, float plain) noexcept {
    Slot& slot = slots_[param];
    if (store_->gestureActiveFromAudio(param)) {
        return false; // Control owns the value during a gesture
    }
    // A VST3 host's echoes of the plug-in's own edits never get here: the adapter recognises them
    // by value and drops them (formats/vst3/src/echo_filter.hpp, ADR-0007's amendment of 2026-09-30).
    const float value = legalPlain(slot.mapping, plain);
    setTarget(slot, value);
    store_->storeFromAudio(param, value);
    return true;
}

void Pipeline::applyPoint(const AutomationPoint& point) noexcept {
    Slot& slot = slots_[point.param];
    if (!point.scope.isGlobal() && (slot.flags & static_cast<std::uint32_t>(PerNote)) != 0u) {
        if (NoteSlot* note = findNoteSlot(point.param, point.scope, true)) {
            if (point.kind == PointKind::Value) {
                note->value = legalPlain(slot.mapping, point.value);
                note->hasValue = true;
            } else {
                note->modulation = point.value;
                note->hasModulation = true;
            }
        }
        slot.touchedThisBlock = true; // the note's lane is evaluated at the parameter's ticks
        return;
    }
    if (point.kind == PointKind::Value) {
        applyHostValue(point.param, point.value);
    } else {
        slot.hostMod = point.value;
    }
    slot.touchedThisBlock = true;
}

void Pipeline::applyPointsUpTo(Slot& slot, std::uint32_t param, Frames frame) noexcept {
    static_cast<void>(param);
    while (slot.cursor != AutomationInbox::kNone) {
        const AutomationPoint& point = inbox_->at(slot.cursor);
        if (point.frame > frame) {
            return;
        }
        applyPoint(point);
        slot.cursor = inbox_->nextOf(slot.cursor);
    }
}

void Pipeline::applyStepsBefore(Slot& slot, Frames limit) noexcept {
    while (slot.cursor != AutomationInbox::kNone && slot.steps < kStepsPerBlock && slot.runCount > 0) {
        const AutomationPoint& point = inbox_->at(slot.cursor);
        if (point.frame >= limit) {
            return;
        }
        applyPoint(point);
        slot.cursor = inbox_->nextOf(slot.cursor);
        // From this frame the lane holds what the next tick will step it to, with the modulation of the
        // tick before - the run it splits holds that tick's modulation too. A point a gesture refused,
        // or one that repeats the value, changes nothing.
        const float stepped = finalPlain(slot, slot.targetN, slot.lastMod, slot.hostMod);
        Run& last = runs_[slot.runBegin + slot.runCount - 1];
        if (last.from == stepped && last.to == stepped) {
            continue;
        }
        if (point.frame <= last.start) {
            last.from = stepped; // a second point on the same frame, or one on the block's first frame
            last.to = stepped;
        } else {
            appendRun(slot, point.frame, config_.controlInterval, stepped, stepped);
            ++slot.steps;
        }
        // A block that ends before the next tick continues this value in the next one.
        slot.segFrom = stepped;
        slot.segTo = stepped;
    }
}

void Pipeline::applyPending(Slot& slot, std::uint32_t param) noexcept {
    if (slot.hasPendingValue) {
        slot.hasPendingValue = false;
        applyHostValue(param, slot.pendingValue);
        slot.touchedThisBlock = true;
    }
    if (slot.hasPendingHostMod) {
        slot.hasPendingHostMod = false;
        slot.hostMod = slot.pendingHostMod;
        slot.touchedThisBlock = true;
    }
    if (slot.notes == 0) {
        return;
    }
    for (NoteSlot& note : notes_) {
        if (!note.used || note.param != param) {
            continue;
        }
        if (note.hasPendingValue) {
            note.hasPendingValue = false;
            note.value = note.pendingValue;
            note.hasValue = true;
            slot.touchedThisBlock = true;
        }
        if (note.hasPendingModulation) {
            note.hasPendingModulation = false;
            note.modulation = note.pendingModulation;
            note.hasModulation = true;
            slot.touchedThisBlock = true;
        }
    }
}

void Pipeline::appendRun(Slot& slot, Frames start, Frames length, float from, float to, Frames phase) noexcept {
    KEEL_EXPECT(slot.runCount < slot.runCapacity);
    if (slot.runCount >= slot.runCapacity) {
        return;
    }
    runs_[slot.runBegin + slot.runCount] = Run{start, length < 1 ? Frames{1} : length, from, to, phase};
    ++slot.runCount;
}

std::size_t Pipeline::noteRunBegin(const NoteSlot& note) const noexcept {
    return static_cast<std::size_t>(&note - notes_.data()) * tickRuns_;
}

void Pipeline::appendNoteRun(NoteSlot& note, Frames start, Frames length, float from, float to, Frames phase) noexcept {
    KEEL_EXPECT(note.runCount < tickRuns_);
    if (note.runCount >= tickRuns_) {
        return;
    }
    noteRuns_[noteRunBegin(note) + note.runCount] = Run{start, length < 1 ? Frames{1} : length, from, to, phase};
    ++note.runCount;
}

void Pipeline::beginParamBlock(Slot& slot, std::uint32_t param) noexcept {
    slot.runCount = 0;
    slot.steps = 0;
    slot.changed = false;
    const auto interval = static_cast<std::int64_t>(config_.controlInterval);
    const std::int64_t firstTick = firstTickAtOrAfter(blockStart_, interval);
    const std::int64_t end = blockStart_ + static_cast<std::int64_t>(frames_);
    const Frames firstFrame = firstTick < end ? static_cast<Frames>(firstTick - blockStart_) : frames_;
    const auto phase = static_cast<Frames>(blockStart_ - slot.lastTick);
    // A block that starts on a tick needs nothing here: the tick emits the first run.
    if (firstFrame > 0) {
        if (slot.hasLastTick && slot.lastTick + interval == firstTick) {
            // Inside the run the previous tick began: continue it with its nominal geometry, `phase`
            // frames in, still heading for the value it reaches at the next tick.
            appendRun(slot, 0, static_cast<Frames>(interval), slot.segFrom, slot.segTo, phase);
        } else {
            // Not where the previous tick left off - the parameter was inactive, or the host's
            // positions jumped: hold the lane's last value until the first tick. For an inactive
            // parameter that is its constant; for an active one the constant is stale, and it was
            // held until 2026-09-30. A parameter that steps at a point's frame holds `segTo`, which
            // equals the last value except after a flush stepped it (applyStepsBefore, flush).
            const float hold = slot.stepsAtFrame ? slot.segTo : slot.lastFinal;
            appendRun(slot, 0, firstFrame, hold, hold);
        }
    }
    if (slot.notes == 0) {
        return;
    }
    // The same for each note's lane. A note no tick has evaluated yet still reads the parameter's
    // lane, and its first tick copies what that lane did before it.
    for (NoteSlot& note : notes_) {
        if (!note.used || note.param != param) {
            continue;
        }
        note.runCount = 0;
        if (firstFrame == 0 || !note.hasLastTick) {
            continue;
        }
        if (note.lastTick + interval == firstTick) {
            appendNoteRun(note, 0, static_cast<Frames>(interval), note.segFrom, note.segTo,
                          static_cast<Frames>(blockStart_ - note.lastTick));
        } else {
            appendNoteRun(note, 0, firstFrame, note.lastFinal, note.lastFinal);
        }
    }
}

void Pipeline::evaluateTick(Slot& slot, std::uint32_t param, std::int64_t position, Frames frame) noexcept {
    if (slot.runCount == 0 && frame > 0) {
        appendRun(slot, 0, frame, slot.constant, slot.constant); // activated inside the block
    }
    const float modulation = modulation_->value(param);
    if (modulation != 0.0f) {
        slot.touchedThisBlock = true;
    }
    // Where the lane is at this tick: the end of the run the previous tick began, when this tick
    // follows it; otherwise the lane's last value - the constant of a parameter that was inactive
    // (the two are equal then), or where an active one stopped when the host's positions jumped or
    // repeated. Not `constant`, which is stale while a parameter is active: a run started from it
    // restarted every block in EARTHQUAKE's tests, which render each block at position 256.
    const auto interval = static_cast<std::int64_t>(config_.controlInterval);
    const float laneNow = slot.hasLastTick && slot.lastTick + interval == position ? slot.segTo : slot.lastFinal;
    slot.valueN = advance(slot);
    slot.predictedN = predict(slot); // only to tell when the smoother has settled
    const float stepped = finalPlain(slot, slot.valueN, modulation, slot.hostMod);
    // An unsmoothed parameter lands on the stepped value at the tick and holds it. A smoothed one
    // starts its run where its lane is and reaches the stepped value at the next tick, so a new
    // target, a host point or a modulation change never steps the lane: putting the stepped value
    // AT the tick stepped it by (1 - pole) of every change, 0.142 of it for the 20 ms default
    // (ADR-0007, amended 2026-09-30). Both use only what is held at the tick: block plans still agree.
    if (slot.notes > 0) {
        evaluateNotes(slot, param, position, frame, modulation, laneNow); // before this tick's run
    }
    slot.segFrom = slot.kind == Smoothing::None ? stepped : laneNow;
    slot.segTo = stepped;
    slot.lastMod = modulation;
    slot.lastTick = position;
    slot.hasLastTick = true;
    appendRun(slot, frame, config_.controlInterval, slot.segFrom, slot.segTo);
}

void Pipeline::evaluateNotes(const Slot& slot, std::uint32_t param, std::int64_t position, Frames frame,
                             float modulation, float laneNow) noexcept {
    const auto interval = static_cast<std::int64_t>(config_.controlInterval);
    for (NoteSlot& note : notes_) {
        if (!note.used || note.param != param) {
            continue;
        }
        float noteNow = laneNow;
        if (!note.hasLastTick) {
            // Addressed since the last tick: until now its voice heard the parameter's own lane.
            note.runCount = 0;
            for (std::uint32_t k = 0; k < slot.runCount; ++k) {
                const Run& run = runs_[slot.runBegin + k];
                appendNoteRun(note, run.start, run.length, run.from, run.to, run.phase);
            }
        } else {
            noteNow = note.lastTick + interval == position ? note.segTo : note.lastFinal;
        }
        const float normalized = note.hasValue ? slot.mapping.toNormalized(note.value) : slot.valueN;
        const float hostMod = slot.hostMod + (note.hasModulation ? note.modulation : 0.0f);
        const float stepped = finalPlain(slot, normalized, modulation, hostMod);
        note.segFrom = slot.kind == Smoothing::None ? stepped : noteNow;
        note.segTo = stepped;
        note.lastTick = position;
        note.hasLastTick = true;
        appendNoteRun(note, frame, config_.controlInterval, note.segFrom, note.segTo);
    }
}

void Pipeline::finishParamBlock(Slot& slot, std::uint32_t param) noexcept {
    // Points after the last tick of the block wait for the next block's first tick, a note's too
    // (they applied at once until 2026-09-30, which made a voice's lane depend on the block plan).
    while (slot.cursor != AutomationInbox::kNone) {
        const AutomationPoint& point = inbox_->at(slot.cursor);
        if (!point.scope.isGlobal() && (slot.flags & static_cast<std::uint32_t>(PerNote)) != 0u) {
            if (NoteSlot* note = findNoteSlot(param, point.scope, true)) {
                if (point.kind == PointKind::Value) {
                    note->pendingValue = legalPlain(slot.mapping, point.value);
                    note->hasPendingValue = true;
                } else {
                    note->pendingModulation = point.value;
                    note->hasPendingModulation = true;
                }
            }
        } else if (point.kind == PointKind::Value) {
            slot.pendingValue = point.value;
            slot.hasPendingValue = true;
        } else {
            slot.pendingHostMod = point.value;
            slot.hasPendingHostMod = true;
        }
        slot.cursor = inbox_->nextOf(slot.cursor);
    }

    const Lane current = lane(param);
    const float endValue = current.last();
    bool flat = true;
    for (std::uint32_t i = 0; i < slot.runCount && flat; ++i) {
        const Run& run = runs_[slot.runBegin + i];
        flat = run.from == run.to && run.from == endValue;
    }
    slot.changed = !flat || endValue != slot.lastFinal;
    slot.lastFinal = endValue;

    // The notes' lanes: where each ended, and whether all of them were flat there with nothing waiting.
    bool notesQuiet = true;
    if (slot.notes > 0) {
        for (NoteSlot& note : notes_) {
            if (!note.used || note.param != param) {
                continue;
            }
            notesQuiet = notesQuiet && !note.hasPendingValue && !note.hasPendingModulation;
            if (note.runCount == 0) {
                continue;
            }
            const std::size_t begin = noteRunBegin(note);
            const float noteEnd = Lane::runs(std::span<const Run>(noteRuns_.data() + begin, note.runCount), frames_).last();
            for (std::uint32_t i = 0; i < note.runCount && notesQuiet; ++i) {
                const Run& run = noteRuns_[begin + i];
                notesQuiet = run.from == run.to && run.from == noteEnd && noteEnd == note.lastFinal;
            }
            note.lastFinal = noteEnd;
        }
    }

    // A parameter goes inactive only after a block in which a tick evaluated it as settled, with no
    // modulation in force: an inactive parameter is not evaluated at ticks, so its value must be
    // provably unable to change until Control, a point or the modulation engine touches it again.
    const bool settled = slot.valueN == slot.targetN && slot.predictedN == slot.targetN;
    const bool quiet = ticksThisBlock_ > 0 && settled && slot.lastMod == 0.0f && !slot.touchedThisBlock &&
                       !slot.hasPendingValue && !slot.hasPendingHostMod && !slot.changed && notesQuiet;
    slot.touchedThisBlock = false;
    if (quiet) {
        slot.active = false;
        slot.constant = endValue;
        slot.runCount = 0; // the lane was flat at endValue: Constant(endValue) is the same lane
        for (NoteSlot& note : notes_) {
            if (note.used && note.param == param) {
                note.runCount = 0; // likewise: Constant(lastFinal)
            }
        }
    }
}

// ---- Rendering -----------------------------------------------------------------------------------

void Pipeline::render(std::int64_t blockStart, Frames frames) noexcept {
    render(blockStart, frames, TickCallback([](const Tick&) noexcept {}));
}

void Pipeline::render(std::int64_t blockStart, Frames frames, TickCallback onTick) noexcept {
    KEEL_EXPECT(prepared_);
    if (!prepared_) {
        return;
    }
    if (config_.normalizedHostCurves && !validateNormalizedBlock(frames).ok()) {
        discardNormalizedPoints();
        inbox_->clear();
        return;
    }
    rt::NativeFloatScope normalizedFloat(config_.normalizedHostCurves);
    KEEL_EXPECT(frames <= config_.maxFrames);
    if (frames > config_.maxFrames) {
        frames = config_.maxFrames;
    }
    blockStart_ = blockStart;
    frames_ = frames;
    if (frames == 0) {
        // No audio, only traffic: a zero-frame render is a flush, which the VST3 adapter already
        // calls for a zero-sample process. Clearing the inbox here lost the host's points; the
        // next block would start from values the host had already replaced.
        flush();
        return;
    }
    ++blockIndex_;

    // Traffic that precedes this block: points left over from the previous block, then Control.
    for (std::size_t k = 0; k < active_.size(); ++k) {
        applyPending(slots_[active_[k]], active_[k]);
    }
    refreshFromStore();
    for (const AutomationPoint& point : inbox_->points()) {
        activate(point.param);
    }
    for (std::size_t k = 0; k < active_.size(); ++k) {
        Slot& slot = slots_[active_[k]];
        slot.cursor = inbox_->firstOf(active_[k]);
        beginParamBlock(slot, active_[k]);
    }

    const auto interval = static_cast<std::int64_t>(config_.controlInterval);
    const std::int64_t end = blockStart + static_cast<std::int64_t>(frames);
    ticksThisBlock_ = 0;
    for (std::int64_t tick = firstTickAtOrAfter(blockStart, interval); tick < end; tick += interval) {
        ++ticksThisBlock_;
        const auto frame = static_cast<Frames>(tick - blockStart);
        for (std::size_t k = 0; k < active_.size(); ++k) {
            Slot& slot = slots_[active_[k]];
            if (slot.stepsAtFrame) {
                applyStepsBefore(slot, frame); // an unsmoothed parameter's points between ticks
            }
            applyPointsUpTo(slot, active_[k], frame);
        }
        modulation_->clear();
        onTick(Tick{floorDiv(tick, interval), tick, frame});
        for (const std::uint32_t param : modulation_->touched()) {
            activate(param);
        }
        for (std::size_t k = 0; k < active_.size(); ++k) {
            evaluateTick(slots_[active_[k]], active_[k], tick, frame);
        }
    }

    std::size_t write = 0;
    for (std::size_t k = 0; k < active_.size(); ++k) {
        const std::uint32_t param = active_[k];
        if (slots_[param].stepsAtFrame) {
            applyStepsBefore(slots_[param], frames_); // and after the block's last tick
        }
        finishParamBlock(slots_[param], param);
        if (slots_[param].active) {
            active_[write++] = param;
        }
    }
    active_.resize(write);
    if (config_.normalizedHostCurves) {
        renderNormalized(frames);
    }
    inbox_->clear();
}

void Pipeline::flush() noexcept {
    if (!prepared_) {
        return;
    }
    if (config_.normalizedHostCurves && !validateNormalizedBlock(0).ok()) {
        discardNormalizedPoints();
        inbox_->clear();
        return;
    }
    rt::NativeFloatScope normalizedFloat(config_.normalizedHostCurves);
    if (config_.normalizedHostCurves) {
        refreshFromStore();
    }
    // What the previous block held for its next tick (points after its last tick) is older than
    // anything in the inbox, so it lands first. Left for the next render, applyPending would land
    // it over the newer points flushed here, and the host's last value would be lost.
    for (std::size_t k = 0; k < active_.size(); ++k) {
        applyPending(slots_[active_[k]], active_[k]);
    }
    for (const AutomationPoint& point : inbox_->points()) {
        applyPoint(point);
        activate(point.param);
        // A flush happens at a frame between blocks, so a parameter that steps at a point's frame steps
        // here: the next block holds the new value from its first frame, as one cut at this frame by the
        // host would have from the point (ADR-0007, amended 2026-10-09). `lastFinal` stays the last
        // block's, which is what a flush publishes (the amendment of 2026-10-03).
        Slot& slot = slots_[point.param];
        if (slot.stepsAtFrame) {
            const float stepped = finalPlain(slot, slot.targetN, slot.lastMod, slot.hostMod);
            slot.segFrom = stepped;
            slot.segTo = stepped;
        }
    }
    if (config_.normalizedHostCurves) {
        renderNormalized(0);
    }
    inbox_->clear();
}

void Pipeline::renderNormalized(Frames frames) noexcept {
    KEEL_NO_CONTRACT
    for (std::uint32_t param = 0; param < count_; ++param) {
        Slot& slot = slots_[param];
        if (!slot.normalizedCurve) {
            continue;
        }
        double previous = slot.normalizedCarry;
        float endpoint = slot.target;
        std::int64_t previousFrame = -1;
        Frames written = 0;
        std::int32_t cursor = store_->gestureActiveFromAudio(param) ? AutomationInbox::kNone : normalizedHead_[param];
        float* const samples = normalizedSamples_.data() + slot.normalizedSampleBegin;
        while (cursor != AutomationInbox::kNone) {
            std::int32_t last = cursor;
            std::int32_t next = normalizedNext_[static_cast<std::size_t>(last)];
            while (next != AutomationInbox::kNone && normalizedPoints_[static_cast<std::size_t>(next)].frame == normalizedPoints_[static_cast<std::size_t>(last)].frame) {
                last = next;
                next = normalizedNext_[static_cast<std::size_t>(last)];
            }
            const NormalizedPoint& point = normalizedPoints_[static_cast<std::size_t>(last)];
            if (frames > 0) {
                const double length = static_cast<double>(static_cast<std::int64_t>(point.frame) - previousFrame);
                for (; written <= point.frame; ++written) {
                    const double distance = static_cast<double>(static_cast<std::int64_t>(written) - previousFrame);
                    const double value = written == point.frame ? point.normalized : previous + (point.normalized - previous) * (distance / length);
                    samples[written] = slot.mapping.linearPlain64(value);
                }
            }
            previous = point.normalized;
            endpoint = slot.mapping.linearPlain64(point.normalized);
            previousFrame = static_cast<std::int64_t>(point.frame);
            cursor = next;
        }
        for (; written < frames; ++written) {
            samples[written] = endpoint;
        }
        slot.normalizedCarry = previous;
        slot.target = endpoint;
        slot.targetN = static_cast<float>(previous);
        slot.valueN = slot.targetN;
        slot.predictedN = slot.targetN;
        slot.constant = endpoint;
        slot.segFrom = endpoint;
        slot.segTo = endpoint;
        slot.hasPendingValue = false;
        slot.hasPendingHostMod = false;
        slot.runCount = 0;
        slot.normalizedSamplesReady = frames > 0;
        if (frames > 0) {
            bool changed = slot.lastFinal != samples[0];
            for (Frames frame = 1; frame < frames && !changed; ++frame) {
                changed = samples[frame] != samples[frame - 1];
            }
            slot.changed = changed;
            slot.lastFinal = samples[frames - 1];
        }
        store_->storeFromAudio(param, endpoint);
    }
    discardNormalizedPoints();
}

// ---- Accessors ------------------------------------------------------------------------------------

Lane Pipeline::lane(std::uint32_t param) const noexcept {
    KEEL_EXPECT(param < count_);
    if (param >= count_ || !prepared_) {
        return Lane::constant(0.0f, frames_);
    }
    const Slot& slot = slots_[param];
    if (slot.normalizedCurve && slot.normalizedSamplesReady) {
        return Lane::samples(std::span<const float>(normalizedSamples_.data() + slot.normalizedSampleBegin, frames_));
    }
    if (slot.runCount == 0) {
        return Lane::constant(slot.constant, frames_);
    }
    return Lane::runs(std::span<const Run>(runs_.data() + slot.runBegin, slot.runCount), frames_);
}

Lane Pipeline::noteLane(std::uint32_t param, const NoteScope& note) const noexcept {
    if (param >= count_ || !prepared_) {
        return Lane::constant(0.0f, frames_);
    }
    for (const NoteSlot& override : notes_) {
        if (!override.used || override.param != param || !override.note.addresses(note)) {
            continue;
        }
        if (!override.hasLastTick) {
            break; // addressed, but no tick has evaluated it yet: the voice still hears the parameter's lane
        }
        if (override.runCount == 0) {
            return Lane::constant(override.lastFinal, frames_); // settled with its parameter
        }
        return Lane::runs(std::span<const Run>(noteRuns_.data() + noteRunBegin(override), override.runCount), frames_);
    }
    return lane(param);
}

void Pipeline::releaseNote(const NoteScope& note) noexcept {
    for (NoteSlot& override : notes_) {
        if (!override.used) {
            continue;
        }
        const bool sameNote = (override.note.noteId >= 0 && override.note.noteId == note.noteId) || override.note == note;
        if (sameNote) {
            override.used = false;
            Slot& slot = slots_[override.param];
            slot.notes -= slot.notes > 0 ? 1u : 0u;
        }
    }
}

Pipeline::NoteSlot* Pipeline::findNoteSlot(std::uint32_t param, const NoteScope& scope, bool allocate) noexcept {
    NoteSlot* free = nullptr;
    for (NoteSlot& slot : notes_) {
        if (slot.used) {
            if (slot.param == param && slot.note == scope) {
                return &slot;
            }
        } else if (free == nullptr) {
            free = &slot;
        }
    }
    if (!allocate || free == nullptr) {
        return nullptr;
    }
    *free = NoteSlot{};
    free->note = scope;
    free->param = param;
    free->used = true;
    ++slots_[param].notes;
    return free;
}

float Pipeline::value(std::uint32_t param) const noexcept {
    return param < count_ && prepared_ ? slots_[param].target : 0.0f;
}

float Pipeline::final(std::uint32_t param) const noexcept {
    return param < count_ && prepared_ ? slots_[param].lastFinal : 0.0f;
}

bool Pipeline::changed(std::uint32_t param) const noexcept {
    return param < count_ && prepared_ && slots_[param].changed;
}

float Pipeline::hostModulation(std::uint32_t param) const noexcept {
    return param < count_ && prepared_ ? slots_[param].hostMod : 0.0f;
}

void Pipeline::publishSnapshot() noexcept {
    if (!prepared_) {
        return;
    }
    // Sized once - the table does not change after prepare() - and written through local pointers, as
    // FixedVector's copy is: a pushBack per value reloads the size after every store under MSVC.
    static_cast<void>(snapshot_.values.resize(count_));
    static_cast<void>(snapshot_.finals.resize(count_));
    float* const values = snapshot_.values.data();
    float* const finals = snapshot_.finals.data();
    for (std::uint32_t i = 0; i < count_; ++i) {
        values[i] = slots_[i].target;
        finals[i] = slots_[i].lastFinal;
    }
    snapshot_.block = blockIndex_;
    store_->publishSnapshot(snapshot_);
}

} // namespace keel::params
