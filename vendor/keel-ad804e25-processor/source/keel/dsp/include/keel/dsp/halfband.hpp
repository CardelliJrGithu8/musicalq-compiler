#pragma once

#include <keel/base/assert.hpp>
#include <keel/base/platform.hpp>
#include <keel/base/roles.hpp>

#include <cmath>
#include <cstdint>
#include <numbers>
#include <span>
#include <vector>

// Half-band FIR resampling by two, and cascades of it (docs/DSP_DESIGN.md section 7).
//
// A half-band low-pass has N = 4k - 1 taps, a centre tap of exactly 1/2 and zeros at every other
// even offset from the centre, so a 2x interpolator or decimator costs only the k non-zero
// side taps per output pair: the "straight" polyphase branch is a pure delay. The prototype here
// is a Kaiser-windowed sinc; the side taps are scaled so that both sides sum to exactly 1/2,
// which makes the DC gain 1 and leaves the passband droop a property of the window alone.
//
// Latency (group delay of the symmetric FIR): (N - 1) / 2 samples at the higher of the two
// rates in either direction, so an up/down round trip delays by (N - 1) / 2 frames at the lower
// rate, an integer. Oversampler pads a cascade so its outer-rate latency is an integer too.
//
// Histories are mirrored rings: every sample is written twice, at w and at w + span, so the
// window of the last `span` samples is always contiguous and the tap loops carry no modulo.
// Filters allocate in prepare() (NonRealtime); process() allocates nothing. Every output frame
// is a function of the absolute input stream only, so a render is bit-identical for every block
// plan.

namespace keel::dsp {

/// The side taps of a half-band prototype (the centre tap is 1/2 and implicit).
struct HalfBandDesign {
    static constexpr std::uint32_t kMaxSideTaps = 32;

    std::uint32_t taps = 0;      ///< N, 4k - 1
    std::uint32_t sideTaps = 0;  ///< k: non-zero taps on each side of the centre
    float side[kMaxSideTaps]{};  ///< h[c + (2i + 1)] for i in [0, k), symmetric around the centre

    /// Kaiser-windowed sinc with `taps` rounded to 4k - 1 inside [7, 127] and window parameter `beta`.
    [[nodiscard]] static HalfBandDesign make(std::uint32_t taps, double beta);

    [[nodiscard]] constexpr std::uint32_t centre() const noexcept { return (taps - 1) / 2; }
};

/// The power series of the modified Bessel function I0, for window design.
[[nodiscard]] inline double besselI0(double x) noexcept {
    double sum = 1.0;
    double term = 1.0;
    const double quarter = 0.25 * x * x;
    for (int k = 1; k < 80; ++k) {
        term *= quarter / (static_cast<double>(k) * k);
        sum += term;
        if (term < 1e-17 * sum) {
            break;
        }
    }
    return sum;
}

inline HalfBandDesign HalfBandDesign::make(std::uint32_t taps, double beta) {
    HalfBandDesign d;
    std::uint32_t k = (taps + 1) / 4;
    if (k < 2) {
        k = 2;
    }
    if (k > kMaxSideTaps) {
        k = kMaxSideTaps;
    }
    d.taps = 4 * k - 1;
    d.sideTaps = k;
    const double c = d.centre();
    const double i0 = besselI0(beta);
    double sum = 0.0;
    for (std::uint32_t i = 0; i < k; ++i) {
        const double n = 2.0 * i + 1.0; // offset from the centre, always odd
        const double x = 0.5 * std::numbers::pi * n;
        const double sinc = 0.5 * std::sin(x) / x;
        const double r = n / c;
        const double window = besselI0(beta * std::sqrt(1.0 - r * r)) / i0;
        d.side[i] = static_cast<float>(sinc * window);
        sum += sinc * window;
    }
    // One side sums to 1/4 so that both sides together contribute 1/2 (DC gain 1 with the centre tap).
    const double scale = 0.25 / sum;
    for (std::uint32_t i = 0; i < k; ++i) {
        d.side[i] = static_cast<float>(static_cast<double>(d.side[i]) * scale);
    }
    return d;
}

namespace detail {

/// A mirrored ring per channel: `span` distinct samples, stored twice so that the last `span`
/// samples read contiguously from `window(channel)` (oldest first, newest last).
class MirrorHistory {
public:
    void prepare(std::uint32_t channels, std::uint32_t span) {
        span_ = span;
        data_.assign(static_cast<std::size_t>(channels) * 2 * span, 0.0f);
        write_.assign(channels, 0);
    }

    void reset() noexcept {
        for (float& v : data_) {
            v = 0.0f;
        }
        for (std::uint32_t& w : write_) {
            w = 0;
        }
    }

    void swap(MirrorHistory& other) noexcept KEEL_RT {
        data_.swap(other.data_);
        write_.swap(other.write_);
    }

    [[nodiscard]] float* base(std::uint32_t channel) noexcept { return data_.data() + static_cast<std::size_t>(channel) * 2 * span_; }
    [[nodiscard]] std::uint32_t& write(std::uint32_t channel) noexcept { return write_[channel]; }
    [[nodiscard]] std::uint32_t span() const noexcept { return span_; }

    /// Pushes one sample; returns the contiguous window of the last `span` samples, newest last.
    [[nodiscard]] static const float* push(float* base, std::uint32_t& write, std::uint32_t span, float x) noexcept {
        base[write] = x;
        base[write + span] = x;
        const float* window = base + write + 1;
        write = (write + 1 == span) ? 0 : write + 1;
        return window;
    }

private:
    std::uint32_t span_ = 0;
    std::vector<float> data_;
    std::vector<std::uint32_t> write_;
};

} // namespace detail

/// 2x interpolator: frames in, 2 * frames out per channel. Output 2m + 1 is the input delayed
/// by k - 1 frames; output 2m is the side-tap sum over the 2k inputs around it.
class HalfBandUpsampler {
public:
    void prepare(const base::NonRealtime& nrt, std::uint32_t channels, const HalfBandDesign& design) {
        static_cast<void>(nrt);
        design_ = design;
        channels_ = channels;
        history_.prepare(channels, 2 * design.sideTaps);
    }

    void reset() noexcept { history_.reset(); }

    /// Latency at the output rate: (N - 1) / 2 samples.
    [[nodiscard]] std::uint32_t latency() const noexcept { return design_.centre(); }
    [[nodiscard]] std::uint32_t channels() const noexcept { return channels_; }

    void swapState(HalfBandUpsampler& other) noexcept KEEL_RT { history_.swap(other.history_); }

    /// `in` holds `frames` samples of `channel`, `out` receives 2 * frames.
    void process(std::uint32_t channel, const float* in, std::uint32_t frames, float* out) noexcept {
        const std::uint32_t k = design_.sideTaps;
        const std::uint32_t span = history_.span();
        float* base = history_.base(channel);
        std::uint32_t write = history_.write(channel);
        for (std::uint32_t f = 0; f < frames; ++f) {
            // window[j] is the sample of age span - 1 - j: ages k - 1 - i and k + i sit at
            // window[k + i] and window[k - 1 - i], the mirror pair around the centre.
            const float* window = detail::MirrorHistory::push(base, write, span, in[f]);
            float acc = 0.0f;
            for (std::uint32_t i = 0; i < k; ++i) {
                acc += design_.side[i] * (window[k + i] + window[k - 1 - i]);
            }
            out[2 * f] = 2.0f * acc;
            out[2 * f + 1] = window[k]; // age k - 1: the centre tap 1/2, times 2
        }
        history_.write(channel) = write;
    }

private:
    HalfBandDesign design_{};
    std::uint32_t channels_ = 0;
    detail::MirrorHistory history_;
};

/// 2x decimator: 2 * frames in, frames out per channel.
class HalfBandDownsampler {
public:
    void prepare(const base::NonRealtime& nrt, std::uint32_t channels, const HalfBandDesign& design) {
        static_cast<void>(nrt);
        design_ = design;
        channels_ = channels;
        even_.prepare(channels, 2 * design.sideTaps);
        odd_.prepare(channels, design.sideTaps + 1);
    }

    void reset() noexcept {
        even_.reset();
        odd_.reset();
    }

    /// Latency at the input (higher) rate: (N - 1) / 2 samples, i.e. k - 1/2 output frames.
    [[nodiscard]] std::uint32_t latency() const noexcept { return design_.centre(); }
    [[nodiscard]] std::uint32_t channels() const noexcept { return channels_; }

    void swapState(HalfBandDownsampler& other) noexcept KEEL_RT {
        even_.swap(other.even_);
        odd_.swap(other.odd_);
    }

    /// `in` holds 2 * frames samples of `channel`, `out` receives frames.
    void process(std::uint32_t channel, const float* in, std::uint32_t frames, float* out) noexcept {
        const std::uint32_t k = design_.sideTaps;
        const std::uint32_t span = even_.span();
        const std::uint32_t oddSpan = odd_.span();
        float* evenBase = even_.base(channel);
        float* oddBase = odd_.base(channel);
        std::uint32_t write = even_.write(channel);
        std::uint32_t oddWrite = odd_.write(channel);
        for (std::uint32_t f = 0; f < frames; ++f) {
            const float* window = detail::MirrorHistory::push(evenBase, write, span, in[2 * f]);
            const float* oddWindow = detail::MirrorHistory::push(oddBase, oddWrite, oddSpan, in[2 * f + 1]);
            float acc = 0.0f;
            for (std::uint32_t i = 0; i < k; ++i) {
                acc += design_.side[i] * (window[k + i] + window[k - 1 - i]);
            }
            // The odd sample of age k (2m - c = 2(m - k) + 1) through the centre tap: oddWindow[0].
            out[f] = acc + 0.5f * oddWindow[0];
        }
        even_.write(channel) = write;
        odd_.write(channel) = oddWrite;
    }

private:
    HalfBandDesign design_{};
    std::uint32_t channels_ = 0;
    detail::MirrorHistory even_;
    detail::MirrorHistory odd_;
};

/// A 1x, 2x or 4x oversampler: a cascade of half-band stages with a padding delay so that the
/// round-trip latency is an integer number of outer-rate frames.
class Oversampler {
public:
    static constexpr std::uint32_t kDefaultTaps = 63;
    static constexpr double kDefaultBeta = 9.0;

    [[nodiscard]] static constexpr bool validFactor(std::uint32_t factor) noexcept { return factor == 1 || factor == 2 || factor == 4; }

    /// `innerDelay` is a delay (in inner-rate samples) that the caller's own processing adds between
    /// up() and down(); the padding makes the total, including it, an integer number of outer frames.
    void prepare(const base::NonRealtime& nrt, std::uint32_t channels, std::uint32_t factor, std::uint32_t maxFrames,
                 std::uint32_t taps = kDefaultTaps, double beta = kDefaultBeta, std::uint32_t innerDelay = 0) {
        channels_ = channels;
        factor_ = validFactor(factor) ? factor : 1;
        maxFrames_ = maxFrames;
        design_ = HalfBandDesign::make(taps, beta);
        stages_ = factor_ == 4 ? 2u : (factor_ == 2 ? 1u : 0u);
        for (std::uint32_t s = 0; s < stages_; ++s) {
            up_[s].prepare(nrt, channels, design_);
            down_[s].prepare(nrt, channels, design_);
        }
        mid_.assign(static_cast<std::size_t>(channels) * maxFrames * 2, 0.0f);
        // Round-trip delay in innermost-rate samples: each stage adds (N - 1) at its own output
        // rate; the outer stage's samples count double at the inner rate.
        std::uint32_t total = innerDelay;
        for (std::uint32_t s = 0; s < stages_; ++s) {
            total += (design_.taps - 1) * (1u << (stages_ - 1 - s));
        }
        pad_ = stages_ == 0 ? 0u : (factor_ - total % factor_) % factor_;
        latency_ = stages_ == 0 ? innerDelay : (total + pad_) / factor_;
        padSpan_ = pad_ + 1;
        padLine_.assign(static_cast<std::size_t>(channels) * padSpan_, 0.0f);
        padWrite_.assign(channels, 0);
    }

    void reset() noexcept {
        for (std::uint32_t s = 0; s < stages_; ++s) {
            up_[s].reset();
            down_[s].reset();
        }
        for (float& v : padLine_) {
            v = 0.0f;
        }
        for (std::uint32_t& w : padWrite_) {
            w = 0;
        }
    }

    /// Exchanges the signal memory with `other`, which must have been prepared identically
    /// (compare layoutKey()). Pointer swaps only: realtime-safe.
    void swapState(Oversampler& other) noexcept KEEL_RT {
        for (std::uint32_t s = 0; s < stages_; ++s) {
            up_[s].swapState(other.up_[s]);
            down_[s].swapState(other.down_[s]);
        }
        padLine_.swap(other.padLine_);
        padWrite_.swap(other.padWrite_);
    }

    /// Identifies the memory layout: channels, factor, taps, padding and block size.
    [[nodiscard]] std::uint64_t layoutKey() const noexcept KEEL_RT {
        return (static_cast<std::uint64_t>(channels_) << 48) | (static_cast<std::uint64_t>(factor_) << 40) |
               (static_cast<std::uint64_t>(design_.taps) << 32) | (static_cast<std::uint64_t>(pad_) << 24) | maxFrames_;
    }

    [[nodiscard]] std::uint32_t factor() const noexcept { return factor_; }
    [[nodiscard]] std::uint32_t channels() const noexcept { return channels_; }
    /// Round-trip latency in outer-rate frames (an integer by construction).
    [[nodiscard]] std::uint32_t latency() const noexcept { return latency_; }
    [[nodiscard]] std::uint32_t padFrames() const noexcept { return pad_; }
    [[nodiscard]] const HalfBandDesign& design() const noexcept { return design_; }

    /// `in`: frames samples of `channel`; `out`: frames * factor() samples. A call outside the
    /// configuration - a channel past channels(), more frames than prepare() was given - fails the
    /// precondition and touches nothing: it would have run past the stage buffers (found by the DSP
    /// library's review, 2026-10-03; no caller reached it).
    void up(std::uint32_t channel, const float* in, std::uint32_t frames, float* out) noexcept {
        if (!inConfiguration(channel, frames)) {
            return;
        }
        if (stages_ == 0) {
            for (std::uint32_t f = 0; f < frames; ++f) {
                out[f] = in[f];
            }
            return;
        }
        if (stages_ == 1) {
            up_[0].process(channel, in, frames, out);
            return;
        }
        float* mid = mid_.data() + static_cast<std::size_t>(channel) * maxFrames_ * 2;
        up_[0].process(channel, in, frames, mid);
        up_[1].process(channel, mid, 2 * frames, out);
    }

    /// `in`: frames * factor() samples at the inner rate (modified in place by the pad delay);
    /// `out`: frames samples. Outside the configuration it does nothing, as up() does.
    void down(std::uint32_t channel, float* in, std::uint32_t frames, float* out) noexcept {
        if (!inConfiguration(channel, frames)) {
            return;
        }
        if (stages_ == 0) {
            for (std::uint32_t f = 0; f < frames; ++f) {
                out[f] = in[f];
            }
            return;
        }
        if (pad_ > 0) {
            float* line = padLine_.data() + static_cast<std::size_t>(channel) * padSpan_;
            std::uint32_t w = padWrite_[channel];
            const std::uint32_t inner = frames * factor_;
            for (std::uint32_t i = 0; i < inner; ++i) {
                const std::uint32_t next = (w + 1 == padSpan_) ? 0 : w + 1;
                const float delayed = line[next];
                line[w] = in[i];
                in[i] = delayed;
                w = next;
            }
            padWrite_[channel] = w;
        }
        if (stages_ == 1) {
            down_[0].process(channel, in, frames, out);
            return;
        }
        float* mid = mid_.data() + static_cast<std::size_t>(channel) * maxFrames_ * 2;
        down_[1].process(channel, in, 2 * frames, mid);
        down_[0].process(channel, mid, frames, out);
    }

private:
    /// Whether `channel` and `frames` are inside what prepare() sized for; a precondition failure when not.
    [[nodiscard]] bool inConfiguration(std::uint32_t channel, std::uint32_t frames) const noexcept {
        const bool inside = channel < channels_ && frames <= maxFrames_;
        KEEL_EXPECT(inside);
        return inside;
    }

    std::uint32_t channels_ = 0;
    std::uint32_t factor_ = 1;
    std::uint32_t maxFrames_ = 0;
    std::uint32_t stages_ = 0;
    std::uint32_t pad_ = 0;
    std::uint32_t padSpan_ = 1;
    std::uint32_t latency_ = 0;
    HalfBandDesign design_{};
    HalfBandUpsampler up_[2];
    HalfBandDownsampler down_[2];
    std::vector<float> mid_;
    std::vector<float> padLine_;
    std::vector<std::uint32_t> padWrite_;
};

} // namespace keel::dsp
