/* Included by the retained C571 host after its schedule and sample helpers. */
struct Guard {
    uint8_t *allocation, *accessible, *data;
    size_t committed, extent, padding;
};

static size_t guard_page;
static int guard_tail;
static unsigned guard_allocations, read_only_extents, alignment_words;
static struct Guard guarded_state;

static void protection_at(const void *address, DWORD protection) {
    MEMORY_BASIC_INFORMATION region;
    require(VirtualQuery(address, &region, sizeof(region)) == sizeof(region), "query guard page");
    require(region.State == MEM_COMMIT && region.Protect == protection, "guard page protection");
}

static struct Guard create_guard(size_t extent, size_t alignment) {
    size_t padding = guard_tail ? (alignment - extent % alignment) % alignment : 0;
    size_t committed = ((extent + padding + guard_page - 1) / guard_page) * guard_page;
    require(extent > 0 && extent <= 12u * capacity, "guard extent");
    uint8_t *base = VirtualAlloc(NULL, committed + 2 * guard_page, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    require(base != NULL, "guard allocation");
    uint8_t *accessible = base + guard_page, *end = accessible + committed;
    DWORD old;
    require(VirtualProtect(base, guard_page, PAGE_NOACCESS, &old) && old == PAGE_READWRITE,
            "protect leading page");
    require(VirtualProtect(end, guard_page, PAGE_NOACCESS, &old) && old == PAGE_READWRITE,
            "protect trailing page");
    uint8_t *data = guard_tail ? end - (extent + padding) : accessible;
    protection_at(base + guard_page - 1, PAGE_NOACCESS);
    protection_at(end, PAGE_NOACCESS);
    protection_at(data, PAGE_READWRITE);
    require((uintptr_t)data % alignment == 0, "guard payload alignment");
    require(guard_tail ? data + extent + padding == end : data == accessible, "guard adjacent");
    memset(data, 0xa5, extent + padding);
    ++guard_allocations;
    require(padding == 0 || padding == sizeof(uint32_t), "pointer table pad");
    alignment_words += padding != 0;
    return (struct Guard){base, accessible, data, committed, extent, padding};
}

static void readonly(struct Guard region) {
    DWORD old;
    require(VirtualProtect(region.accessible, region.committed, PAGE_READONLY, &old) && old == PAGE_READWRITE,
            "protect read-only extent");
    protection_at(region.data + region.extent - 1, PAGE_READONLY);
    ++read_only_extents;
}

static void dispose(struct Guard region) {
    if (region.allocation) {
        if (region.padding) {
            uint32_t pad;
            memcpy(&pad, region.data + region.extent, sizeof(pad));
            require(pad == poison, "alignment padding changed");
        }
        require(VirtualFree(region.allocation, 0, MEM_RELEASE) != 0, "free guarded region");
    }
}

static void init_guards(const wchar_t *mode) {
    guard_tail = wcscmp(mode, L"tail") == 0;
    require(guard_tail || wcscmp(mode, L"head") == 0, "guard orientation");
    SYSTEM_INFO info;
    GetSystemInfo(&info);
    guard_page = (size_t)info.dwPageSize;
    require(guard_page >= 4096 && (guard_page & (guard_page - 1)) == 0, "Windows page size");
    guarded_state = create_guard(state_words * sizeof(uint32_t), _Alignof(uint32_t));
}

static void prepare_guarded(void) {
    memset(state, 0xa5, sizeof(state));
    memset(guarded_state.data, 0xa5, guarded_state.extent);
    require(prepare(guarded_state.data, state_words * 4u, 48000.0f, capacity) == 0, "prepare");
    memcpy(state + 1, guarded_state.data, guarded_state.extent);
}

static void observe(uint32_t id, uint32_t direct, uint32_t frames, uint32_t origin,
                    uint32_t count, enum BufferMode mode, uint32_t expected_status) {
    uint32_t before_state[max_state + 2];
    memcpy(before_state, state, sizeof(state));
    memcpy(guarded_state.data, state + 1, guarded_state.extent);
    struct Guard dry[planes] = {0}, wet[planes] = {0};
    struct Guard in_array = {0}, out_array = {0}, events_region = {0};
    struct Guard report = create_guard(4 * sizeof(uint32_t), _Alignof(uint32_t));
    const float **in = NULL;
    float **out = NULL;
    const float *const *source = NULL;
    float *const *destination = NULL;
    const struct Event *event_pointer = NULL;
    size_t samples = (size_t)frames * sizeof(float);
    if (frames) {
        if (inputs) {
            in_array = create_guard(inputs * sizeof(*in), _Alignof(float *));
            in = (const float **)(void *)in_array.data;
        }
        out_array = create_guard(outputs * sizeof(*out), _Alignof(float *));
        out = (float **)(void *)out_array.data;
        for (uint32_t ch = 0; ch < inputs; ++ch) {
            dry[ch] = create_guard(samples, _Alignof(float));
            float *plane = (float *)(void *)dry[ch].data;
            for (uint32_t i = 0; i < frames; ++i) plane[i] = sample(origin + i, ch);
            in[ch] = plane;
            readonly(dry[ch]);
        }
        for (uint32_t ch = 0; ch < outputs; ++ch) {
            int embedded = (mode == embedded_outputs && ch == 0) || (mode == embedded_inputs && ch == 1);
            wet[ch] = create_guard(samples, embedded ? _Alignof(float *) : _Alignof(float));
            out[ch] = (float *)(void *)wet[ch].data;
        }
        source = in;
        destination = out;
    } else {
        require(mode == null_arrays && count == 0, "zero-frame geometry");
    }
    if (count) {
        events_region = create_guard((size_t)count * sizeof(*events), _Alignof(struct Event));
        memcpy(events_region.data, events, events_region.extent);
        event_pointer = (const struct Event *)(const void *)events_region.data;
        readonly(events_region);
    }
    switch (mode) {
    case crossed:
        require(inputs >= 2, "crossed geometry");
        memcpy(out[1], in[0], samples);
        memcpy(out[0], in[1], samples);
        in[0] = out[1];
        in[1] = out[0];
        break;
    case embedded_outputs:
        require(outputs * sizeof(*out) <= samples, "embedded output table extent");
        memcpy(out[0], out, outputs * sizeof(*out));
        destination = (float *const *)(void *)out[0];
        break;
    case embedded_inputs:
        require(inputs * sizeof(*in) <= samples, "embedded input table extent");
        memcpy(out[1], in, inputs * sizeof(*in));
        source = (const float *const *)(const void *)out[1];
        break;
    case coincident_outputs: out[outputs - 1] = out[0]; break;
    case partial_input: in[0] = out[0] + 1; break;
    case state_output:
        out[outputs - 1] = (float *)(void *)(guarded_state.data + ((id == 24 ? 25u : state_words) - 1u) * 4u);
        break;
    case events_in_output:
        require(events_region.extent <= samples, "event alias extent");
        memcpy(out[outputs - 1], events, events_region.extent);
        event_pointer = (const struct Event *)(const void *)out[outputs - 1];
        break;
    default: break;
    }
    if (in_array.allocation) readonly(in_array);
    if (out_array.allocation) readonly(out_array);
    if (samples)
        for (uint32_t ch = 0; ch < outputs; ++ch) memcpy(before_audio[ch], wet[ch].data, samples);

    uint32_t saved = _mm_getcsr(), caller = id % 2 ? 0x3fa5u : 0xffe0u;
    _mm_setcsr(caller);
    uint32_t status = direct ? process_events(guarded_state.data, source, destination, frames, event_pointer, count)
                             : process(guarded_state.data, source, destination, frames);
    uint32_t processed = _mm_getcsr();
    uint32_t report_status = read_report(guarded_state.data, report.data, 16);
    uint32_t reported = _mm_getcsr();
    _mm_setcsr(saved);
    memcpy(state + 1, guarded_state.data, guarded_state.extent);
    if (status != expected_status || report_status != 0)
        fprintf(stderr, "case %u status %u, expected %u, report %u\n", id, status, expected_status, report_status);
    require(status == expected_status && report_status == 0, "guarded process and report status");
    require(caller == processed && caller == reported, "caller FP state");
    if (status || frames == 0) {
        require(memcmp(state, before_state, sizeof(state)) == 0, "state changed on refusal or zero");
        if (samples)
            for (uint32_t ch = 0; ch < outputs; ++ch)
                require(memcmp(wet[ch].data, before_audio[ch], samples) == 0, "output changed on refusal");
    }
    uint32_t header[] = {id,direct,frames,origin,count,(uint32_t)mode,status,caller,processed,reported};
    write_words(header, 10);
    write_words(state + 1, state_words);
    write_words(report.data, 4);
    if (!status && samples)
        for (uint32_t ch = 0; ch < outputs; ++ch) write_words(wet[ch].data, frames);
    for (uint32_t ch = 0; ch < inputs; ++ch) dispose(dry[ch]);
    for (uint32_t ch = 0; ch < outputs; ++ch) dispose(wet[ch]);
    dispose(in_array);
    dispose(out_array);
    dispose(events_region);
    dispose(report);
}

static void close_guards(void) {
    dispose(guarded_state);
    fprintf(stderr, "guards=%s page=%zu allocations=%u readonly=%u alignment_words=%u\n",
            guard_tail ? "tail" : "head", guard_page, guard_allocations, read_only_extents, alignment_words);
}
