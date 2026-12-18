#include <bit>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <emmintrin.h>

// Satisfy the Windows floating-point object marker for this CRT-free DLL.
extern "C" const int _fltused = 0x9875;

// Handwritten baseline for the fixed C617 generator-rings.aud fixture.
using Word = std::uint32_t;
constexpr Word magic = 0x41554401;
constexpr Word fingerprint = 1435800;
constexpr Word frame_limit = 4096;
constexpr std::uintptr_t address_limit = 1ull << 47;

struct State {
    Word marker, capacity, rate, format, bytes;
    Word pulse, parameters[3];
    Word recent_head, history_head;
    Word recent[3], history[7];
    Word report[4];
};

struct Event {
    Word frame, parameter, value;
};

static_assert(sizeof(State) == 100 && offsetof(State, report) == 84);
static_assert(sizeof(Event) == 12);

static bool placed(const void* pointer, std::size_t bytes) {
    const auto address = reinterpret_cast<std::uintptr_t>(pointer);
    return address >= 65536 && !(address & 3) && address <= address_limit - bytes;
}

static bool disjoint(const void* left, std::size_t left_bytes,
                     const void* right, std::size_t right_bytes) {
    const auto a = reinterpret_cast<std::uintptr_t>(left);
    const auto b = reinterpret_cast<std::uintptr_t>(right);
    return a <= b ? b - a >= left_bytes : a - b >= right_bytes;
}

static bool supported(Word rate, Word frames) {
    return rate >= std::bit_cast<Word>(8000.0f) && rate <= std::bit_cast<Word>(192000.0f)
        && frames && frames <= frame_limit;
}

static bool prepared(const State& state) {
    return state.marker == magic && state.format == fingerprint && state.bytes == sizeof(State)
        && supported(state.rate, state.capacity);
}

static bool state_at(const void* source, State& state) {
    if (!placed(source, sizeof(State))) return false;
    std::memcpy(&state, source, sizeof(state));
    return prepared(state);
}

static void reset_dsp(State& state) {
    state.pulse = 0xbe800000;
    state.recent_head = state.history_head = 0;
    for (auto& sample : state.recent) sample = 0;
    for (auto& sample : state.history) sample = 0;
    for (auto& word : state.report) word = 0;
}

template <std::size_t count>
static Word query(void* out, Word size, const Word (&reply)[count], bool exact_size) {
    if (size < sizeof(reply) || (exact_size && size != sizeof(reply))) return 1;
    if (!placed(out, sizeof(reply))) return exact_size ? 3 : 1;
    std::memcpy(out, reply, sizeof(reply));
    return 0;
}

extern "C" Word aud_query(void* out, Word size) {
    static constexpr Word reply[] = {1,48,100,4,3,0,1,frame_limit,0,0,8000,192000};
    return query(out, size, reply, false);
}

extern "C" Word aud_completion_info_v1(void* out, Word size) {
    static constexpr Word reply[] = {1,16,1,1,2,0};
    return query(out, size, reply, true);
}

extern "C" Word aud_prepare(void* out, Word size, float rate, Word frames) {
    const auto rate_bits = std::bit_cast<Word>(rate);
    if (size < sizeof(State) || !placed(out, sizeof(State)) || !supported(rate_bits, frames)) return 1;
    State state{magic, frames, rate_bits, fingerprint, sizeof(State), 0xbe800000,
                {0x40600000, 0x3f800000, 0x40000000}, 0, 0, {}, {}, {}};
    std::memcpy(out, &state, sizeof(state));
    return 0;
}

extern "C" Word aud_reset(void* memory) {
    State state;
    if (!state_at(memory, state)) return 1;
    reset_dsp(state);
    std::memcpy(memory, &state, sizeof(state));
    return 0;
}

extern "C" Word aud_release(void* memory) {
    State state;
    if (!state_at(memory, state)) return 1;
    constexpr Word released = 0;
    std::memcpy(memory, &released, sizeof(released));
    return 0;
}

extern "C" Word aud_set_param(void* memory, Word parameter, float value) {
    State state;
    if (!state_at(memory, state)) return 1;
    if (parameter >= 3) return 2;
    std::memcpy(static_cast<char*>(memory) + offsetof(State, parameters) + parameter * sizeof(Word),
                &value, sizeof(value));
    return 0;
}

extern "C" Word aud_completion_read_v1(const void* memory, void* out, Word size) {
    if (size != sizeof(State::report)) return 1;
    if (!placed(memory, sizeof(State))) return 3;
    State state;
    std::memcpy(&state, memory, sizeof(state));
    if (!prepared(state)) return 1;
    if (!placed(out, size) || !disjoint(memory, sizeof(State), out, size)) return 3;
    std::memcpy(out, state.report, size);
    return 0;
}

static Word tap_distance(Word bits) {
    const auto raw = _mm_set_ss(std::bit_cast<float>(bits));
    const auto floor = _mm_max_ss(raw, _mm_set_ss(1.0f));
    return static_cast<Word>(_mm_cvtss_si32(_mm_min_ss(floor, _mm_set_ss(7.0f))));
}

static void render_span(State& state, char* output, Word first, Word stop) {
    const Word distance = tap_distance(state.parameters[0]);
    float delayed = 0.0f;
    for (Word frame = first; frame < stop; ++frame) {
        const Word recent = state.recent[state.recent_head == 0 ? 2 : state.recent_head - 1];
        const Word index = state.history_head >= distance ? state.history_head - distance
                                                         : state.history_head + 7 - distance;
        delayed = std::bit_cast<float>(state.history[index]);
        const float sample = (std::bit_cast<float>(state.pulse) + delayed) + std::bit_cast<float>(recent);
        std::memcpy(output + frame * sizeof(float), &sample, sizeof(sample));
        state.recent[state.recent_head] = state.pulse;
        state.history[state.history_head] = recent;
        state.recent_head = state.recent_head == 2 ? 0 : state.recent_head + 1;
        state.history_head = state.history_head == 6 ? 0 : state.history_head + 1;
        state.pulse ^= 0x80000000;
    }
    state.report[0] = 1 + 2 * static_cast<Word>(delayed > 0.0f);
    state.report[1] = state.parameters[1];
    state.report[2] = state.parameters[2];
    state.report[3] = 0;
}

static Event event_at(const char* records, Word index) {
    Event event;
    std::memcpy(&event, records + index * sizeof(Event), sizeof(Event));
    return event;
}

static Word process(void* memory, void* out, Word frames, const char* records, Word count) {
    State state;
    if (!state_at(memory, state)) return 1;
    if (frames > state.capacity) return 2;
    if (count > frame_limit) return 4;
    const auto audio_bytes = frames * sizeof(float);
    if (count) {
        const auto event_bytes = count * sizeof(Event);
        if (!frames || !placed(records, event_bytes) || !disjoint(memory, sizeof(State), records, event_bytes)
            || !disjoint(out, audio_bytes, records, event_bytes)) return 4;
        Word previous = 0;
        for (Word index = 0; index < count; ++index) {
            const Event event = event_at(records, index);
            if (event.frame < previous || event.frame >= frames || event.parameter >= 3) return 4;
            previous = event.frame;
        }
    }
    if (!frames) return 0;
    if (!placed(out, audio_bytes) || !disjoint(memory, sizeof(State), out, audio_bytes)) return 3;

    if (state.recent_head >= 3) state.recent_head = 0;
    if (state.history_head >= 7) state.history_head = 0;
    const unsigned saved = _mm_getcsr();
    _mm_setcsr(0x9fc0);
    Word first = 0;
    Word cursor = 0;
    while (first < frames) {
        while (cursor < count && event_at(records, cursor).frame == first) {
            const Event event = event_at(records, cursor++);
            state.parameters[event.parameter] = event.value;
        }
        const Word stop = cursor < count ? event_at(records, cursor).frame : frames;
        render_span(state, static_cast<char*>(out), first, stop);
        first = stop;
    }
    _mm_setcsr(saved);
    std::memcpy(memory, &state, sizeof(state));
    return 0;
}

extern "C" Word aud_process(void* memory, const void*, void* out, Word frames) {
    return process(memory, out, frames, nullptr, 0);
}

#ifdef C623_EVENTS
extern "C" Word aud_query_events(void* out, Word size) {
    static constexpr Word reply[] = {1,20,12,4,frame_limit};
    return query(out, size, reply, false);
}

extern "C" Word aud_process_events(void* memory, const void*, void* out, Word frames,
                                   const void* records, Word count) {
    return process(memory, out, frames, static_cast<const char*>(records), count);
}
#endif
