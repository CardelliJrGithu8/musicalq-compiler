#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <fcntl.h>
#include <io.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>
#include <xmmintrin.h>

#include "c156_f03_host.h"

enum { capacity = 4096, planes = 8, max_state = 25 };
enum BufferMode {
    separate, crossed, embedded_outputs, embedded_inputs, coincident_outputs,
    partial_input, state_output, null_arrays, invalid_index, invalid_frame, events_in_output
};
struct Event { uint32_t offset, parameter, bits; };
typedef uint32_t (*Planar)(void *, const float *const *, float *const *, uint32_t);
typedef uint32_t (*PlanarEvents)(void *, const float *const *, float *const *, uint32_t,
                                 const struct Event *, uint32_t);
_Static_assert(sizeof(struct Event) == 12, "event record");

static const uint32_t poison = 0xa5a5a5a5u;
static uint32_t state[max_state + 2], inputs, outputs, state_words;
static _Alignas(8) float dry[planes][capacity + 4], wet[planes][capacity + 4];
static float before_audio[planes][capacity + 4];
static struct Event events[capacity];
static C156Prepare prepare;
static C156Read read_report;
static Planar process;
static PlanarEvents process_events;

static void require(int condition, const char *message) {
    if (!condition) {
        fprintf(stderr, "%s\n", message);
        ExitProcess(1);
    }
}

static FARPROC symbol(HMODULE module, const char *name) {
    FARPROC function = GetProcAddress(module, name);
    require(function != NULL, name);
    return function;
}

static void write_words(const void *words, size_t count) {
    require(fwrite(words, sizeof(uint32_t), count, stdout) == count, "stdout write");
}

static void begin(void) {
    memset(state, 0xa5, sizeof(state));
    require(prepare(state + 1, state_words * 4, 48000.0f, capacity) == 0, "prepare");
}

static float sample(uint32_t frame, uint32_t channel) {
    return ((int32_t)((frame * (channel + 3) + 2 * channel) % 11) - 5) * 0.25f;
}

static void push_event(uint32_t *used, uint32_t offset, uint32_t parameter, uint32_t bits) {
    require(*used < capacity, "event capacity");
    events[(*used)++] = (struct Event){offset, parameter, bits};
}

static uint32_t sparse(uint32_t origin, uint32_t frames) {
    static const uint32_t distances[] = {0x40600000,0x40500000,0,0xbf800000,
                                        0x41880000,0x40900000,0x3f800000,0x40e00000};
    uint32_t used = 0;
    for (uint32_t offset = 0; offset < frames; ++offset) {
        uint32_t frame = origin + offset;
        if (frame % 7 == 0) push_event(&used, offset, 0, distances[(frame / 7) % 8]);
        if (frame == 6) {
            push_event(&used, offset, 1, 0x40800000);
            push_event(&used, offset, 1, 0x40a00000);
            push_event(&used, offset, 2, 0xc0400000);
        } else if (frame == 64) {
            push_event(&used, offset, 1, 0x80000000);
            push_event(&used, offset, 2, 0x41000000);
        } else if (frame == capacity - 1) {
            push_event(&used, offset, 1, 0x40e00000);
            push_event(&used, offset, 2, 0x40000000);
        }
    }
    return used;
}

static uint32_t word(const float *value) {
    uint32_t result;
    memcpy(&result, value, sizeof(result));
    return result;
}

static void observe(uint32_t id, uint32_t direct, uint32_t frames, uint32_t origin,
                    uint32_t count, enum BufferMode mode, uint32_t expected_status) {
    const float *input[planes];
    float *output[planes];
    uint32_t before_state[max_state + 2], report[6];
    const struct Event *event_pointer = count ? events : NULL;
    memcpy(before_state, state, sizeof(state));
    memset(wet, 0xa5, sizeof(wet));
    for (uint32_t ch = 0; ch < inputs; ++ch) {
        input[ch] = dry[ch] + 2;
        for (uint32_t frame = 0; frame < frames; ++frame) dry[ch][frame + 2] = sample(origin + frame, ch);
    }
    for (uint32_t ch = 0; ch < outputs; ++ch) output[ch] = wet[ch] + 2;
    const float *const *source = inputs ? input : NULL;
    float *const *destination = output;

    switch (mode) {
    case crossed:
        require(inputs >= 2, "crossed input geometry");
        memcpy(output[1], input[0], frames * sizeof(float));
        memcpy(output[0], input[1], frames * sizeof(float));
        input[0] = output[1];
        input[1] = output[0];
        break;
    case embedded_outputs:
        memcpy(output[0], output, outputs * sizeof(*output));
        destination = (float *const *)(void *)output[0];
        break;
    case embedded_inputs:
        memcpy(output[1], input, inputs * sizeof(*input));
        source = (const float *const *)(const void *)output[1];
        break;
    case coincident_outputs: output[outputs - 1] = output[0]; break;
    case partial_input: input[0] = output[0] + 1; break;
    case state_output: output[outputs - 1] = (float *)(void *)(state + state_words); break;
    case null_arrays: source = NULL; destination = NULL; break;
    case events_in_output:
        memcpy(output[outputs - 1], events, count * sizeof(*events));
        event_pointer = (const struct Event *)(const void *)output[outputs - 1];
        break;
    default: break;
    }
    memcpy(before_audio, wet, sizeof(wet));
    uint32_t saved = _mm_getcsr(), caller = id % 2 ? 0x3fa5u : 0xffe0u;
    _mm_setcsr(caller);
    uint32_t status = direct ? process_events(state + 1, source, destination, frames, event_pointer, count)
                             : process(state + 1, source, destination, frames);
    uint32_t processed = _mm_getcsr();
    memset(report, 0xa5, sizeof(report));
    uint32_t report_status = read_report(state + 1, report + 1, 16);
    uint32_t reported = _mm_getcsr();
    _mm_setcsr(saved);
    if (status != expected_status || report_status != 0)
        fprintf(stderr, "case %u status %u, expected %u, report %u\n", id, status, expected_status, report_status);
    require(status == expected_status && report_status == 0, "process and report status");
    require(caller == processed && caller == reported, "caller FP state");
    require(state[0] == poison && state[state_words + 1] == poison, "state guards");
    require(report[0] == poison && report[5] == poison, "report guards");
    for (uint32_t ch = 0; ch < outputs; ++ch) {
        require(word(wet[ch]) == poison && word(wet[ch] + 1) == poison, "leading plane guards");
        require(word(wet[ch] + frames + 2) == poison && word(wet[ch] + frames + 3) == poison, "trailing plane guards");
    }
    for (uint32_t ch = 0; ch < inputs; ++ch)
        for (uint32_t frame = 0; frame < frames; ++frame)
            require(dry[ch][frame + 2] == sample(origin + frame, ch), "readonly inputs changed");
    if (status || frames == 0) {
        require(memcmp(wet, before_audio, sizeof(wet)) == 0, "output changed on refusal or zero frames");
        require(memcmp(state, before_state, sizeof(state)) == 0, "state changed on refusal or zero frames");
    }
    uint32_t header[] = {id,direct,frames,origin,count,(uint32_t)mode,status,caller,processed,reported};
    write_words(header, 10);
    write_words(state + 1, state_words);
    write_words(report + 1, 4);
    if (!status) for (uint32_t ch = 0; ch < outputs; ++ch) write_words(wet[ch] + 2, frames);
}

int wmain(int argc, wchar_t **argv) {
    require(argc == 6, "arguments");
    uint32_t direct = wcscmp(argv[1], L"events") == 0;
    require(direct || wcscmp(argv[1], L"ordinary") == 0, "event selection");
    inputs = (uint32_t)wcstoul(argv[3], NULL, 10);
    outputs = (uint32_t)wcstoul(argv[4], NULL, 10);
    require(inputs <= planes && outputs >= 2 && outputs <= planes, "plane geometry");
    require(wcscmp(argv[5], L"plain") == 0 || wcscmp(argv[5], L"rings") == 0, "storage selection");
    state_words = wcscmp(argv[5], L"rings") == 0 ? 25 : 12;
    wchar_t actual[4096];
    DWORD length = GetFullPathNameW(argv[2], 4096, actual, NULL);
    require(length && length < 4096 && _wcsicmp(actual, argv[2]) == 0, "absolute admitted image path");
    HMODULE module = LoadLibraryExW(argv[2], NULL, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    require(module != NULL, "load admitted image");
    length = GetModuleFileNameW(module, actual, 4096);
    require(length && length < 4096 && _wcsicmp(actual, argv[2]) == 0, "loaded image path");
    prepare = (C156Prepare)symbol(module, "aud_prepare");
    read_report = (C156Read)symbol(module, "aud_completion_read_v1");
    process = (Planar)symbol(module, "aud_process_channels");
    require(!GetProcAddress(module, "aud_process") && !GetProcAddress(module, "aud_process_events"), "scalar family absent");
    uint32_t query[12], info[6], event_query[5] = {0};
    require(((C156Query)symbol(module, "aud_query"))(query, 48) == 0, "query");
    require(((C156Query)symbol(module, "aud_completion_info_v1"))(info, 24) == 0, "completion info");
    if (direct) {
        process_events = (PlanarEvents)symbol(module, "aud_process_channels_events");
        require(((C156Query)symbol(module, "aud_query_events"))(event_query, 20) == 0, "event query");
    } else {
        require(!GetProcAddress(module, "aud_process_channels_events") && !GetProcAddress(module, "aud_query_events"),
                "event family absent");
    }
    require(_setmode(_fileno(stdout), _O_BINARY) >= 0, "binary stdout");
    uint32_t header[] = {0x31353543,1,inputs,outputs,state_words,direct};
    write_words(header, 6); write_words(query, 12); write_words(info, 6); write_words(event_query, 5);

    begin(); observe(0,0,capacity,0,0,separate,0);
    begin(); observe(1,0,6,0,0,separate,0);
    observe(2,0,1,6,0,separate,0);
    observe(3,0,0,7,0,null_arrays,0);
    observe(4,0,17,7,0,separate,0);
    begin(); observe(5,0,16,0,0,embedded_outputs,0);
    if (inputs) {
        begin(); observe(6,0,16,0,0,crossed,0);
        begin(); observe(7,0,24,0,0,embedded_inputs,0);
        observe(8,0,8,0,0,partial_input,3);
    }
    observe(9,0,8,0,0,coincident_outputs,3);
    observe(10,0,1,0,0,state_output,3);
    if (direct) {
        begin(); observe(11,1,capacity,0,sparse(0,capacity),separate,0);
        begin(); observe(12,1,6,0,sparse(0,6),separate,0);
        observe(13,1,1,6,sparse(6,1),separate,0);
        observe(14,1,0,7,0,null_arrays,0);
        observe(15,1,capacity-7,7,sparse(7,capacity-7),embedded_outputs,0);
        for (uint32_t i = 0; i < capacity; ++i)
            events[i] = (struct Event){i / 2, 1 + i % 2, 0x3f800000 + (i % 4) * 0x100000};
        begin(); observe(16,1,capacity,0,capacity,separate,0);
        events[0] = (struct Event){0,1,0x3f800000};
        events[1] = (struct Event){7,3,0x3f800000}; observe(17,1,8,0,2,invalid_index,4);
        events[1] = (struct Event){8,1,0x3f800000}; observe(18,1,8,0,2,invalid_frame,4);
        observe(19,1,8,0,1,events_in_output,4);
        begin(); observe(20,1,24,0,sparse(0,24),inputs ? crossed : embedded_outputs,0);
    }
    require(fflush(stdout) == 0 && FreeLibrary(module), "close capture and image");
    return 0;
}
