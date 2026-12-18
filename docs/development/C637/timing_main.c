enum { sets_per_cell = 16, configs = 4 };

int wmain(int argc, wchar_t **argv) {
    require(argc == 11 && wcslen(argv[1]) == 1 && argv[1][0] >= L'0' && argv[1][0] <= L'2', "arguments");
    unsigned trial = (unsigned)(argv[1][0]-L'0');
    HANDLE thread = GetCurrentThread();
    DWORD_PTR affinity = SetThreadAffinityMask(thread,((DWORD_PTR)1)<<11);
    require(affinity != 0, "logical CPU 11 availability");
    LARGE_INTEGER frequency;
    require(QueryPerformanceFrequency(&frequency) && frequency.QuadPart > 0, "QPC frequency");
    printf("clock,%u,%llu,11\n",trial,(unsigned long long)frequency.QuadPart);
    const uint32_t sizes[] = {64,256,4096};
    const unsigned orders[configs][configs] = {{0,1,3,2},{1,2,0,3},{2,3,1,0},{3,0,2,1}};
    for (unsigned mode = 0; mode < 2; ++mode) {
        struct Witness witness;
        load_witness(argv[2],mode,sizes[0],&witness);
        struct Image images[configs];
        for (unsigned config = 0; config < configs; ++config) {
            images[config] = load(argv[3+configs*mode+config],mode,&witness);
            for (unsigned prior = 0; prior < config; ++prior)
                require(images[config].module != images[prior].module, "distinct mapped images");
        }
        for (unsigned size = 0; size < 3; ++size) {
            uint32_t frames = sizes[size];
            load_witness(argv[2],mode,frames,&witness);
            for (unsigned set = 0; set < sets_per_cell; ++set) {
                unsigned slot = (set+trial+mode+size)%configs;
                struct Times observed[2*configs];
                for (unsigned arm_index = 0; arm_index < 2*configs; ++arm_index) {
                    unsigned position = arm_index < configs ? arm_index : 2*configs-1-arm_index;
                    observed[arm_index] = arm(&images[orders[slot][position]],&witness,frames,thread);
                }
                printf("set,%u,%u,%u,%u",mode,frames,set,slot);
                for (unsigned i = 0; i < 2*configs; ++i)
                    printf(",%llu,%llu,%llu",(unsigned long long)observed[i].prepare,
                           (unsigned long long)observed[i].ticks,(unsigned long long)observed[i].cycles);
                putchar('\n');
            }
        }
        for (unsigned config = 0; config < configs; ++config)
            require(FreeLibrary(images[config].module), "unload admitted image");
    }
    require(SetThreadAffinityMask(thread,affinity) != 0 && fflush(stdout) == 0, "restore affinity and flush");
    return 0;
}
