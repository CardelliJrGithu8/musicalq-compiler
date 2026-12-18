#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <fcntl.h>
#include <io.h>
#include <stdint.h>
#include <stdio.h>
#include <wchar.h>
#include <xmmintrin.h>

#include "c156_f03_host.h"

enum { capacity = 4096, state_words = 11 };
static const uint32_t poison = 0xa5a5a5a5u;

struct Event { uint32_t offset, parameter, bits; };
_Static_assert(sizeof(struct Event) == 12, "event wire extent");
static uint32_t state[state_words + 2], in[capacity + 2], audio[capacity + 2];
static struct Event events[capacity];
static uint32_t before_audio[capacity + 2];
static const uint32_t samples[] = {0xbf800000,0x3e800000,0x3f400000,0xbe000000,0x3f000000,0,0x3f800000,0xbe800000};
static C156Query query, info;
static C156Prepare prepare;
static C156Lifecycle reset, release;
static C156Process process;
static C156ProcessEvents process_events;
static C156Read read_report;

static void require(int condition, const char *message) {
    if (!condition) {
        fputs(message, stderr);
        fputc('\n', stderr);
        ExitProcess(1);
    }
}

static FARPROC symbol(HMODULE module, const char *name) {
    FARPROC fn = GetProcAddress(module, name);
    require(fn != NULL, name);
    return fn;
}

static void write_words(const uint32_t *words, size_t count) {
    require(fwrite(words, sizeof(*words), count, stdout) == count, "stdout write");
}

static void fill(uint32_t *words, size_t count, uint32_t value) {
    for (size_t i = 0; i < count; ++i) words[i] = value;
}

static void begin(void) {
    fill(state, state_words + 2, poison);
    require(prepare(state+1, 44, 48000.0f, capacity) == 0, "prepare");
}

static void observe(uint32_t id, uint32_t use_events, uint32_t count, uint32_t origin,
                    uint32_t event_count, uint32_t buffer_mode, uint32_t expected_status) {
    uint32_t report[6], before_state[state_words + 2];
    for (uint32_t i = 0; i < state_words + 2; ++i) before_state[i] = state[i];
    fill(in, count + 2, poison);
    fill(audio, count + 2, poison);
    for (uint32_t i = 0; i < count; ++i) in[i+1] = samples[(origin+i) % 8];
    if (buffer_mode == 1 || buffer_mode == 2) {
        for (uint32_t i = 0; i < count; ++i) audio[i+1] = in[i+1];
    }
    for (uint32_t i = 0; i < count+2; ++i) before_audio[i] = audio[i];
    const void *source = buffer_mode == 3 ? NULL : buffer_mode == 2 ? audio+2 : buffer_mode == 1 ? audio+1 : in+1;
    void *output = buffer_mode == 3 ? NULL : audio+1;
    uint32_t saved = _mm_getcsr();
    uint32_t caller = id % 2 ? 0x3fa5u : 0x7fa0u;
    _mm_setcsr(caller);
    uint32_t status = use_events ? process_events(state+1, source, output, count, event_count ? events : NULL, event_count)
                                 : process(state+1, source, output, count);
    uint32_t after = _mm_getcsr();
    fill(report, 6, poison);
    uint32_t report_status = read_report(state+1, report+1, 16);
    uint32_t after_read = _mm_getcsr();
    _mm_setcsr(saved);
    require(status == expected_status && report_status == 0, "process or completion status");
    require(caller == after && caller == after_read, "caller FP state");
    require(state[0] == poison && state[state_words+1] == poison && report[0] == poison && report[5] == poison, "report guards");
    require(in[0] == poison && in[count+1] == poison && audio[0] == poison && audio[count+1] == poison, "audio guards");
    for (uint32_t i = 0; i < count; ++i) require(in[i+1] == samples[(origin+i)%8], "readonly input changed");
    if (expected_status || count == 0) {
        for (uint32_t i = 0; i < state_words+2; ++i) require(state[i] == before_state[i], "state changed on refusal or zero");
        for (uint32_t i = 0; i < count+2; ++i) require(audio[i] == before_audio[i], "output changed on refusal or zero");
    }
    uint32_t header[] = {id,use_events,count,origin,event_count,buffer_mode,status,caller,after,after_read};
    write_words(header, sizeof(header)/sizeof(*header));
    write_words(before_state, state_words+2);
    write_words(state, state_words+2);
    write_words(report, 6);
    write_words(before_audio, count+2);
    write_words(audio, count+2);
}

int wmain(int argc, wchar_t **argv) {
    require(argc == 3 && (wcscmp(argv[1], L"ordinary") == 0 || wcscmp(argv[1], L"events") == 0), "arguments");
    uint32_t mode = wcscmp(argv[1], L"events") == 0;
    wchar_t actual[4096];
    DWORD length = GetFullPathNameW(argv[2], 4096, actual, NULL);
    require(length && length < 4096 && _wcsicmp(actual, argv[2]) == 0, "absolute admitted image path");
    HMODULE module = LoadLibraryExW(argv[2], NULL, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    require(module != NULL, "load admitted image");
    length = GetModuleFileNameW(module, actual, 4096);
    require(length && length < 4096 && _wcsicmp(actual, argv[2]) == 0, "loaded image path");
    query = (C156Query)symbol(module,"aud_query");
    info = (C156Query)symbol(module,"aud_completion_info_v1");
    prepare = (C156Prepare)symbol(module,"aud_prepare");
    reset = (C156Lifecycle)symbol(module,"aud_reset");
    release = (C156Lifecycle)symbol(module,"aud_release");
    process = (C156Process)symbol(module,"aud_process");
    read_report = (C156Read)symbol(module,"aud_completion_read_v1");
    if (mode) process_events = (C156ProcessEvents)symbol(module,"aud_process_events");
    else require(GetProcAddress(module,"aud_process_events") == NULL,"ordinary image has event process");
    uint32_t descriptor[12], completion[6], event_descriptor[5] = {0};
    require(query(descriptor,48) == 0 && info(completion,24) == 0, "query status");
    if (mode) require(((C156Query)symbol(module,"aud_query_events"))(event_descriptor,20) == 0, "event query status");
    require(_setmode(_fileno(stdout), _O_BINARY) >= 0, "binary stdout");
    uint32_t header[] = {0x3532364du,1,mode,mode ? 12u : 8u};
    write_words(header,4); write_words(descriptor,12); write_words(completion,6); write_words(event_descriptor,5);
    begin(); observe(0,0,8,0,0,0,0);
    begin(); observe(1,0,3,0,0,0,0); observe(2,0,5,3,0,0,0); observe(3,0,0,8,0,3,0);
    begin(); observe(4,0,8,0,0,1,0);
    begin(); observe(5,0,capacity,0,0,0,0);
    observe(6,0,8,0,0,2,3); observe(7,0,8,0,0,3,3);
    if (mode) {
        begin(); events[0]=(struct Event){0,0,0x3f000000}; events[1]=(struct Event){0,0,0x3f800000};
        events[2]=(struct Event){2,1,0x3f400000}; observe(8,1,8,0,3,0,0);
        begin();
        for (uint32_t i=0; i<capacity; ++i) events[i]=(struct Event){i/2,i%2,0x3f800000+(i%4)*0x100000};
        observe(9,1,capacity,0,capacity,1,0);
        events[0]=(struct Event){0,0,0x3f800000}; events[1]=(struct Event){7,2,0x3f800000}; observe(10,1,8,0,2,0,4);
        events[1]=(struct Event){8,0,0x3f800000}; observe(11,1,8,0,2,0,4);
    }
    require(reset(state+1) == 0 && release(state+1) == 0 && FreeLibrary(module), "cleanup");
    require(fflush(stdout) == 0, "stdout flush");
    return 0;
}
