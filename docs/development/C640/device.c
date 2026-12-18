#include <mmdeviceapi.h>
#include <audioclient.h>
#include <mmreg.h>

#pragma comment(lib,"ole32.lib")

enum { packets = 96, max_empty_events = 16, packet_header_words = 19 };
// Windows SDK 10.0.26100 mmdeviceapi.h and audioclient.h UUIDs.
static const GUID enumerator_class = {0xbcde0395,0xe52f,0x467c,{0x8e,0x3d,0xc4,0x57,0x92,0x91,0x69,0x2e}};
static const GUID enumerator_iid = {0xa95664d2,0x9614,0x4f35,{0xa7,0x46,0xde,0x8d,0xb6,0x36,0x17,0xe6}};
static const GUID audio_client_iid = {0x1cb9ad4c,0xdbfa,0x4c32,{0xb1,0x78,0xc2,0xf5,0x68,0xa7,0x03,0xb2}};
static const GUID render_client_iid = {0xf294acfc,0x3146,0x4483,{0xa7,0xbf,0xad,0xdc,0xa7,0xc2,0x60,0xe2}};
static const GUID audio_clock_iid = {0xcd63314f,0x3fba,0x4a1b,{0x81,0x2c,0xef,0x96,0x35,0x87,0x28,0xe7}};
static const GUID float_subtype = {3,0,0x10,{0x80,0,0,0xaa,0,0x38,0x9b,0x71}};
static uint32_t pcm[packets][10][capacity];
static uint32_t packet_headers[packets][packet_header_words];

struct Device {
    IMMDeviceEnumerator *enumerator;
    IMMDevice *endpoint;
    IAudioClient *client;
    IAudioRenderClient *render;
    IAudioClock *clock;
    WAVEFORMATEX *format;
    HANDLE ready;
    UINT32 frames;
    UINT64 audio_hz;
    REFERENCE_TIME period;
    REFERENCE_TIME minimum_period;
};

static void hr(HRESULT value, const char *reason) {
    if (FAILED(value)) {
        fprintf(stderr,"%s: 0x%08lx\n",reason,(unsigned long)value);
        ExitProcess(1);
    }
}

static LARGE_INTEGER counter(void) {
    LARGE_INTEGER value;
    require(QueryPerformanceCounter(&value),"QPC read");
    return value;
}

static uint64_t thread_cycles(void) {
    ULONG64 value;
    require(QueryThreadCycleTime(GetCurrentThread(),&value),"thread cycle read");
    return value;
}

static void write_words(const uint32_t *words, size_t count) {
    require(fwrite(words,4,count,stdout) == count,"trace output");
}

static struct Device inspect_device(void) {
    struct Device device = {0};
    hr(CoInitializeEx(NULL,COINIT_MULTITHREADED),"CoInitializeEx");
    hr(CoCreateInstance(&enumerator_class,NULL,CLSCTX_INPROC_SERVER,&enumerator_iid,
                        (void **)&device.enumerator),"endpoint enumerator");
    hr(IMMDeviceEnumerator_GetDefaultAudioEndpoint(device.enumerator,eRender,eMultimedia,&device.endpoint),
       "default multimedia render endpoint");
    hr(IMMDevice_Activate(device.endpoint,&audio_client_iid,CLSCTX_INPROC_SERVER,NULL,(void **)&device.client),
       "activate endpoint client");
    hr(IAudioClient_GetMixFormat(device.client,&device.format),"endpoint mix format");
    require(device.format != NULL,"mix description");
    hr(IAudioClient_GetDevicePeriod(device.client,&device.period,&device.minimum_period),"endpoint device period");
    require(device.period > 0 && device.minimum_period > 0 && device.period <= UINT32_MAX &&
            device.minimum_period <= UINT32_MAX,"device period range");
    return device;
}

static int accepts(const WAVEFORMATEX *format) {
    int floating = format->wFormatTag == WAVE_FORMAT_IEEE_FLOAT;
    if (format->wFormatTag == WAVE_FORMAT_EXTENSIBLE && format->cbSize >= 22) {
        const WAVEFORMATEXTENSIBLE *ext = (const WAVEFORMATEXTENSIBLE *)format;
        floating = ext->Samples.wValidBitsPerSample == 32 && memcmp(&ext->SubFormat,&float_subtype,16) == 0;
    }
    return floating && format->nChannels == 2 && format->wBitsPerSample == 32 && format->nBlockAlign == 8 &&
           format->nSamplesPerSec >= 8000 && format->nSamplesPerSec <= 192000;
}

static void close_device(struct Device *device) {
    if (device->clock) IAudioClock_Release(device->clock);
    if (device->render) IAudioRenderClient_Release(device->render);
    IAudioClient_Release(device->client);
    if (device->ready) require(CloseHandle(device->ready),"close render event");
    CoTaskMemFree(device->format);
    IMMDevice_Release(device->endpoint);
    IMMDeviceEnumerator_Release(device->enumerator);
    CoUninitialize();
}

static void open_stream(struct Device *device) {
    require(accepts(device->format),"shared stereo binary32 format");
    device->ready = CreateEventW(NULL,FALSE,FALSE,NULL);
    require(device->ready != NULL,"render event");
    hr(IAudioClient_Initialize(device->client,AUDCLNT_SHAREMODE_SHARED,AUDCLNT_STREAMFLAGS_EVENTCALLBACK,0,0,
                              device->format,NULL),"initialize shared event render");
    hr(IAudioClient_SetEventHandle(device->client,device->ready),"set render event");
    hr(IAudioClient_GetBufferSize(device->client,&device->frames),"get shared buffer size");
    require(device->frames > 0 && device->frames <= capacity,"bounded device capacity");
    hr(IAudioClient_GetService(device->client,&render_client_iid,(void **)&device->render),"render service");
    hr(IAudioClient_GetService(device->client,&audio_clock_iid,(void **)&device->clock),"audio clock service");
    hr(IAudioClock_GetFrequency(device->clock,&device->audio_hz),"device clock frequency");
    require(device->audio_hz > 0,"valid device clock rate");
    BYTE *buffer = NULL;
    hr(IAudioRenderClient_GetBuffer(device->render,device->frames,&buffer),"prime render buffer");
    require(buffer != NULL,"prime render pointer");
    hr(IAudioRenderClient_ReleaseBuffer(device->render,device->frames,AUDCLNT_BUFFERFLAGS_SILENT),"prime silence");
}

static void put64(uint32_t *words, uint64_t value) {
    words[0] = (uint32_t)value;
    words[1] = (uint32_t)(value>>32);
}

static void guards(struct Processor *p, uint32_t extent, uint32_t frames) {
    require(p->status == 0 && p->state[0] == poison && p->state[state_words+1] == poison,"processor state guards");
    for (uint32_t lane = 0; lane < p->reference->query[5]; ++lane)
        require(p->in[lane][0] == poison && p->in[lane][extent+1] == poison,"processor input guards");
    for (uint32_t lane = 0; lane < p->reference->query[6]; ++lane)
        require(p->out[lane][0] == poison && p->out[lane][frames+1] == poison,"processor output guards");
}

static void packet_guard(struct Processor *p, uint32_t frames) {
    for (uint32_t lane = 0; lane < p->reference->query[6]; ++lane) p->out[lane][frames+1] = poison;
}

static void terminal(struct Processor *p, uint32_t frames) {
    uint32_t report[4];
    for (uint32_t lane = 0; lane < p->reference->query[5]; ++lane)
        for (uint32_t at = 0; at < frames; ++at)
            require(p->in[lane][at+1] == input_word(lane,at),"immutable input plane");
    require(p->image->report(p->state+1,report,sizeof(report)) == 0,"completion report");
    require(memcmp(report,p->state+26,sizeof(report)) == 0,"exact completion words");
    write_words(p->state+1,state_words);
    write_words(report,4);
    require(p->image->release(p->state+1) == 0,"release processor");
}

static uint32_t parse_bit(const wchar_t *value) {
    require(wcslen(value) == 1 && (value[0] == L'0' || value[0] == L'1'),"binary cell argument");
    return (uint32_t)(value[0]-L'0');
}

int wmain(int argc, wchar_t **argv) {
    require(argc == 2 || argc == 7,"arguments");
    struct Device device = inspect_device();
    uint32_t rate = device.format->nSamplesPerSec;
    if (argc == 2) {
        require(wcscmp(argv[1],L"probe") == 0,"probe argument");
        printf("endpoint,%lu,%u,%u,%lu,%lu,%d\n",(unsigned long)rate,device.format->nChannels,
               device.format->wBitsPerSample,(unsigned long)device.period,(unsigned long)device.minimum_period,accepts(device.format));
        close_device(&device);
        return 0;
    }
    uint32_t mode = parse_bit(argv[1]), backend = parse_bit(argv[2]), loaded = parse_bit(argv[3]);
    require(_setmode(_fileno(stdout),_O_BINARY) >= 0,"binary stdout");
    HANDLE thread = GetCurrentThread();
    DWORD_PTR affinity = SetThreadAffinityMask(thread,((DWORD_PTR)1)<<11);
    require(affinity != 0,"logical CPU 11");
    LARGE_INTEGER frequency;
    require(QueryPerformanceFrequency(&frequency) && frequency.QuadPart > 0,"QPC frequency");
    read_witness(argv[4],mode,64,0,&witnesses[0]);
    if (loaded) read_witness(argv[4],mode,64,1,&witnesses[1]);
    struct Image target_image = load_image(argv[5],mode,&witnesses[0]), extra_image;
    if (loaded) extra_image = load_image(argv[6],mode,&witnesses[1]);
    open_stream(&device);
    init(&main_effect[0],&target_image,&witnesses[0],device.frames,rate);
    if (loaded) init(&extra_effect[0],&extra_image,&witnesses[1],device.frames,rate);
    uint32_t header[16] = {0x3634304du,1,mode,backend,loaded,rate,device.frames,(uint32_t)device.period,
                           (uint32_t)device.minimum_period,packets,11,0,0,0,0,0};
    put64(header+11,(uint64_t)frequency.QuadPart);
    put64(header+13,device.audio_hz);
    uint32_t saved = _mm_getcsr();
    uint32_t caller = mode ? 0x3fa5u : 0x7fa0u;
    _mm_setcsr(caller);
    hr(IAudioClient_Start(device.client),"start shared render");
    uint32_t index = 0, empty = 0;
    while (index < packets) {
        require(WaitForSingleObject(device.ready,2000) == WAIT_OBJECT_0,"endpoint event");
        LARGE_INTEGER wake = counter();
        uint64_t cycles_start = thread_cycles();
        UINT32 padding;
        hr(IAudioClient_GetCurrentPadding(device.client,&padding),"render padding");
        require(padding <= device.frames,"bounded padding");
        uint32_t frames = device.frames-padding;
        if (frames == 0) {
            require(++empty <= max_empty_events,"bounded empty notifications");
            continue;
        }
        UINT64 position, position_qpc;
        HRESULT clock = IAudioClock_GetPosition(device.clock,&position,&position_qpc);
        require(clock == S_OK || clock == S_FALSE,"clock read");
        struct Event events[6] = {{0,0,0xbe000000u},{0,3,0x3fc00000u},{frames/3,1,0x40400000u},
            {frames/2,0,0x3fa00000u},{frames/2,3,0x40b00000u},{frames-1,2,0x40a00000u}};
        packet_guard(&main_effect[0],frames);
        if (loaded) packet_guard(&extra_effect[0],frames);
        LARGE_INTEGER dsp_start = counter();
        if (loaded) process(&extra_effect[0],frames,events);
        process(&main_effect[0],frames,events);
        LARGE_INTEGER dsp_end = counter();
        BYTE *buffer = NULL;
        hr(IAudioRenderClient_GetBuffer(device.render,frames,&buffer),"render GetBuffer");
        require(buffer != NULL,"render buffer pointer");
        uint32_t *interleaved = (uint32_t *)buffer;
        for (uint32_t t = 0; t < frames; ++t) {
            interleaved[2*t] = main_effect[0].out[0][t+1];
            interleaved[2*t+1] = main_effect[0].out[1][t+1];
        }
        hr(IAudioRenderClient_ReleaseBuffer(device.render,frames,AUDCLNT_BUFFERFLAGS_SILENT),"silent render ReleaseBuffer");
        LARGE_INTEGER submitted = counter();
        uint64_t cycles_end = thread_cycles();
        require(cycles_end >= cycles_start && _mm_getcsr() == caller,"callback clock and FP mode");
        uint32_t *row = packet_headers[index];
        row[0] = index;
        row[1] = frames;
        row[2] = padding;
        row[3] = (uint32_t)clock;
        put64(row+4,position);
        put64(row+6,position_qpc);
        put64(row+8,(uint64_t)wake.QuadPart);
        row[10] = difference(wake,dsp_start);
        row[11] = difference(dsp_start,dsp_end);
        row[12] = difference(wake,submitted);
        put64(row+13,cycles_end-cycles_start);
        put64(row+15,(uint64_t)submitted.QuadPart);
        row[17] = AUDCLNT_BUFFERFLAGS_SILENT;
        row[18] = empty;
        guards(&main_effect[0],device.frames,frames);
        if (loaded) guards(&extra_effect[0],device.frames,frames);
        for (uint32_t lane = 0; lane < 2; ++lane) memcpy(pcm[index][lane],main_effect[0].out[lane]+1,4*frames);
        if (loaded) for (uint32_t lane = 0; lane < 8; ++lane) memcpy(pcm[index][lane+2],extra_effect[0].out[lane]+1,4*frames);
        ++index;
    }
    hr(IAudioClient_Stop(device.client),"stop owned stream");
    require(_mm_getcsr() == caller,"terminal caller FP mode");
    _mm_setcsr(saved);
    close_device(&device);
    header[15] = empty;
    write_words(header,16);
    for (uint32_t i = 0; i < packets; ++i) {
        write_words(packet_headers[i],packet_header_words);
        for (uint32_t lane = 0; lane < (loaded ? 10u : 2u); ++lane) write_words(pcm[i][lane],packet_headers[i][1]);
    }
    terminal(&main_effect[0],device.frames);
    if (loaded) terminal(&extra_effect[0],device.frames);
    require(FreeLibrary(target_image.module),"unload target");
    if (loaded) require(FreeLibrary(extra_image.module),"unload companion");
    require(SetThreadAffinityMask(thread,affinity) != 0 && fflush(stdout) == 0,"restore affinity and flush");
    return 0;
}
