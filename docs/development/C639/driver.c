enum { calibration_sets = 12, trace_words = 10, control_words = 4 };
static uint32_t records[2*callbacks][trace_words];

static LARGE_INTEGER counter(void) {
    LARGE_INTEGER result;
    require(QueryPerformanceCounter(&result),"QPC read");
    return result;
}

static uint64_t thread_cycles(void) {
    ULONG64 cycles;
    require(QueryThreadCycleTime(GetCurrentThread(),&cycles),"thread cycle read");
    return cycles;
}

static LARGE_INTEGER wait_until(HANDLE timer, uint64_t hz, LARGE_INTEGER deadline) {
    for (unsigned retry = 0; retry < 16; ++retry) {
        LARGE_INTEGER now = counter();
        if (now.QuadPart >= deadline.QuadPart) return now;
        uint64_t remaining = (uint64_t)(deadline.QuadPart-now.QuadPart);
        require(remaining <= 2*hz,"bounded timer interval");
        LARGE_INTEGER due;
        due.QuadPart = -(int64_t)((remaining*10000000u+hz-1)/hz);
        require(SetWaitableTimerEx(timer,&due,0,NULL,NULL,NULL,0),"arm relative one-shot timer");
        require(WaitForSingleObject(timer,2000) == WAIT_OBJECT_0,"paced release wait");
    }
    require(0,"timer consistently wakes early");
    return deadline;
}

static void controls(HANDLE timer, uint64_t hz, uint32_t trial) {
    volatile uint32_t accumulator = 1;
    for (uint32_t i = 0; i < calibration_sets; ++i) {
        for (uint32_t position = 0; position < 3; ++position) {
            uint32_t kind = (position+i+trial)%3;
            uint64_t cycle_start = thread_cycles();
            LARGE_INTEGER start = counter(), limit = start;
            limit.QuadPart += (int64_t)(hz/250);
            if (kind == 1) {
                (void)wait_until(timer,hz,limit);
            } else if (kind == 2) {
                do {
                    for (uint32_t j = 0; j < 64; ++j) accumulator = accumulator*1664525u+1013904223u;
                } while (counter().QuadPart < limit.QuadPart);
            }
            LARGE_INTEGER end = counter();
            uint64_t cycle_end = thread_cycles();
            require(cycle_end >= cycle_start,"monotonic control cycles");
            uint64_t work = cycle_end-cycle_start;
            uint32_t words[control_words] = {kind,difference(start,end),(uint32_t)work,(uint32_t)(work>>32)};
            write_words(words,control_words);
        }
    }
}

static void run_paced(const struct Image image[2][2], uint32_t mode, uint32_t frames, uint32_t loaded, uint32_t first,
                      HANDLE timer, uint64_t hz) {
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
    LARGE_INTEGER origin = counter();
    origin.QuadPart += (int64_t)(2*frames*hz/48000u);
    for (uint32_t i = 0; i < 2*callbacks; ++i) {
        uint32_t backend = (i&1) ^ ((i/2)&1) ^ first;
        uint64_t release_offset = (uint64_t)i*frames*hz/48000u;
        LARGE_INTEGER release = {0};
        release.QuadPart = origin.QuadPart+(int64_t)release_offset;
        LARGE_INTEGER wake = wait_until(timer,hz,release);
        uint64_t cycle_start = thread_cycles(), cycle_target = cycle_start;
        LARGE_INTEGER start = counter(), target = start;
        if (loaded) {
            process(&extra_effect[backend],frames,events);
            cycle_target = thread_cycles();
            target = counter();
        }
        process(&main_effect[backend],frames,events);
        LARGE_INTEGER end = counter();
        uint64_t cycle_end = thread_cycles();
        require(_mm_getcsr() == caller,"paced caller FP mode");
        require(cycle_start <= cycle_target && cycle_target <= cycle_end,"monotonic service cycles");
        uint64_t service_work = cycle_end-cycle_start, target_work = cycle_end-cycle_target;
        uint32_t *row = records[i];
        row[0] = backend;
        row[1] = difference(origin,release);
        row[2] = difference(release,wake);
        row[3] = difference(wake,start);
        row[4] = difference(target,end);
        row[5] = difference(start,end);
        row[6] = (uint32_t)target_work;
        row[7] = (uint32_t)(target_work>>32);
        row[8] = (uint32_t)service_work;
        row[9] = (uint32_t)(service_work>>32);
    }
    for (uint32_t backend = 0; backend < 2; ++backend) {
        finish(&main_effect[backend],frames,caller);
        if (loaded) finish(&extra_effect[backend],frames,caller);
    }
    _mm_setcsr(saved);
    uint32_t header[5] = {mode,frames,loaded,first,callbacks};
    write_words(header,5);
    for (uint32_t i = 0; i < 2*callbacks; ++i) write_words(records[i],trace_words);
}

int wmain(int argc, wchar_t **argv) {
    require(argc == 12 && wcslen(argv[1]) == 1 && argv[1][0] >= L'0' && argv[1][0] <= L'2',"arguments");
    uint32_t trial = (uint32_t)(argv[1][0]-L'0');
    uint32_t frames = wcscmp(argv[2],L"64") == 0 ? 64 : 256;
    require(frames == 64 || wcscmp(argv[2],L"256") == 0,"block size");
    require(_setmode(_fileno(stdout),_O_BINARY) >= 0,"binary stdout");
    HANDLE thread = GetCurrentThread();
    DWORD_PTR affinity = SetThreadAffinityMask(thread,((DWORD_PTR)1)<<11);
    require(affinity != 0,"logical CPU 11");
    HANDLE timer = CreateWaitableTimerExW(NULL,NULL,CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,TIMER_MODIFY_STATE|SYNCHRONIZE);
    require(timer != NULL,"create private high-resolution timer");
    LARGE_INTEGER frequency;
    require(QueryPerformanceFrequency(&frequency) && frequency.QuadPart >= 250 && frequency.QuadPart <= 1000000000,
            "bounded QPC frequency");
    uint64_t hz = (uint64_t)frequency.QuadPart;
    uint32_t header[8] = {0x3633394du,1,trial,11,(uint32_t)hz,(uint32_t)(hz>>32),frames,calibration_sets};
    write_words(header,8);
    controls(timer,hz,trial);
    for (uint32_t mode = 0; mode < 2; ++mode) {
        struct Image images[2][2];
        for (uint32_t shape = 0; shape < 2; ++shape) read_witness(argv[3],mode,frames,shape,&witnesses[shape]);
        for (uint32_t backend = 0; backend < 2; ++backend)
            for (uint32_t shape = 0; shape < 2; ++shape)
                images[backend][shape] = load_image(argv[4+4*mode+2*backend+shape],mode,&witnesses[shape]);
        for (uint32_t condition = 0; condition < 2; ++condition) {
            uint32_t loaded = condition ^ ((trial+mode)&1);
            run_paced(images,mode,frames,loaded,(trial+mode+loaded)&1,timer,hz);
        }
        for (uint32_t backend = 0; backend < 2; ++backend)
            for (uint32_t shape = 0; shape < 2; ++shape) require(FreeLibrary(images[backend][shape].module),"unload image");
    }
    require(CloseHandle(timer) && SetThreadAffinityMask(thread,affinity) != 0 && fflush(stdout) == 0,
            "close timer, restore affinity and flush");
    return 0;
}
