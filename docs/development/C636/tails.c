enum { callbacks = 8192 };
static uint32_t timings[3][callbacks];

struct Arm {
    uint32_t state[state_words+2];
    uint32_t input[capacity+2];
    uint32_t output[capacity+2];
    uint32_t status;
};

static void init(const struct Image *image, struct Arm *arm, const struct Witness *witness, uint32_t frames) {
    for (size_t i = 0; i < state_words+2; ++i) arm->state[i] = poison;
    for (size_t i = 0; i < frames+2; ++i) arm->output[i] = poison;
    arm->input[0] = arm->input[frames+1] = poison;
    memcpy(arm->input+1, witness->input, frames*sizeof(uint32_t));
    arm->status = image->prepare(arm->state+1,100,48000.0f,capacity);
    require(arm->status == 0, "prepare");
}

static uint32_t one(const struct Image *image, struct Arm *arm, uint32_t frames, const struct Event *events) {
    return image->events ? image->events(arm->state+1, arm->input+1, arm->output+1, frames, events, 4)
                         : image->ordinary(arm->state+1, arm->input+1, arm->output+1, frames);
}

static void finish(const struct Image *image, struct Arm *arm, const struct Witness *witness,
                   uint32_t frames, uint32_t caller) {
    uint32_t report[4];
    require(arm->status == 0 && _mm_getcsr() == caller, "process status and caller FP mode");
    require(arm->state[0] == poison && arm->state[state_words+1] == poison &&
            arm->output[0] == poison && arm->output[frames+1] == poison, "state and output guards");
    require(arm->input[0] == poison && arm->input[frames+1] == poison &&
            memcmp(arm->input+1,witness->input,frames*sizeof(uint32_t)) == 0, "read-only input and guards");
    require(memcmp(arm->state+1,witness->state,sizeof(witness->state)) == 0, "exact terminal state");
    require(memcmp(arm->output+1,witness->audio,frames*sizeof(uint32_t)) == 0, "exact final PCM");
    require(image->report(arm->state+1,report,sizeof(report)) == 0 && memcmp(report,witness->state+21,sizeof(report)) == 0,
            "exact completion report");
    require(image->release(arm->state+1) == 0 && _mm_getcsr() == caller, "release and caller FP mode");
}

static uint32_t elapsed(LARGE_INTEGER start, LARGE_INTEGER end) {
    require(end.QuadPart >= start.QuadPart && (uint64_t)(end.QuadPart-start.QuadPart) <= UINT32_MAX,
            "QPC duration");
    return (uint32_t)(end.QuadPart-start.QuadPart);
}

static void words(const uint32_t *rows, size_t count) {
    require(fwrite(rows,sizeof(*rows),count,stdout) == count, "trace write");
}

static void cell(const struct Image images[2], const struct Witness *witness,
                 uint32_t mode, uint32_t frames, uint32_t first) {
    struct Event events[] = {{0,0,0x40900000u},{frames/3,1,0x40400000u},
                             {frames/2,0,0x40200000u},{frames-1,2,0x40a00000u}};
    struct Arm arm[2];
    uint32_t caller = _mm_getcsr();
    for (uint32_t i = 0; i < 2; ++i) {
        init(&images[i], &arm[i], witness, frames);
        for (uint32_t j = 0; j < warmup_calls; ++j) arm[i].status |= one(&images[i], &arm[i], frames, events);
    }
    for (uint32_t i = 0; i < callbacks; ++i) {
        LARGE_INTEGER start, end;
        require(QueryPerformanceCounter(&start), "empty QPC start");
        require(QueryPerformanceCounter(&end), "empty QPC end");
        timings[0][i] = elapsed(start,end);
        for (uint32_t which = 0; which < 2; ++which) {
            uint32_t index = which ^ first ^ (i & 1);
            require(QueryPerformanceCounter(&start), "process QPC start");
            arm[index].status |= one(&images[index], &arm[index], frames, events);
            require(QueryPerformanceCounter(&end), "process QPC end");
            timings[index+1][i] = elapsed(start,end);
        }
    }
    for (uint32_t i = 0; i < 2; ++i) finish(&images[i], &arm[i], witness, frames, caller);
    uint32_t header[4] = {mode,frames,first,callbacks};
    words(header,4);
    for (uint32_t i = 0; i < 3; ++i) words(timings[i],callbacks);
}

int wmain(int argc, wchar_t **argv) {
    require(argc == 7 && wcslen(argv[1]) == 1 && argv[1][0] >= L'0' && argv[1][0] <= L'2', "arguments");
    uint32_t trial = (uint32_t)(argv[1][0]-L'0');
    require(_setmode(_fileno(stdout), _O_BINARY) >= 0, "binary stdout");
    HANDLE thread = GetCurrentThread();
    DWORD_PTR affinity = SetThreadAffinityMask(thread,((DWORD_PTR)1)<<11);
    require(affinity != 0, "logical CPU 11 availability");
    LARGE_INTEGER frequency;
    require(QueryPerformanceFrequency(&frequency) && frequency.QuadPart > 0, "QPC frequency");
    uint64_t rate = (uint64_t)frequency.QuadPart;
    uint32_t header[6] = {0x3633364d,1,trial,11,(uint32_t)rate,(uint32_t)(rate>>32)};
    words(header,6);
    const uint32_t sizes[] = {64,256,4096};
    for (uint32_t mode = 0; mode < 2; ++mode) {
        struct Witness witness;
        load_witness(argv[2],mode,sizes[0],&witness);
        struct Image images[2] = {load(argv[3+2*mode],mode,&witness),load(argv[4+2*mode],mode,&witness)};
        require(images[0].module != images[1].module, "separate admitted images");
        for (uint32_t i = 0; i < 3; ++i) {
            load_witness(argv[2],mode,sizes[i],&witness);
            cell(images,&witness,mode,sizes[i],(trial+mode+i)&1);
        }
        require(FreeLibrary(images[1].module) && FreeLibrary(images[0].module), "unload admitted images");
    }
    require(SetThreadAffinityMask(thread,affinity) != 0 && fflush(stdout) == 0, "restore affinity and flush");
    return 0;
}
