#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <fcntl.h>
#include <io.h>
#include <stdio.h>
#include <string.h>
#include <wchar.h>
#include <xmmintrin.h>
#include "c156_f03_host.h"

enum { capacity = 4096, max_planes = 8, state_words = 29, query_words = 23, callbacks = 8192, warmups = 8 };
static const uint32_t poison = 0xa5a5a5a5u;

struct Event { uint32_t offset, parameter, bits; };
_Static_assert(sizeof(struct Event) == 12, "event wire size");
typedef uint32_t (*Planar)(void *, const float *const *, float *const *, uint32_t);
typedef uint32_t (*PlanarEvents)(void *, const float *const *, float *const *, uint32_t, const struct Event *, uint32_t);

struct Image {
    HMODULE module;
    C156Prepare prepare;
    C156Lifecycle release;
    Planar ordinary;
    PlanarEvents direct;
    C156Read report;
};

struct Witness {
    uint32_t query[query_words], state[state_words], pcm[max_planes][capacity];
};

struct Processor {
    uint32_t state[state_words+2], in[max_planes][capacity+2], out[max_planes][capacity+2];
    const float *sources[max_planes];
    float *targets[max_planes];
    const struct Image *image;
    const struct Witness *reference;
    uint32_t status;
};

static struct Witness witnesses[2];
static struct Processor main_effect[2], extra_effect[2];
static uint32_t ticks[5][callbacks];

static void require(int condition, const char *reason) {
    if (!condition) {
        fprintf(stderr,"%s\n",reason);
        ExitProcess(1);
    }
}

static FARPROC symbol(HMODULE module, const char *name) {
    FARPROC fn = GetProcAddress(module,name);
    require(fn != NULL,name);
    return fn;
}

static struct Image load_image(const wchar_t *path, uint32_t direct, const struct Witness *witness) {
    wchar_t actual[4096];
    DWORD length = GetFullPathNameW(path,4096,actual,NULL);
    require(length > 0 && length < 4096 && _wcsicmp(path,actual) == 0,"absolute admitted image path");
    HMODULE module = LoadLibraryExW(path,NULL,LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32);
    require(module != NULL,"load expected image");
    length = GetModuleFileNameW(module,actual,4096);
    require(length > 0 && length < 4096 && _wcsicmp(path,actual) == 0,"mapped image path");
    struct Image image = {module,(C156Prepare)symbol(module,"aud_prepare"),
        (C156Lifecycle)symbol(module,"aud_release"),(Planar)symbol(module,"aud_process_channels"),NULL,
        (C156Read)symbol(module,"aud_completion_read_v1")};
    uint32_t query[query_words] = {0};
    require(((C156Query)symbol(module,"aud_query"))(query,48) == 0,"shape query");
    require(((C156Query)symbol(module,"aud_completion_info_v1"))(query+12,24) == 0,"completion query");
    if (direct) {
        image.direct = (PlanarEvents)symbol(module,"aud_process_channels_events");
        require(((C156Query)symbol(module,"aud_query_events"))(query+18,20) == 0,"event query");
    } else {
        require(GetProcAddress(module,"aud_process_channels_events") == NULL,"ordinary event export");
    }
    require(memcmp(query,witness->query,sizeof(query)) == 0,"exact query");
    return image;
}

static void read_witness(const wchar_t *root, uint32_t mode, uint32_t frames, uint32_t shape, struct Witness *witness) {
    wchar_t path[4096];
    require(_snwprintf_s(path,4096,_TRUNCATE,L"%ls\\%u-%u-%u.bin",root,mode,frames,shape) > 0,"witness path");
    FILE *file = NULL;
    require(_wfopen_s(&file,path,L"rb") == 0 && file != NULL,"open witness");
    require(fread(witness->query,4,query_words,file) == query_words &&
            fread(witness->state,4,state_words,file) == state_words,"witness headers");
    require(witness->query[5] == (shape ? 8u : 3u) && witness->query[6] == (shape ? 8u : 2u),"witness planes");
    for (uint32_t plane = 0; plane < witness->query[6]; ++plane)
        require(fread(witness->pcm[plane],4,frames,file) == frames,"witness plane");
    require(fgetc(file) == EOF && !ferror(file) && fclose(file) == 0,"witness extent");
}

static uint32_t input_word(uint32_t plane, uint32_t frame) {
    float sample = (float)((int)((frame*(plane+3)+2*plane)%11)-5)*0.25f;
    uint32_t result;
    memcpy(&result,&sample,sizeof(result));
    return result;
}

static void init(struct Processor *p, const struct Image *image, const struct Witness *reference, uint32_t frames) {
    memset(p,0,sizeof(*p));
    p->image = image;
    p->reference = reference;
    for (uint32_t word = 0; word < state_words+2; ++word) p->state[word] = poison;
    for (uint32_t lane = 0; lane < reference->query[5]; ++lane) {
        p->sources[lane] = (const float *)(p->in[lane]+1);
        p->in[lane][0] = p->in[lane][frames+1] = poison;
        for (uint32_t t = 0; t < frames; ++t) p->in[lane][t+1] = input_word(lane,t);
    }
    for (uint32_t lane = 0; lane < reference->query[6]; ++lane) {
        p->targets[lane] = (float *)(p->out[lane]+1);
        for (uint32_t t = 0; t < frames+2; ++t) p->out[lane][t] = poison;
    }
    require(image->prepare(p->state+1,116,48000.0f,capacity) == 0,"prepare exact state");
}

static void process(struct Processor *p, uint32_t frames, const struct Event *events) {
    p->status |= p->image->direct ? p->image->direct(p->state+1,p->sources,p->targets,frames,events,6)
                                 : p->image->ordinary(p->state+1,p->sources,p->targets,frames);
}

static void finish(struct Processor *p, uint32_t frames, uint32_t caller) {
    const struct Witness *expected = p->reference;
    uint32_t report[4];
    require(p->status == 0 && p->state[0] == poison && p->state[state_words+1] == poison,"process and state guards");
    require(memcmp(p->state+1,expected->state,sizeof(expected->state)) == 0,"terminal state");
    for (uint32_t lane = 0; lane < expected->query[5]; ++lane) {
        require(p->in[lane][0] == poison && p->in[lane][frames+1] == poison,"input guards");
        for (uint32_t t = 0; t < frames; ++t) require(p->in[lane][t+1] == input_word(lane,t),"exact input");
    }
    for (uint32_t lane = 0; lane < expected->query[6]; ++lane) {
        require(p->out[lane][0] == poison && p->out[lane][frames+1] == poison,"output guards");
        require(memcmp(p->out[lane]+1,expected->pcm[lane],frames*4) == 0,"final output plane");
    }
    require(p->image->report(p->state+1,report,sizeof(report)) == 0 &&
            memcmp(report,expected->state+25,sizeof(report)) == 0,"completion report");
    require(p->image->release(p->state+1) == 0 && _mm_getcsr() == caller,"release and caller FP mode");
}

static uint32_t difference(LARGE_INTEGER begin, LARGE_INTEGER end) {
    require(end.QuadPart >= begin.QuadPart && (uint64_t)(end.QuadPart-begin.QuadPart) <= UINT32_MAX,"QPC interval");
    return (uint32_t)(end.QuadPart-begin.QuadPart);
}

static void write_words(const uint32_t *words, size_t count) {
    require(fwrite(words,4,count,stdout) == count,"trace output");
}

static void run_cell(const struct Image image[2][2], uint32_t mode, uint32_t frames, uint32_t loaded, uint32_t first) {
    struct Event events[6] = {{0,0,0xbe000000u},{0,3,0x3fc00000u},{frames/3,1,0x40400000u},
        {frames/2,0,0x3fa00000u},{frames/2,3,0x40b00000u},{frames-1,2,0x40a00000u}};
    uint32_t saved = _mm_getcsr();
    uint32_t caller = mode ? 0x3fa5u : 0x7fa0u;
    for (uint32_t backend = 0; backend < 2; ++backend) {
        init(&main_effect[backend],&image[backend][0],&witnesses[0],frames);
        if (loaded) init(&extra_effect[backend],&image[backend][1],&witnesses[1],frames);
    }
    _mm_setcsr(caller);
    for (uint32_t i = 0; i < warmups; ++i) for (uint32_t backend = 0; backend < 2; ++backend) {
        if (loaded) process(&extra_effect[backend],frames,events);
        process(&main_effect[backend],frames,events);
        require(_mm_getcsr() == caller,"warmup caller FP mode");
    }
    for (uint32_t i = 0; i < callbacks; ++i) {
        LARGE_INTEGER start, begin, end;
        require(QueryPerformanceCounter(&start),"clock control start");
        require(QueryPerformanceCounter(&end),"clock control end");
        ticks[0][i] = difference(start,end);
        for (uint32_t order = 0; order < 2; ++order) {
            uint32_t backend = order ^ first ^ (i & 1);
            require(QueryPerformanceCounter(&start),"service start");
            if (loaded) {
                process(&extra_effect[backend],frames,events);
                require(QueryPerformanceCounter(&begin),"target start");
            } else begin = start;
            process(&main_effect[backend],frames,events);
            require(QueryPerformanceCounter(&end),"service end");
            ticks[1+2*backend][i] = difference(begin,end);
            ticks[2+2*backend][i] = difference(start,end);
            require(_mm_getcsr() == caller,"caller FP mode");
        }
    }
    for (uint32_t backend = 0; backend < 2; ++backend) {
        finish(&main_effect[backend],frames,caller);
        if (loaded) finish(&extra_effect[backend],frames,caller);
    }
    _mm_setcsr(saved);
    uint32_t header[5] = {mode,frames,loaded,first,callbacks};
    write_words(header,5);
    for (uint32_t i = 0; i < 5; ++i) write_words(ticks[i],callbacks);
}

int wmain(int argc, wchar_t **argv) {
    require(argc == 11 && wcslen(argv[1]) == 1 && argv[1][0] >= L'0' && argv[1][0] <= L'2',"arguments");
    uint32_t trial = (uint32_t)(argv[1][0]-L'0');
    require(_setmode(_fileno(stdout),_O_BINARY) >= 0,"binary stdout");
    HANDLE thread = GetCurrentThread();
    DWORD_PTR affinity = SetThreadAffinityMask(thread,((DWORD_PTR)1)<<11);
    require(affinity != 0,"logical CPU 11");
    LARGE_INTEGER hz;
    require(QueryPerformanceFrequency(&hz) && hz.QuadPart > 0,"QPC rate");
    uint64_t rate = (uint64_t)hz.QuadPart;
    uint32_t header[6] = {0x3633384du,1,trial,11,(uint32_t)rate,(uint32_t)(rate>>32)};
    write_words(header,6);
    const uint32_t sizes[] = {64,256,4096};
    for (uint32_t mode = 0; mode < 2; ++mode) {
        struct Image images[2][2];
        for (uint32_t shape = 0; shape < 2; ++shape) read_witness(argv[2],mode,sizes[0],shape,&witnesses[shape]);
        for (uint32_t backend = 0; backend < 2; ++backend)
            for (uint32_t shape = 0; shape < 2; ++shape)
                images[backend][shape] = load_image(argv[3+4*mode+2*backend+shape],mode,&witnesses[shape]);
        for (uint32_t size = 0; size < 3; ++size) {
            uint32_t frames = sizes[size];
            for (uint32_t shape = 0; shape < 2; ++shape) read_witness(argv[2],mode,frames,shape,&witnesses[shape]);
            for (uint32_t condition = 0; condition < 2; ++condition) {
                uint32_t loaded = condition ^ ((trial+mode+size)&1);
                run_cell(images,mode,frames,loaded,(trial+mode+size+loaded)&1);
            }
        }
        for (uint32_t backend = 0; backend < 2; ++backend)
            for (uint32_t shape = 0; shape < 2; ++shape) require(FreeLibrary(images[backend][shape].module),"unload image");
    }
    require(SetThreadAffinityMask(thread,affinity) != 0 && fflush(stdout) == 0,"restore affinity and flush");
    return 0;
}
