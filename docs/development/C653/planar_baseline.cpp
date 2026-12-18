#include <bit>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <emmintrin.h>

// Windows floating-point marker for this import-free comparison DLL.
extern "C" const int _fltused = 0x9875;

using Word = std::uint32_t;
constexpr Word marker = 0x41554401;
constexpr Word frame_limit = 4096;
constexpr Word input_count = C653_INPUTS;
constexpr Word output_count = C653_OUTPUTS;
constexpr Word fingerprint = C653_FINGERPRINT;
constexpr std::uintptr_t address_limit = 1ull << 47;
static_assert((input_count == 3 && output_count == 2 && fingerprint == 1090303)
           || (input_count == 8 && output_count == 8 && fingerprint == 1509425));

struct Header {
    Word magic, capacity, rate, layout, size;
};

struct State {
    Header header;
    Word cursor, gate, held;
    Word params[4], history_head, feedback_head;
    Word history[7], feedback[4], report[4];
};

struct Event {
    Word offset, index, value;
};

static_assert(sizeof(State) == 116 && offsetof(State, params) == 32);
static_assert(offsetof(State, history) == 56 && offsetof(State, report) == 100 && sizeof(Event) == 12);

static bool placed(const void* memory, std::size_t bytes, std::uintptr_t alignment = 4) {
    auto address = reinterpret_cast<std::uintptr_t>(memory);
    return address >= 65536 && address <= address_limit - bytes && !(address & (alignment - 1));
}

static bool disjoint(const void* left, std::size_t left_bytes, const void* right, std::size_t right_bytes) {
    auto a = reinterpret_cast<std::uintptr_t>(left);
    auto b = reinterpret_cast<std::uintptr_t>(right);
    return a <= b ? b - a >= left_bytes : a - b >= right_bytes;
}

static bool supported(Word rate, Word frames) {
    return rate >= std::bit_cast<Word>(8000.0f) && rate <= std::bit_cast<Word>(192000.0f)
        && frames && frames <= frame_limit;
}

static bool prepared(const void* memory, Header& header) {
    if (!placed(memory, sizeof(State))) return false;
    std::memcpy(&header, memory, sizeof(header));
    return header.magic == marker && header.layout == fingerprint && header.size == sizeof(State)
        && supported(header.rate, header.capacity);
}

template <std::size_t count>
static Word query(void* out, Word size, const Word (&reply)[count], bool exact = false) {
    if (size < sizeof(reply) || (exact && size != sizeof(reply))) return 1;
    if (!placed(out, sizeof(reply))) return exact ? 3 : 1;
    std::memcpy(out, reply, sizeof(reply));
    return 0;
}

extern "C" Word aud_query(void* out, Word size) {
    constexpr Word reply[] = {1, 48, 116, 4, 4, input_count, output_count, frame_limit, 0, 0, 8000, 192000};
    return query(out, size, reply);
}

extern "C" Word aud_completion_info_v1(void* out, Word size) {
    constexpr Word reply[] = {1, 16, 1, 1, 2, 0};
    return query(out, size, reply, true);
}

extern "C" Word aud_prepare(void* memory, Word size, float rate, Word frames) {
    auto rate_word = std::bit_cast<Word>(rate);
    if (size < sizeof(State) || !placed(memory, sizeof(State)) || !supported(rate_word, frames)) return 1;
    const State initial{{marker, frames, rate_word, fingerprint, sizeof(State)}, Word(-3), 1, 0,
                        {0x3e000000, 0x3f800000, 0x40000000, 0x40600000}, 0, 0, {}, {}, {}};
    std::memcpy(memory, &initial, sizeof(initial));
    return 0;
}

extern "C" Word aud_reset(void* memory) {
    Header header;
    if (!prepared(memory, header)) return 1;
    // Reset DSP state and history while retaining parameters.
    const Word initial[] = {Word(-3), 1, 0};
    constexpr Word clear[17] = {};
    auto bytes = static_cast<char*>(memory);
    std::memcpy(bytes + offsetof(State, cursor), initial, sizeof(initial));
    std::memcpy(bytes + offsetof(State, history_head), clear, sizeof(clear));
    return 0;
}

extern "C" Word aud_release(void* memory) {
    Header header;
    if (!prepared(memory, header)) return 1;
    constexpr Word released = 0;
    std::memcpy(memory, &released, sizeof(released));
    return 0;
}

extern "C" Word aud_set_param(void* memory, Word index, float value) {
    Header header;
    if (!prepared(memory, header)) return 1;
    if (index >= 4) return 2;
    std::memcpy(static_cast<char*>(memory) + offsetof(State, params) + index * 4, &value, 4);
    return 0;
}

extern "C" Word aud_completion_read_v1(const void* memory, void* out, Word size) {
    if (size != 16) return 1;
    if (!placed(memory, sizeof(State)) || !placed(out, size) || !disjoint(memory, sizeof(State), out, size))
        return 3;
    Header header;
    if (!prepared(memory, header)) return 1;
    std::memcpy(out, static_cast<const char*>(memory) + offsetof(State, report), size);
    return 0;
}

static float lerp(float left, float right, float weight) {
    if (weight == 0.0f) return left;
    if (weight == 1.0f) return right;
    return left + (right - left) * weight;
}

static float weight(Word raw) {
    const auto exponent = raw & 0x7f800000u;
    return raw >> 31 || !exponent || exponent == 0x7f800000u ? 0.0f
        : std::bit_cast<float>(raw <= 0x3f800000u ? raw : 0x3f800000u);
}

static Word tap_distance(Word raw) {
    auto requested = _mm_set_ss(std::bit_cast<float>(raw));
    auto bounded = _mm_min_ss(_mm_max_ss(requested, _mm_set_ss(1.0f)), _mm_set_ss(7.0f));
    return static_cast<Word>(_mm_cvtss_si32(bounded));
}

static Word old_slot(Word raw, Word distance, Word extent) {
    auto slot = raw - distance;
    if (slot >> 31) slot += extent;
    return slot < extent ? slot : 0;
}

static float cycle(Word raw, const float (&tail)[3]) {
    auto magnitude = raw & 0x7fffffffu;
    const float phase = magnitude >= 0x00800000u && magnitude < 0x4b000000u
                      ? std::bit_cast<float>(raw) : 0.0f;
    auto whole = static_cast<std::int32_t>(phase);
    if (static_cast<float>(whole) > phase) --whole;
    float fraction = phase - static_cast<float>(whole);
    if (fraction >= 1.0f) fraction = 0.0f;
    float position = fraction * 3.0f;
    if (position < 0.0f || position >= 3.0f) position = 0.0f;
    auto cell = static_cast<Word>(position);
    return lerp(tail[cell], tail[cell == 2 ? 0 : cell + 1],
                weight(std::bit_cast<Word>(position - static_cast<float>(cell))));
}

struct Planes {
    const float* in[input_count];
    float* out[output_count];
};

static void span(State& state, const Planes& planes, Word first, Word stop) {
    constexpr float steps[] = {-0.0f, 0.5f, -0.25f, 0.75f};
    constexpr float tail[] = {-0.0f, 0.25f, -0.5f};
    const auto phase = weight(state.params[0]);
    float wrapped_and_blended[4];
    for (Word cell = 0; cell < 4; ++cell)
        wrapped_and_blended[cell] = steps[cell] + lerp(steps[cell], steps[(cell + 1) & 3], phase);
    const float cyclic = cycle(state.params[0], tail);
    const auto distance = tap_distance(state.params[3]);
    float composed = 0.0f;
    for (Word frame = first; frame < stop; ++frame) {
        float input = planes.in[0][frame];
        for (Word lane = 1; lane < input_count; ++lane) input = input + planes.in[lane][frame];
        const auto signed_cursor = std::bit_cast<std::int32_t>(state.cursor);
        const float clamped = tail[signed_cursor < 0 ? 0 : signed_cursor < 2 ? signed_cursor : 2];
        const auto back = state.history[old_slot(state.history_head, distance, 7)];
        const auto feedback = state.feedback[old_slot(state.feedback_head, 4, 4)];
        const float observed = wrapped_and_blended[state.cursor & 3] + (clamped + cyclic);
        composed = (observed + std::bit_cast<float>(back)) - std::bit_cast<float>(feedback);
        const float held = (input + composed) + std::bit_cast<float>(state.held);
        for (Word lane = 0; lane < output_count; ++lane)
            planes.out[lane][frame] = held + (static_cast<float>(lane) * 0.25f);

        const auto history_slot = state.history_head < 7 ? state.history_head : 0;
        const auto feedback_slot = state.feedback_head < 4 ? state.feedback_head : 0;
        state.history[history_slot] = std::bit_cast<Word>(clamped);
        state.feedback[feedback_slot] = back;
        state.history_head = history_slot == 6 ? 0 : history_slot + 1;
        state.feedback_head = (feedback_slot + 1) & 3;
        ++state.cursor;
        state.gate = state.gate ? 0 : 1;
        state.held = std::bit_cast<Word>(clamped);
    }
    state.report[0] = 1 + 2 * static_cast<Word>(!state.gate && composed > 0.5f);
    state.report[1] = state.params[1];
    state.report[2] = state.params[2];
    state.report[3] = 0;
}

static Event event_at(const char* records, Word index) {
    Event result;
    std::memcpy(&result, records + index * sizeof(Event), sizeof(result));
    return result;
}

static Word process(void* memory, const void* in, const void* out, Word frames, const char* events, Word count) {
    Header header;
    if (!prepared(memory, header)) return 1;
    if (frames > header.capacity) return 2;
    if (count > frame_limit) return 4;
    if (!frames) return count ? 4 : 0;
    const auto event_bytes = count * sizeof(Event);
    if (count) {
        if (!placed(events, event_bytes) || !disjoint(memory, sizeof(State), events, event_bytes)) return 4;
        Word last = 0;
        for (Word n = 0; n < count; ++n) {
            const auto event = event_at(events, n);
            if (event.offset < last || event.offset >= frames || event.index >= 4) return 4;
            last = event.offset;
        }
    }
    Planes planes;
    if (!placed(in, sizeof(planes.in), 8) || !placed(out, sizeof(planes.out), 8)) return 3;
    std::memcpy(planes.in, in, sizeof(planes.in));
    std::memcpy(planes.out, out, sizeof(planes.out));
    const auto extent = frames * sizeof(float);
    for (const auto input : planes.in)
        if (!placed(input, extent) || !disjoint(memory, sizeof(State), input, extent)) return 3;
    for (Word lane = 0; lane < output_count; ++lane) {
        const auto output = planes.out[lane];
        if (!placed(output, extent) || !disjoint(memory, sizeof(State), output, extent)) return 3;
        for (auto input : planes.in)
            if (input != output && !disjoint(input, extent, output, extent)) return 3;
        for (Word before = 0; before < lane; ++before)
            if (!disjoint(planes.out[before], extent, output, extent)) return 3;
    }
    if (count) {
        for (auto output : planes.out)
            if (!disjoint(output, extent, events, event_bytes)) return 4;
    }

    State state;
    std::memcpy(&state, memory, sizeof(state));
    const auto saved = _mm_getcsr();
    _mm_setcsr(0x9fc0);
    Word first = 0, cursor = 0;
    while (first < frames) {
        while (cursor < count) {
            const auto event = event_at(events, cursor);
            if (event.offset != first) break;
            state.params[event.index] = event.value;
            ++cursor;
        }
        const auto stop = cursor < count ? event_at(events, cursor).offset : frames;
        span(state, planes, first, stop);
        first = stop;
    }
    _mm_setcsr(saved);
    std::memcpy(memory, &state, sizeof(state));
    return 0;
}

extern "C" Word aud_process_channels(void* memory, const void* in, const void* out, Word frames) {
    return process(memory, in, out, frames, nullptr, 0);
}

#ifdef C653_EVENTS
extern "C" Word aud_query_events(void* out, Word size) {
    constexpr Word reply[] = {1, 20, 12, 4, frame_limit};
    return query(out, size, reply);
}

extern "C" Word aud_process_channels_events(void* memory, const void* in, const void* out, Word frames,
                                             const void* events, Word count) {
    return process(memory, in, out, frames, static_cast<const char*>(events), count);
}
#endif
