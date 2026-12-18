#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>
#include <xmmintrin.h>

#include "c156_f03_host.h"

enum { capacity = 4096, state_words = 18, warmup_calls = 8, frames_per_arm = 65536, pair_count = 24 };
static const uint32_t poison = 0xa5a5a5a5u;
struct Event { uint32_t offset, parameter, bits; };
_Static_assert(sizeof(struct Event) == 12, "event layout");

struct Image {
    HMODULE module;
    C156Prepare prepare;
    C156Lifecycle release;
    C156Process ordinary;
    C156ProcessEvents events;
    C156Read report;
};

struct Witness {
    uint32_t query[23];
    uint32_t state[state_words];
    uint32_t audio[capacity];
};

struct Times { uint64_t prepare, ticks, cycles; };

static void require(int condition, const char *message) {
    if (!condition) {
        fprintf(stderr, "%s\n", message);
        ExitProcess(1);
    }
}

static FARPROC symbol(HMODULE module, const char *name) {
    FARPROC found = GetProcAddress(module, name);
    require(found != NULL, name);
    return found;
}

static struct Image load(const wchar_t *path, unsigned events, const struct Witness *witness) {
    wchar_t actual[4096];
    DWORD length = GetFullPathNameW(path, 4096, actual, NULL);
    require(length && length < 4096 && _wcsicmp(path, actual) == 0, "absolute image path");
    struct Image image = {0};
    image.module = LoadLibraryExW(path, NULL, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    require(image.module != NULL, "load admitted image");
    length = GetModuleFileNameW(image.module, actual, 4096);
    require(length && length < 4096 && _wcsicmp(path, actual) == 0, "loaded image path");
    image.prepare = (C156Prepare)symbol(image.module, "aud_prepare");
    image.release = (C156Lifecycle)symbol(image.module, "aud_release");
    image.ordinary = (C156Process)symbol(image.module, "aud_process");
    image.report = (C156Read)symbol(image.module, "aud_completion_read_v1");
    uint32_t query[23] = {0};
    require(((C156Query)symbol(image.module,"aud_query"))(query,48) == 0, "shape query");
    require(((C156Query)symbol(image.module,"aud_completion_info_v1"))(query+12,24) == 0, "completion query");
    if (events) {
        image.events = (C156ProcessEvents)symbol(image.module,"aud_process_events");
        require(((C156Query)symbol(image.module,"aud_query_events"))(query+18,20) == 0, "event query");
    } else {
        require(GetProcAddress(image.module,"aud_process_events") == NULL, "ordinary image exposes events");
    }
    require(memcmp(query,witness->query,sizeof(query)) == 0, "query identity");
    return image;
}

static void load_witness(const wchar_t *directory, unsigned mode, uint32_t frames, struct Witness *witness) {
    wchar_t path[4096];
    int written = _snwprintf_s(path,4096,_TRUNCATE,L"%ls\\%u-%u.bin",directory,mode,frames);
    require(written > 0, "witness path");
    FILE *file = NULL;
    require(_wfopen_s(&file,path,L"rb") == 0 && file != NULL, "open witness");
    size_t words = 23 + state_words + frames;
    require(fread(witness,4,words,file) == words && fgetc(file) == EOF && !ferror(file), "exact witness extent");
    require(fclose(file) == 0, "close witness");
}

static struct Times arm(const struct Image *image, const struct Witness *witness, uint32_t frames, HANDLE thread) {
    uint32_t state[state_words+2], output[capacity+2], report[4];
    for (unsigned index=0; index<state_words+2; ++index) state[index]=poison;
    for (unsigned index=0; index<frames+2; ++index) output[index]=poison;
    struct Event events[] = {{0,0,0x40000000u}, {frames/3,1,0x40400000u},
                             {frames/2,0,0x40800000u}, {frames-1,1,0x40a00000u}};
    LARGE_INTEGER start, end;
    require(QueryPerformanceCounter(&start), "prepare clock start");
    require(image->prepare(state+1,72,48000.0f,capacity) == 0, "prepare");
    require(QueryPerformanceCounter(&end) && end.QuadPart >= start.QuadPart, "prepare clock end");
    uint64_t prepare = (uint64_t)(end.QuadPart-start.QuadPart);
    state[6] = 0x7ffffffeu;
    const uint32_t caller = _mm_getcsr();
    uint32_t status=0;
    for (unsigned call=0; call<warmup_calls; ++call) {
        status |= image->events ? image->events(state+1,NULL,output+1,frames,events,4)
                                : image->ordinary(state+1,NULL,output+1,frames);
    }
    require(status == 0 && caller == _mm_getcsr(), "warmup status/FP mode");

    ULONG64 first = 0, last = 0;
    require(QueryThreadCycleTime(thread,&first) && QueryPerformanceCounter(&start), "timed interval start");
    uint32_t calls = frames_per_arm / frames;
    if (image->events) {
        for (uint32_t call=0; call<calls; ++call) status |= image->events(state+1,NULL,output+1,frames,events,4);
    } else {
        for (uint32_t call=0; call<calls; ++call) status |= image->ordinary(state+1,NULL,output+1,frames);
    }
    require(QueryPerformanceCounter(&end) && QueryThreadCycleTime(thread,&last), "timed interval end");
    require(status == 0 && end.QuadPart > start.QuadPart && last > first && caller == _mm_getcsr(), "interval status/FP mode");
    require(state[0] == poison && state[state_words+1] == poison && output[0] == poison && output[frames+1] == poison,
            "state and output bounds");
    require(memcmp(state+1,witness->state,sizeof(witness->state)) == 0, "exact terminal state");
    require(memcmp(output+1,witness->audio,frames*sizeof(uint32_t)) == 0, "exact last PCM block");
    require(image->report(state+1,report,sizeof(report)) == 0 && memcmp(report,witness->state+14,sizeof(report)) == 0,
            "exact completion query");
    require(image->release(state+1) == 0 && caller == _mm_getcsr(), "release status/FP mode");
    return (struct Times){prepare,(uint64_t)(end.QuadPart-start.QuadPart),last-first};
}

int wmain(int argc, wchar_t **argv) {
    require(argc == 7 && wcslen(argv[1]) == 1 && argv[1][0] >= L'0' && argv[1][0] <= L'2', "arguments");
    unsigned trial = (unsigned)(argv[1][0]-L'0');
    HANDLE thread = GetCurrentThread();
    DWORD_PTR affinity = SetThreadAffinityMask(thread,((DWORD_PTR)1)<<11);
    require(affinity != 0, "logical CPU 11 availability");
    LARGE_INTEGER frequency;
    require(QueryPerformanceFrequency(&frequency) && frequency.QuadPart > 0, "QPC frequency");
    printf("clock,%u,%llu,11\n",trial,(unsigned long long)frequency.QuadPart);
    const uint32_t sizes[] = {64,256,4096};
    const unsigned order[4][2] = {{0,1},{0,0},{1,0},{1,1}};
    for (unsigned mode=0; mode<2; ++mode) {
        struct Witness witness;
        load_witness(argv[2],mode,sizes[0],&witness);
        struct Image images[] = {load(argv[3+2*mode],mode,&witness),load(argv[4+2*mode],mode,&witness)};
        require(images[0].module != images[1].module, "separate mapped images");
        for (unsigned size=0; size<3; ++size) {
            uint32_t frames = sizes[size];
            load_witness(argv[2],mode,frames,&witness);
            for (unsigned pair=0; pair<pair_count; ++pair) {
                unsigned slot = (pair+trial)%4;
                struct Times first = arm(&images[order[slot][0]],&witness,frames,thread);
                struct Times second = arm(&images[order[slot][1]],&witness,frames,thread);
                printf("pair,%u,%u,%u,%u,%llu,%llu,%llu,%llu,%llu,%llu\n",mode,frames,pair,slot,
                       (unsigned long long)first.prepare,(unsigned long long)second.prepare,
                       (unsigned long long)first.ticks,(unsigned long long)second.ticks,
                       (unsigned long long)first.cycles,(unsigned long long)second.cycles);
            }
        }
        require(FreeLibrary(images[1].module) && FreeLibrary(images[0].module), "unload admitted images");
    }
    require(SetThreadAffinityMask(thread,affinity) != 0 && fflush(stdout) == 0, "restore affinity and flush");
    return 0;
}
