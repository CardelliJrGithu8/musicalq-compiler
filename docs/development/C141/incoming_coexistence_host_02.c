/* C141 bounded dual-image host candidate, Windows AMD64, no CRT.
 * c141_incoming_coexistence_entry uses the restricted quoted path protocol:
 * host.exe ABSOLUTE_EVENT_DLL ABSOLUTE_ORDINARY_DLL ABSOLUTE_FIXTURE
 * The launcher owns artifact hashes, immutable file holds and native authority.
 */
#include <stdint.h>
#include <xmmintrin.h>

int _fltused = 0;
typedef unsigned short WChar;
typedef long long (__stdcall *WinProc)(void);
__declspec(dllimport) WChar * __stdcall GetCommandLineW(void);
__declspec(dllimport) uint32_t __stdcall GetCurrentProcessId(void);
__declspec(dllimport) void * __stdcall CreateFileW(const WChar *, uint32_t, uint32_t, void *, uint32_t, uint32_t, void *);
__declspec(dllimport) int __stdcall GetFileSizeEx(void *, int64_t *);
__declspec(dllimport) int __stdcall ReadFile(void *, void *, uint32_t, uint32_t *, void *);
__declspec(dllimport) int __stdcall CloseHandle(void *);
__declspec(dllimport) void * __stdcall LoadLibraryExW(const WChar *, void *, uint32_t);
__declspec(dllimport) int __stdcall GetModuleHandleExW(uint32_t, const WChar *, void **);
__declspec(dllimport) uint32_t __stdcall GetModuleFileNameW(void *, WChar *, uint32_t);
__declspec(dllimport) WinProc __stdcall GetProcAddress(void *, const char *);
__declspec(dllimport) int __stdcall FreeLibrary(void *);
__declspec(dllimport) void * __stdcall GetStdHandle(uint32_t);
__declspec(dllimport) int __stdcall WriteFile(void *, const void *, uint32_t, uint32_t *, void *);
__declspec(dllimport) __declspec(noreturn) void __stdcall ExitProcess(uint32_t);

enum { MAX_RECORDS=20000, MAX_PACKETS=160, MAX_PACKET_RECORDS=128,
       MAX_FRAMES=4096, MAX_EVENTS=8, LANES=4, BANK_WORDS=14, META_WORDS=40,
       MAX_STDOUT_BYTES=12*1024*1024 };
enum { PREPARE, RESET, RELEASE, SET, PROCESS, EVENTS, READ, ISSUE, OFF, RETIRE, SPLIT_FAULT, RECREATE };
enum { OK, UNCOMMITTED, COMMITTED_POISON, PROVENANCE_REFUSAL, NOT_RETIRED, RETIRED };
enum { M_ID, M_PACKET, M_OP, M_FAMILY, M_BANK, M_OUTCOME, M_NATIVE, M_READ,
       M_FP_BEFORE, M_FP_AFTER, M_CURSOR_BEFORE, M_CURSOR_AFTER, M_EFFECT_BEFORE,
       M_EFFECT_AFTER, M_EPOCH, M_INCARNATION, M_LEASE, M_SERIAL, M_POISON, M_READY,
       M_RETIRED, M_SETTERS, M_FRAMES, M_AUDIO, M_INVARIANT, M_RAW, M_RAW_ON,
       M_RAW_OFF, M_RAW_RESERVED, M_VALIDATED, M_VALIDATED_ON, M_VALIDATED_OFF,
       M_VALIDATED_RESERVED, M_FRAME, M_REQUEST_FRAMES, M_INDEX, M_WORD, M_AUX,
       M_MODULE, M_RESERVED };
#define LEFT 0x13579bdfu
#define RIGHT 0x2468ace0u
#define POISON 0xa5a5a5a5u
#define NO_CALL UINT32_MAX
#define RATE_48000 0x473b8000u
#define MAX_TOKEN 0x00ffffffu

typedef uint32_t (*Query)(void *, uint32_t);
typedef uint32_t (*Prepare)(void *, uint32_t, float, uint32_t);
typedef uint32_t (*Life)(void *);
typedef uint32_t (*Set)(void *, uint32_t, float);
typedef uint32_t (*Process)(void *, const void *, void *, uint32_t);
typedef uint32_t (*Events)(void *, const void *, void *, uint32_t, const void *, uint32_t);
typedef uint32_t (*Read)(const void *, void *, uint32_t);

struct Header {
    unsigned char magic[8];
    uint32_t version, record_words, count, packets, field0, field1, field2, field3;
};
struct Action {
    uint32_t id, packet, op, family, bank, frame, frames, index, word, aux, mxcsr, reserved;
    uint32_t events[3 * MAX_EVENTS];
};
struct Result {
    uint32_t meta[META_WORDS], before[LANES][BANK_WORDS], after[LANES][BANK_WORDS];
};
struct Module {
    void *handle;
    Query query, info, query_events;
    Prepare prepare;
    Life reset, release;
    Set set;
    Process process;
    Events events;
    Read read;
};
struct Lane {
    uint32_t incarnation, epoch, cursor, effect, positive_effect, issued, active, active_serial;
    int prepared, ready, poisoned;
};
struct Provenance {
    const void *session;
    const struct Module *module;
    uint32_t incarnation, epoch, serial;
};
struct Lease {
    struct Provenance provenance;
    uint32_t token, release_effect;
    int released;
};
struct Receipt {
    struct Provenance provenance;
    uint32_t lease, cursor, effect, tuple[4];
    int after_positive;
};

static struct { struct Header header; struct Action rows[MAX_RECORDS]; } fixture;
static WChar paths[4][32768];
static WChar loaded_path[32768];
static struct Module modules[2];
static struct Lane lanes[LANES];
static struct Lease leases[MAX_RECORDS+1];
static struct Receipt receipts[MAX_RECORDS+1];
static struct Result result;
__declspec(align(16)) static uint32_t banks[LANES][BANK_WORDS];
__declspec(align(16)) static uint32_t audio[MAX_FRAMES+2], event_data[3*MAX_EVENTS+2];
static uint32_t next_incarnation, next_serial, session_pid;
static const unsigned char input_magic[8] = {'C','1','4','1','I','N',0,0};
static const unsigned char output_magic[8] = {'C','1','4','1','O','U','T',0};

_Static_assert(sizeof(void *)==8 && sizeof(float)==4 && sizeof(WChar)==2, "exact Windows x64 ABI");
_Static_assert(sizeof(struct Header)==40 && sizeof(struct Action)==144, "fixed fixture wire");
_Static_assert(sizeof(struct Result)==608 && M_RESERVED==39, "fixed response prefix");

__declspec(noreturn) static void die(uint32_t status) { ExitProcess(status); }
static void copy(uint32_t *to, const uint32_t *from, uint32_t n) {
    for (uint32_t i=0; i<n; ++i) to[i]=from[i];
}
static int equal(const uint32_t *a, const uint32_t *b, uint32_t n) {
    for (uint32_t i=0; i<n; ++i) if (a[i]!=b[i]) return 0;
    return 1;
}
static int separator(WChar c) { return c==' ' || c=='\t'; }
static int absolute_path(const WChar *p) {
    if (!((p[0]>='A' && p[0]<='Z') || (p[0]>='a' && p[0]<='z'))
        || p[1]!=':' || p[2]!='\\') return 0;
    uint32_t first=3;
    for (uint32_t i=3; i<32768; ++i) {
        WChar c=p[i];
        if (c=='/' || c==':' || c=='"' || c=='<' || c=='>' || c=='|' || c=='?' || c=='*' || (c && c<32)) return 0;
        if (c=='\\' || !c) {
            if (i==first || p[i-1]=='.' || p[i-1]==' ') return 0;
            if (!c) return 1;
            first=i+1;
        }
    }
    return 0;
}
static void parse_arguments(void) {
    const WChar *line=GetCommandLineW();
    uint32_t at=0;
    if (!line) die(2);
    for (uint32_t arg=0; arg<4; ++arg) {
        while (at<32768 && separator(line[at])) ++at;
        if (at>=32768 || !line[at]) die(2);
        uint32_t n=0;
        int quoted=line[at]=='"';
        if (quoted) ++at;
        for (;;) {
            if (at>=32768 || n>=32767) die(2);
            WChar c=line[at];
            if (quoted) {
                if (!c) die(2);
                if (c=='"') {
                    ++at;
                    if (at>=32768 || (line[at] && !separator(line[at]))) die(2);
                    break;
                }
            } else {
                if (!c || separator(c)) break;
                if (c=='"') die(2);
            }
            paths[arg][n++]=c;
            ++at;
        }
        if (!n) die(2);
        paths[arg][n]=0;
    }
    while (at<32768 && separator(line[at])) ++at;
    if (at>=32768 || line[at] || !absolute_path(paths[1])
        || !absolute_path(paths[2]) || !absolute_path(paths[3])) die(2);
}
static void close_and_die(void *file, uint32_t status) {
    if (!CloseHandle(file)) die(3);
    die(status);
}
static int valid_events(const struct Action *a) {
    uint32_t prior=0;
    for (uint32_t i=0; i<a->aux; ++i) {
        uint32_t frame=a->events[3*i], param=a->events[3*i+1];
        if (frame<a->frames && frame>=prior && param<2) prior=frame;
        else return 0;
    }
    return 1;
}
static int validate_action(const struct Action *a, uint32_t id) {
    if (a->id!=id || a->op>RECREATE || a->family>1 || a->bank>1
        || a->frame>MAX_FRAMES || a->frames>MAX_FRAMES || a->reserved
        || (a->mxcsr!=0x1f80 && a->mxcsr!=0x1fa5 && a->mxcsr!=0x7f80 && a->mxcsr!=0x9fc0)) return 0;
    uint32_t events=a->op==EVENTS ? a->aux : 0;
    if (events>MAX_EVENTS) return 0;
    for (uint32_t i=3*events; i<3*MAX_EVENTS; ++i) if (a->events[i]) return 0;
    switch (a->op) {
        case PREPARE: case RESET:
            return !a->frames && !a->index && !a->word && a->aux<=1;
        case RELEASE: case RECREATE:
            return !a->frames && !a->index && !a->word && !a->aux;
        case SET:
            return !a->frames && a->index<2 && !a->aux;
        case PROCESS:
            return !a->word && !a->aux && a->index<=2 && (!a->index || a->frames);
        case EVENTS:
            return a->family==0 && !a->word && a->index<=3
                && (a->index==3 ? !valid_events(a) : valid_events(a) && (!a->index || a->frames));
        case READ:
            return !a->frames && !a->index && !a->word && a->aux<=1;
        case ISSUE:
            return !a->frames && !a->index && a->word && !a->aux;
        case OFF:
            return !a->frames && a->index && a->index<id && !a->word && !a->aux;
        case RETIRE:
            return !a->frames && a->index && a->index<id && a->word && a->word<id && !a->aux;
        case SPLIT_FAULT:
            return a->family==1 && a->index<2 && !a->aux;
    }
    return 0;
}
static void read_fixture(void) {
    void *file=CreateFileW(paths[3],0x80000000u,1,0,3,0x80u,0);
    if (file==(void *)(intptr_t)-1) die(3);
    int64_t bytes;
    if (!GetFileSizeEx(file,&bytes)) close_and_die(file,3);
    if (bytes<40 || bytes>(int64_t)sizeof(fixture)) close_and_die(file,2);
    uint32_t done=0;
    while (done<(uint32_t)bytes) {
        uint32_t got=0, left=(uint32_t)bytes-done;
        if (!ReadFile(file,(unsigned char *)&fixture+done,left,&got,0) || !got || got>left) close_and_die(file,3);
        done+=got;
    }
    unsigned char extra;
    uint32_t got=0;
    if (!ReadFile(file,&extra,1,&got,0)) close_and_die(file,3);
    if (got) close_and_die(file,2);
    if (!CloseHandle(file)) die(3);
    const struct Header *h=&fixture.header;
    for (uint32_t i=0; i<8; ++i) if (h->magic[i]!=input_magic[i]) die(2);
    if (h->version!=1 || h->record_words!=36 || !h->count || h->count>MAX_RECORDS
        || h->packets!=(h->count+MAX_PACKET_RECORDS-1)/MAX_PACKET_RECORDS
        || h->packets>MAX_PACKETS || h->field0!=RATE_48000
        || h->field1!=MAX_FRAMES || h->field2!=44 || h->field3
        || (uint64_t)bytes!=40u+(uint64_t)h->count*sizeof(struct Action)) die(2);
    uint64_t response_bytes=sizeof(struct Header)+(uint64_t)h->count*sizeof(struct Result);
    for (uint32_t i=0; i<h->count; ++i) {
        const struct Action *a=&fixture.rows[i];
        if (a->packet!=i/MAX_PACKET_RECORDS || !validate_action(a,i+1)) die(2);
        if (a->op==PROCESS || a->op==EVENTS || a->op==SPLIT_FAULT) response_bytes+=4u*a->frames;
    }
    if (response_bytes>MAX_STDOUT_BYTES) die(2);
}
static void write_exact(const void *data, uint32_t bytes) {
    void *out=GetStdHandle((uint32_t)-11);
    uint32_t done=0;
    while (done<bytes) {
        uint32_t n=0;
        if (!WriteFile(out,(const unsigned char *)data+done,bytes-done,&n,0) || !n || n>bytes-done) die(3);
        done+=n;
    }
}

static WinProc symbol(struct Module *m, const char *name, int required) {
    WinProc f=GetProcAddress(m->handle,name);
    if ((f!=0)!=required) die(5);
    if (f) {
        void *owner=0;
        /* FROM_ADDRESS | UNCHANGED_REFCOUNT. Static PE admission rejects forwarders. */
        if (!GetModuleHandleExW(6,(const WChar *)(uintptr_t)f,&owner) || owner!=m->handle) die(5);
    }
    return f;
}
static void check_query(Query query, const uint32_t *expected, uint32_t n) {
    uint32_t output[14];
    for (uint32_t i=0; i<14; ++i) output[i]=POISON;
    output[0]=LEFT; output[13]=RIGHT;
    if (query(output+1,4*n) || !equal(output+1,expected,n) || output[0]!=LEFT || output[13]!=RIGHT) die(5);
    for (uint32_t i=1+n; i<13; ++i) if (output[i]!=POISON) die(5);
}
static void admit_module(uint32_t family) {
    struct Module *m=&modules[family];
    m->handle=LoadLibraryExW(paths[family+1],0,0x900u);
    if (!m->handle || (family && m->handle==modules[0].handle)) die(4);
    uint32_t n=GetModuleFileNameW(m->handle,loaded_path,32768);
    if (!n || n>=32768 || loaded_path[n] || paths[family+1][n]) die(4);
    for (uint32_t i=0; i<n; ++i) if (loaded_path[i]!=paths[family+1][i]) die(4);
    m->query=(Query)symbol(m,"aud_query",1);
    m->info=(Query)symbol(m,"aud_completion_info_v1",1);
    m->prepare=(Prepare)symbol(m,"aud_prepare",1);
    m->reset=(Life)symbol(m,"aud_reset",1);
    m->release=(Life)symbol(m,"aud_release",1);
    m->set=(Set)symbol(m,"aud_set_param",1);
    m->process=(Process)symbol(m,"aud_process",1);
    m->read=(Read)symbol(m,"aud_completion_read_v1",1);
    m->query_events=(Query)symbol(m,"aud_query_events",family==0);
    m->events=(Events)symbol(m,"aud_process_events",family==0);
    static const uint32_t requirements[]={1,48,44,4,2,0,1,4096,0,0,8000,192000};
    static const uint32_t completion[]={1,16,1,0,1,0};
    static const uint32_t event_requirements[]={1,20,12,4,4096};
    check_query(m->query,requirements,12);
    check_query(m->info,completion,6);
    if (m->query_events) check_query(m->query_events,event_requirements,5);
}

static float raw_float(uint32_t bits) {
    union { uint32_t bits; float value; } raw;
    raw.bits=bits;
    return raw.value;
}
static uint32_t token_word(uint32_t token) {
    uint32_t exponent=0;
    for (uint32_t v=token; v>1; v>>=1) ++exponent;
    return ((127+exponent)<<23) | ((token<<(23-exponent)) & 0x7fffffu);
}
static void reset_storage(uint32_t slot) {
    banks[slot][0]=LEFT;
    for (uint32_t i=1; i<=11; ++i) banks[slot][i]=POISON;
    banks[slot][12]=0xa1410000u+slot;
    banks[slot][13]=RIGHT;
}
static void bind_provenance(struct Provenance *p, const struct Lane *lane, const struct Module *m) {
    p->session=&session_pid; p->module=m; p->incarnation=lane->incarnation;
    p->epoch=lane->epoch; p->serial=lane->active_serial;
}
static int current(const struct Provenance *p, const struct Lane *lane, const struct Module *m, uint32_t serial) {
    return p->session==&session_pid && p->module==m && p->incarnation==lane->incarnation
        && p->epoch==lane->epoch && p->serial==serial;
}

static void refused(void) { result.meta[M_OUTCOME]=UNCOMMITTED; }
static void provenance_refused(void) { result.meta[M_OUTCOME]=PROVENANCE_REFUSAL; }
static void poison_prefix(struct Lane *lane) {
    lane->poisoned=1;
    lane->ready=0;
    result.meta[M_OUTCOME]=COMMITTED_POISON;
}
static uint32_t setter(struct Lane *lane, const struct Module *m, uint32_t *state,
                       uint32_t index, uint32_t word) {
    uint32_t status=m->set(state,index,raw_float(word));
    result.meta[M_NATIVE]=status;
    if (!status) {
        ++lane->effect;
        ++result.meta[M_SETTERS];
    }
    return status;
}
static void paired(const struct Action *a, struct Lane *lane, const struct Module *m, uint32_t *state) {
    if (lane->epoch==UINT32_MAX) { provenance_refused(); return; }
    uint32_t status=a->op==PREPARE ? m->prepare(state,44,raw_float(RATE_48000),MAX_FRAMES) : m->reset(state);
    result.meta[M_NATIVE]=status;
    if (status) { refused(); return; }
    ++lane->effect;
    ++lane->epoch;
    lane->active=0;
    lane->active_serial=0;
    lane->cursor=0;
    lane->positive_effect=0;
    lane->prepared=1;
    lane->ready=0;
    lane->poisoned=0;
    if (setter(lane,m,state,0,0)) { poison_prefix(lane); return; }
    status=setter(lane,m,state,a->aux ? 2u : 1u,0);
    if (a->aux && status!=2) result.meta[M_INVARIANT]|=128u;
    if (status || a->aux) { poison_prefix(lane); return; }
    if (state[4] || state[5] || state[6] || state[7] || state[8] || state[9] || state[10]) {
        result.meta[M_INVARIANT]|=128u;
        poison_prefix(lane);
        return;
    }
    lane->issued=0;
    lane->ready=1;
}
static void lifecycle(const struct Action *a, struct Lane *lane, const struct Module *m,
                      uint32_t *state, uint32_t slot) {
    if (a->op==RECREATE && next_incarnation==UINT32_MAX) { provenance_refused(); return; }
    if (a->op==RELEASE || lane->prepared) {
        uint32_t status=m->release(state);
        result.meta[M_NATIVE]=status;
        if (status) { refused(); return; }
        ++lane->effect;
    }
    lane->active=0;
    lane->active_serial=0;
    lane->positive_effect=0;
    lane->prepared=0;
    lane->ready=0;
    lane->poisoned=0;
    if (a->op==RECREATE) {
        lane->incarnation=++next_incarnation;
        lane->epoch=0;
        lane->issued=0;
        lane->cursor=0;
        reset_storage(slot);
    }
}
static const struct Lease *live_lease(const struct Action *a, const struct Lane *lane,
                                     const struct Module *m) {
    if (!lane->ready || !lane->active || lane->active!=a->index) return 0;
    const struct Lease *lease=&leases[a->index];
    return current(&lease->provenance,lane,m,lane->active_serial) ? lease : 0;
}
static void issue(const struct Action *a, struct Lane *lane, const struct Module *m, uint32_t *state) {
    if (!lane->ready || lane->active || lane->issued==MAX_TOKEN || next_serial==UINT32_MAX
        || a->word!=token_word(lane->issued+1)) { provenance_refused(); return; }
    if (setter(lane,m,state,0,a->word)) { refused(); return; }
    ++lane->issued;
    lane->active=a->id;
    lane->active_serial=++next_serial;
    bind_provenance(&leases[a->id].provenance,lane,m);
    leases[a->id].token=a->word;
}
static void release_lease(const struct Action *a, struct Lane *lane, const struct Module *m, uint32_t *state) {
    const struct Lease *bound=live_lease(a,lane,m);
    if (!bound || bound->released) { provenance_refused(); return; }
    if (setter(lane,m,state,1,bound->token)) { refused(); return; }
    leases[a->index].released=1;
    leases[a->index].release_effect=lane->effect;
}
static int valid_report(const uint32_t *tuple) {
    return (tuple[0]==0 || tuple[0]==1 || tuple[0]==3) && !tuple[3]
        && (tuple[0] || (!tuple[1] && !tuple[2]));
}
static void observe(const struct Action *a, struct Lane *lane, const struct Module *m,
                    const uint32_t *state, uint32_t fault) {
    uint32_t output[6]={LEFT,POISON,POISON,POISON,POISON,RIGHT};
    uint32_t status=m->read(state,output+1,fault==1 ? 15u : 16u);
    result.meta[M_READ]=status;
    copy(result.meta+M_RAW,output+1,4);
    copy(result.meta+M_VALIDATED,output+1,4);
    if (output[0]!=LEFT || output[5]!=RIGHT) result.meta[M_INVARIANT]|=64u;
    if (status && !equal(output+1,(const uint32_t[]){POISON,POISON,POISON,POISON},4)) result.meta[M_INVARIANT]|=64u;
    if (fault==1 && status!=1) result.meta[M_INVARIANT]|=128u;
    if (!status && fault==2) result.meta[M_VALIDATED_RESERVED]=1;
    int after_positive=lane->positive_effect && lane->positive_effect==lane->effect;
    if (status || !valid_report(result.meta+M_VALIDATED)
        || (after_positive && !(result.meta[M_VALIDATED]&1u))) {
        /* A deliberate wrong-size read is uncommitted only outside an active sample lease. */
        if (after_positive && lane->ready && (lane->active || a->op!=READ || fault!=1))
            poison_prefix(lane);
        else refused();
        return;
    }
    if (a->op==READ && lane->ready && lane->active) {
        struct Receipt *receipt=&receipts[a->id];
        receipt->lease=lane->active;
        bind_provenance(&receipt->provenance,lane,m);
        receipt->cursor=lane->cursor;
        receipt->effect=lane->effect;
        receipt->after_positive=after_positive;
        copy(receipt->tuple,result.meta+M_VALIDATED,4);
    }
}
static void retire(const struct Action *a, struct Lane *lane, const struct Module *m) {
    const struct Lease *lease=live_lease(a,lane,m);
    const struct Receipt *receipt=&receipts[a->word];
    if (!lease || receipt->lease!=lane->active || receipt->cursor!=lane->cursor
        || receipt->effect!=lane->effect || !current(&receipt->provenance,lane,m,lease->provenance.serial)) {
        provenance_refused();
        return;
    }
    if (!lease->released || !receipt->after_positive || receipt->effect<=lease->release_effect
        || receipt->tuple[0]!=3 || receipt->tuple[1]!=lease->token || receipt->tuple[2]!=lease->token
        || receipt->tuple[3]) {
        result.meta[M_OUTCOME]=NOT_RETIRED;
        return;
    }
    lane->active=0;
    lane->active_serial=0;
    result.meta[M_RETIRED]=1;
    result.meta[M_OUTCOME]=RETIRED;
}
static uint32_t process(const struct Action *a, struct Lane *lane, const struct Module *m,
                        uint32_t *state) {
    result.meta[M_AUDIO]=a->frames;
    uint32_t status;
    if (a->op==EVENTS) status=m->events(state,0,audio+1,a->frames,a->aux ? event_data+1 : 0,a->aux);
    else status=m->process(state,0,audio+1,a->frames);
    result.meta[M_NATIVE]=status;
    if (status) { refused(); return status; }
    ++lane->effect;
    if (a->frames) {
        lane->cursor+=a->frames;
        lane->positive_effect=lane->effect;
        result.meta[M_FRAMES]=a->frames;
        for (uint32_t i=1; i<=a->frames; ++i) {
            if ((audio[i]&0x7f800000u)==0x7f800000u) {
                poison_prefix(lane);
                break;
            }
        }
    }
    return 0;
}
static void dispatch(const struct Action *a, struct Lane *lane, const struct Module *m,
                     uint32_t *state, uint32_t slot) {
    if (a->frame!=lane->cursor) { provenance_refused(); return; }
    if (a->op==PREPARE || a->op==RESET) { paired(a,lane,m,state); return; }
    if (a->op==RELEASE || a->op==RECREATE) { lifecycle(a,lane,m,state,slot); return; }
    if (a->op==READ && !lane->poisoned) { observe(a,lane,m,state,a->aux); return; }
    if (!lane->ready) { provenance_refused(); return; }
    if (a->op==ISSUE) { issue(a,lane,m,state); return; }
    if (a->op==OFF) { release_lease(a,lane,m,state); return; }
    if (a->op==RETIRE) { retire(a,lane,m); return; }
    if (lane->active && (a->op==SET || a->op==SPLIT_FAULT || (a->op==EVENTS && a->aux)
        || ((a->op==PROCESS || a->op==EVENTS) && a->frames>1))) {
        provenance_refused();
        return;
    }
    if (a->op==SET) {
        if (setter(lane,m,state,a->index,a->word)) refused();
        return;
    }
    if (a->frames>MAX_FRAMES-lane->cursor) { provenance_refused(); return; }
    if (a->op==SPLIT_FAULT) {
        if (setter(lane,m,state,a->index,a->word)) { refused(); return; }
        if (a->frames && process(a,lane,m,state)) { poison_prefix(lane); return; }
        if (lane->poisoned) return;
        if (setter(lane,m,state,2,0)!=2) result.meta[M_INVARIANT]|=128u;
        poison_prefix(lane);
        return;
    }
    uint32_t status=process(a,lane,m,state);
    if (a->index==3) {
        if (status!=4) result.meta[M_INVARIANT]|=128u;
    } else if (!status && !lane->poisoned && a->index) observe(a,lane,m,state,a->index);
}
static void one(const struct Action *a) {
    uint32_t slot=2*a->family+a->bank;
    struct Lane *lane=&lanes[slot];
    const struct Module *m=&modules[a->family];
    uint32_t *v=result.meta;
    for (uint32_t i=0; i<META_WORDS; ++i) v[i]=0;
    v[M_ID]=a->id; v[M_PACKET]=a->packet; v[M_OP]=a->op; v[M_FAMILY]=a->family; v[M_BANK]=a->bank;
    v[M_NATIVE]=NO_CALL; v[M_READ]=NO_CALL;
    v[M_CURSOR_BEFORE]=lane->cursor; v[M_EFFECT_BEFORE]=lane->effect;
    v[M_FRAME]=a->frame; v[M_REQUEST_FRAMES]=a->frames; v[M_INDEX]=a->index;
    v[M_WORD]=a->word; v[M_AUX]=a->aux; v[M_MODULE]=a->family;
    for (uint32_t i=M_RAW; i<=M_VALIDATED_RESERVED; ++i) v[i]=POISON;
    for (uint32_t i=0; i<LANES; ++i) copy(result.before[i],banks[i],BANK_WORDS);
    audio[0]=LEFT; audio[MAX_FRAMES+1]=RIGHT;
    for (uint32_t i=1; i<=MAX_FRAMES; ++i) audio[i]=POISON;
    event_data[0]=LEFT; event_data[3*MAX_EVENTS+1]=RIGHT;
    copy(event_data+1,a->events,3*MAX_EVENTS);
    uint32_t host_mode=_mm_getcsr();
    _mm_setcsr(a->mxcsr);
    v[M_FP_BEFORE]=_mm_getcsr();
    dispatch(a,lane,m,banks[slot]+1,slot);
    v[M_FP_AFTER]=_mm_getcsr();
    _mm_setcsr(host_mode);
    v[M_CURSOR_AFTER]=lane->cursor; v[M_EFFECT_AFTER]=lane->effect;
    v[M_EPOCH]=lane->epoch; v[M_INCARNATION]=lane->incarnation; v[M_LEASE]=lane->active;
    v[M_SERIAL]=lane->active_serial;
    v[M_POISON]=(uint32_t)lane->poisoned; v[M_READY]=(uint32_t)lane->ready;
    for (uint32_t i=0; i<LANES; ++i) {
        copy(result.after[i],banks[i],BANK_WORDS);
        if (banks[i][0]!=LEFT || banks[i][12]!=0xa1410000u+i || banks[i][13]!=RIGHT) v[M_INVARIANT]|=1u;
        if (i!=slot && !equal(result.before[i],result.after[i],BANK_WORDS)) v[M_INVARIANT]|=2u;
    }
    if (audio[0]!=LEFT || audio[MAX_FRAMES+1]!=RIGHT) v[M_INVARIANT]|=4u;
    for (uint32_t i=v[M_FRAMES]+1; i<=MAX_FRAMES; ++i) if (audio[i]!=POISON) v[M_INVARIANT]|=4u;
    if (v[M_FP_BEFORE]!=a->mxcsr || v[M_FP_AFTER]!=a->mxcsr) v[M_INVARIANT]|=8u;
    if (((v[M_EFFECT_BEFORE]==v[M_EFFECT_AFTER] && (a->op!=RECREATE || v[M_OUTCOME]!=OK))
         || ((a->op==PROCESS || a->op==EVENTS) && !a->frames && v[M_NATIVE]==0))
        && !equal(result.before[slot],result.after[slot],BANK_WORDS)) v[M_INVARIANT]|=16u;
    if (event_data[0]!=LEFT || event_data[3*MAX_EVENTS+1]!=RIGHT
        || !equal(event_data+1,a->events,3*MAX_EVENTS)) v[M_INVARIANT]|=32u;
    write_exact(&result,(uint32_t)sizeof(result));
    if (v[M_AUDIO]) write_exact(audio+1,4*v[M_AUDIO]);
    if (v[M_INVARIANT]) die(6);
}

void c141_incoming_coexistence_entry(void) {
    parse_arguments();
    read_fixture();
    session_pid=GetCurrentProcessId();
    if (!session_pid) die(3);
    admit_module(0);
    admit_module(1);
    for (uint32_t slot=0; slot<LANES; ++slot) {
        lanes[slot].incarnation=++next_incarnation;
        reset_storage(slot);
    }
    struct Header output;
    for (uint32_t i=0; i<8; ++i) output.magic[i]=output_magic[i];
    output.version=1; output.record_words=META_WORDS; output.count=fixture.header.count;
    output.packets=fixture.header.packets; output.field0=session_pid; output.field1=BANK_WORDS;
    output.field2=LANES; output.field3=0;
    write_exact(&output,(uint32_t)sizeof(output));
    for (uint32_t i=0; i<fixture.header.count; ++i) one(&fixture.rows[i]);
    int ordinary_closed=FreeLibrary(modules[1].handle);
    int event_closed=FreeLibrary(modules[0].handle);
    die(ordinary_closed && event_closed ? 0u : 7u);
}
