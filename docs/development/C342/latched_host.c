/* Bounded C342 host for exact admitted Native images. Windows x64, no CRT. */
#include <stdint.h>
#include <xmmintrin.h>

int _fltused = 0;
typedef unsigned short WChar;
typedef void (*Symbol)(void);
typedef uint32_t (*Query)(void *, uint32_t);
typedef uint32_t (*Prepare)(void *, uint32_t, float, uint32_t);
typedef uint32_t (*Set)(void *, uint32_t, float);
typedef uint32_t (*Process)(void *, const void *, void *, uint32_t);
typedef uint32_t (*Events)(void *, const void *, void *, uint32_t, const void *, uint32_t);
typedef uint32_t (*Read)(const void *, void *, uint32_t);

__declspec(dllimport) WChar * __stdcall GetCommandLineW(void);
__declspec(dllimport) uint32_t __stdcall GetCurrentProcessId(void);
__declspec(dllimport) void * __stdcall CreateFileW(const WChar *, uint32_t, uint32_t, void *, uint32_t, uint32_t, void *);
__declspec(dllimport) int __stdcall GetFileSizeEx(void *, int64_t *);
__declspec(dllimport) int __stdcall ReadFile(void *, void *, uint32_t, uint32_t *, void *);
__declspec(dllimport) int __stdcall CloseHandle(void *);
__declspec(dllimport) void * __stdcall LoadLibraryExW(const WChar *, void *, uint32_t);
__declspec(dllimport) int __stdcall GetModuleHandleExW(uint32_t, const WChar *, void **);
__declspec(dllimport) uint32_t __stdcall GetModuleFileNameW(void *, WChar *, uint32_t);
__declspec(dllimport) Symbol __stdcall GetProcAddress(void *, const char *);
__declspec(dllimport) int __stdcall FreeLibrary(void *);
__declspec(dllimport) void * __stdcall GetStdHandle(uint32_t);
__declspec(dllimport) int __stdcall WriteFile(void *, const void *, uint32_t, uint32_t *, void *);
__declspec(dllimport) __declspec(noreturn) void __stdcall ExitProcess(uint32_t);

enum { PREPARE, SET, PROCESS, EVENTS };
enum { STATE_WORDS = 14, MAX_ACTIONS = 256, MAX_EVENTS = 27, MAX_FRAMES = 16, PATH_CAP = 32768 };
#define POISON 0xa5decf19u
#define LEFT 0x13579bdfu
#define RIGHT 0x2468ace0u
#define NO_READ UINT32_MAX
struct Header { uint32_t magic, count, row_bytes, flags; };
struct Event { uint32_t frame, index, word; };
struct Action {
    uint32_t op, family, bank, frames, count, index, word, mxcsr;
    struct Event events[MAX_EVENTS];
};
struct Result {
    uint32_t ordinal, status, read_status, caller_before, caller_after, after_read;
    uint32_t before[2][STATE_WORDS + 2], after[2][STATE_WORDS + 2];
    uint32_t audio[MAX_FRAMES + 2], report[6];
};
struct Module { void *handle; Prepare prepare; Set set; Process process; Events events; Read read; };

static struct Action actions[MAX_ACTIONS];
static WChar paths[4][PATH_CAP], loaded_path[PATH_CAP];
static struct Module modules[2];
static uint32_t owners[2];
__declspec(align(16)) static uint32_t banks[2][STATE_WORDS + 2];
__declspec(align(16)) static uint32_t audio[MAX_FRAMES + 2], report[6];
static struct { uint32_t left; struct Event rows[MAX_EVENTS]; uint32_t right; } event_data;
static struct Result observed;

_Static_assert(sizeof(struct Header) == 16 && sizeof(struct Event) == 12, "input header and event wire");
_Static_assert(sizeof(struct Action) == 356 && sizeof(struct Result) == 376, "action and response wire");
_Static_assert(sizeof(float) == 4 && sizeof(void *) == 8 && sizeof(WChar) == 2, "Win64 ABI");

__declspec(noreturn) static void die(uint32_t code) { ExitProcess(code); }
static void copy_words(uint32_t *to, const uint32_t *from, uint32_t count) {
    for (uint32_t i = 0; i < count; ++i) to[i] = from[i];
}
static int equal_words(const uint32_t *a, const uint32_t *b, uint32_t count) {
    for (uint32_t i = 0; i < count; ++i) if (a[i] != b[i]) return 0;
    return 1;
}
static float raw_float(uint32_t word) {
    union { uint32_t bits; float value; } raw;
    raw.bits = word;
    return raw.value;
}

static int separator(WChar c) { return c == ' ' || c == '\t'; }
static void parse_paths(void) {
    const WChar *cursor = GetCommandLineW();
    for (uint32_t i = 0; i < 4; ++i) {
        while (separator(*cursor)) ++cursor;
        int quoted = *cursor == '"';
        if (quoted) ++cursor;
        uint32_t length = 0;
        while (*cursor && (quoted ? *cursor != '"' : !separator(*cursor))) {
            if (*cursor < 32 || *cursor == '"' || length == PATH_CAP - 1) die(2);
            paths[i][length++] = *cursor++;
        }
        if (quoted && *cursor++ != '"') die(2);
        WChar drive = paths[i][0];
        if (length < 4 || paths[i][1] != ':' || paths[i][2] != '\\'
            || !((drive >= 'A' && drive <= 'Z') || (drive >= 'a' && drive <= 'z'))) die(2);
        if (*cursor && !separator(*cursor)) die(2);
    }
    while (separator(*cursor)) ++cursor;
    if (*cursor) die(2);
}
static void transfer(void *file, void *data, uint32_t count, int write) {
    unsigned char *cursor = data;
    while (count) {
        uint32_t consumed = 0;
        int ok = write ? WriteFile(file, cursor, count, &consumed, 0)
                       : ReadFile(file, cursor, count, &consumed, 0);
        if (!ok || !consumed || consumed > count) die(3);
        cursor += consumed;
        count -= consumed;
    }
}
static uint32_t load_fixture(void) {
    void *file = CreateFileW(paths[3], 0x80000000u, 1, 0, 3, 0x80, 0);
    int64_t size = 0;
    struct Header header;
    if (file == (void *)(intptr_t)-1 || !GetFileSizeEx(file, &size) || size < (int64_t)sizeof(header)) die(3);
    transfer(file, &header, sizeof(header), 0);
    if (header.magic != 0x32343343u || header.row_bytes != sizeof(struct Action) || header.flags
        || !header.count || header.count > MAX_ACTIONS || size != (int64_t)(sizeof(header) + header.count * sizeof(struct Action))) die(3);
    transfer(file, actions, header.count * sizeof(struct Action), 0);
    if (!CloseHandle(file)) die(3);
    for (uint32_t i = 0; i < header.count; ++i) {
        const struct Action *action = &actions[i];
        if (action->op > EVENTS || action->family > 1 || action->bank > 1
            || (action->mxcsr != 0x1fa5 && action->mxcsr != 0x7f80)
            || action->frames > MAX_FRAMES || action->count > MAX_EVENTS) die(3);
        if ((action->op != EVENTS && action->count) || (action->op == EVENTS && action->family != 1)
            || (action->op <= SET && action->frames) || (action->op == SET && action->index > 2)) die(3);
        for (uint32_t j = action->count; j < MAX_EVENTS; ++j)
            if (action->events[j].frame || action->events[j].index || action->events[j].word) die(3);
    }
    return header.count;
}

static Symbol symbol(void *module, const char *name, int required) {
    Symbol address = GetProcAddress(module, name);
    void *owner = 0;
    if ((address != 0) != required) die(4);
    if (address && (!GetModuleHandleExW(6, (const WChar *)(uintptr_t)address, &owner) || owner != module)) die(4);
    return address;
}
static void query(Query call, const uint32_t *expected, uint32_t count) {
    uint32_t words[14];
    for (uint32_t i = 0; i < 14; ++i) words[i] = POISON;
    uint32_t mode = _mm_getcsr();
    if (call(words + 1, count * 4) || _mm_getcsr() != mode || words[0] != POISON
        || !equal_words(words + 1, expected, count)) die(4);
    for (uint32_t i = count + 1; i < 14; ++i) if (words[i] != POISON) die(4);
}
static void load_module(uint32_t family) {
    struct Module *module = &modules[family];
    const WChar *path = paths[family + 1];
    module->handle = LoadLibraryExW(path, 0, 0x900u);
    if (!module->handle || (family && module->handle == modules[0].handle)) die(4);
    uint32_t chars = GetModuleFileNameW(module->handle, loaded_path, PATH_CAP);
    if (!chars || chars >= PATH_CAP || loaded_path[chars] || path[chars]) die(4);
    for (uint32_t i = 0; i < chars; ++i) if (loaded_path[i] != path[i]) die(4);
    module->prepare = (Prepare)symbol(module->handle, "aud_prepare", 1);
    module->set = (Set)symbol(module->handle, "aud_set_param", 1);
    module->process = (Process)symbol(module->handle, "aud_process", 1);
    module->events = (Events)symbol(module->handle, "aud_process_events", family == 1);
    module->read = (Read)symbol(module->handle, "aud_completion_read_v1", 1);
    (void)symbol(module->handle, "aud_reset", 1);
    (void)symbol(module->handle, "aud_release", 1);
    static const uint32_t layout[] = {1, 48, 56, 4, 3, 0, 1, 4096, 0, 0, 8000, 192000};
    static const uint32_t completion[] = {1, 16, 1, 0, 1, 0};
    static const uint32_t geometry[] = {1, 20, 12, 4, 4096};
    query((Query)symbol(module->handle, "aud_query", 1), layout, 12);
    query((Query)symbol(module->handle, "aud_completion_info_v1", 1), completion, 6);
    Query query_events = (Query)symbol(module->handle, "aud_query_events", family == 1);
    if (query_events) query(query_events, geometry, 5);
}

static void initialize(void) {
    for (uint32_t bank = 0; bank < 2; ++bank) {
        owners[bank] = 2;
        banks[bank][0] = LEFT;
        banks[bank][STATE_WORDS + 1] = RIGHT;
        for (uint32_t i = 1; i <= STATE_WORDS; ++i) banks[bank][i] = POISON;
    }
}
static void action(uint32_t ordinal, const struct Action *row) {
    uint32_t bank = row->bank;
    uint32_t *state = banks[bank] + 1;
    struct Module *module = &modules[row->family];
    if (row->op != PREPARE && owners[bank] != row->family) die(5);
    for (uint32_t i = 0; i < 2; ++i)
        copy_words(observed.before[i], banks[i], STATE_WORDS + 2);
    for (uint32_t i = 0; i < MAX_FRAMES + 2; ++i) audio[i] = POISON;
    for (uint32_t i = 0; i < 6; ++i) report[i] = POISON;
    audio[0] = report[0] = LEFT;
    audio[row->frames + 1] = report[5] = RIGHT;
    event_data.left = LEFT;
    event_data.right = RIGHT;
    for (uint32_t i = 0; i < MAX_EVENTS; ++i) {
        event_data.rows[i].frame = row->events[i].frame;
        event_data.rows[i].index = row->events[i].index;
        event_data.rows[i].word = row->events[i].word;
    }
    uint32_t host_mode = _mm_getcsr();
    _mm_setcsr(row->mxcsr);
    observed.ordinal = ordinal;
    observed.caller_before = _mm_getcsr();
    void *output = row->frames ? audio + 1 : 0;
    switch (row->op) {
        case PREPARE: observed.status = module->prepare(state, 56, raw_float(0x473b8000u), 4096); break;
        case SET: observed.status = module->set(state, row->index, raw_float(row->word)); break;
        case PROCESS: observed.status = module->process(state, 0, output, row->frames); break;
        case EVENTS: observed.status = module->events(state, 0, output, row->frames, row->count ? event_data.rows : 0, row->count); break;
        default: die(5);
    }
    observed.caller_after = _mm_getcsr();
    observed.read_status = row->op >= PROCESS ? module->read(state, report + 1, 16) : NO_READ;
    observed.after_read = _mm_getcsr();
    _mm_setcsr(host_mode);
    if (row->op == PREPARE && observed.status == 0) owners[bank] = row->family;
    if (event_data.left != LEFT || event_data.right != RIGHT) die(5);
    for (uint32_t i = 0; i < MAX_EVENTS; ++i)
        if (event_data.rows[i].frame != row->events[i].frame || event_data.rows[i].index != row->events[i].index
            || event_data.rows[i].word != row->events[i].word) die(5);
    for (uint32_t i = 0; i < 2; ++i)
        copy_words(observed.after[i], banks[i], STATE_WORDS + 2);
    copy_words(observed.audio, audio, MAX_FRAMES + 2);
    copy_words(observed.report, report, 6);
}

void c342_entry(void) {
    parse_paths();
    uint32_t count = load_fixture();
    load_module(0);
    load_module(1);
    initialize();
    void *out = GetStdHandle((uint32_t)-11);
    struct Header header = {0x4f343343u, count, sizeof(struct Result), GetCurrentProcessId()};
    transfer(out, &header, sizeof(header), 1);
    for (uint32_t i = 0; i < count; ++i) {
        action(i, &actions[i]);
        transfer(out, &observed, sizeof(observed), 1);
    }
    if (!FreeLibrary(modules[1].handle) || !FreeLibrary(modules[0].handle)) die(6);
    ExitProcess(0);
}
