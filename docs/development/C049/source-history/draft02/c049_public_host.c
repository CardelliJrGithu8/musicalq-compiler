/* C049 prospective host source. Building this file grants no DLL-load authority.
 * A separately reviewed launcher must pin this executable, every DLL and fixture,
 * enforce the aggregate call/frame/output/time/resource limits, and retain raw
 * stdout plus exit status. This host contains no expected compiler result oracle.
 * Invocation: host.exe ABSOLUTE_DLL ABSOLUTE_FIXTURE (exactly two arguments).
 */
#include "c049_public_host.h"
#include <xmmintrin.h>
typedef unsigned short WChar;
typedef long long (__stdcall *WinProc)(void);
__declspec(dllimport) WChar* __stdcall GetCommandLineW(void);
__declspec(dllimport) void* __stdcall CreateFileW(const WChar*,uint32_t,uint32_t,void*,uint32_t,uint32_t,void*);
__declspec(dllimport) int __stdcall GetFileSizeEx(void*,int64_t*);
__declspec(dllimport) int __stdcall ReadFile(void*,void*,uint32_t,uint32_t*,void*);
__declspec(dllimport) int __stdcall CloseHandle(void*);
__declspec(dllimport) void* __stdcall LoadLibraryExW(const WChar*,void*,uint32_t);
__declspec(dllimport) WinProc __stdcall GetProcAddress(void*,const char*);
__declspec(dllimport) int __stdcall FreeLibrary(void*);
__declspec(dllimport) void* __stdcall GetStdHandle(uint32_t);
__declspec(dllimport) int __stdcall WriteFile(void*,const void*,uint32_t,uint32_t*,void*);
__declspec(dllimport) void __stdcall ExitProcess(uint32_t);

struct Fixture { struct C049Header header; struct C049Input cases[C049_MAX_CASES]; };
static struct Fixture fixture;
static struct C049Header output_header;
static struct C049Output result;
__declspec(align(16)) static uint32_t state[14],audio[20];
static WChar arguments[3][32768];
static C049Query query_api,info_api;
static C049Prepare prepare_api;
static C049Lifecycle reset_api,release_api;
static C049SetParam set_api;
static C049Process process_api;
static C049Read read_api;
static const unsigned char input_magic[8]={'C','0','4','9','I','N',0,0};
static const unsigned char output_magic[8]={'C','0','4','9','O','U','T',0};

static void die(uint32_t status) { ExitProcess(status); }
static void copy_words(uint32_t*dst,const uint32_t*src,uint32_t count) {
    for(uint32_t i=0;i<count;i++)dst[i]=src[i];
}
static void poison(uint32_t*words,uint32_t count) {
    for(uint32_t i=0;i<count;i++)words[i]=C049_POISON;
    words[0]=C049_GUARD_BEFORE;words[count-1]=C049_GUARD_AFTER;
}
static int separator(WChar c) { return c==' '||c=='\t'; }
static int absolute_path(const WChar*p) {
    if(!((p[0]>='A'&&p[0]<='Z')||(p[0]>='a'&&p[0]<='z'))||p[1]!=':'||p[2]!='\\')return 0;
    uint32_t start=3;
    for(uint32_t i=3;;i++) {
        WChar ch=p[i];
        if(ch=='/'||ch==':'||ch=='"'||(ch&&ch<32))return 0;
        if(ch=='\\'||ch==0) {
            uint32_t n=i-start;
            if(!n||p[i-1]=='.'||p[i-1]==' ')return 0;
            if((n==1&&p[start]=='.')||(n==2&&p[start]=='.'&&p[start+1]=='.'))return 0;
            if(!ch)return 1;
            start=i+1;
        }
    }
}
/* Restricted CommandLineToArgv-compatible subset: quoted whole tokens or plain
 * tokens, no quote/backslash escapes, exactly executable + DLL + fixture. */
static void parse_arguments(void) {
    const WChar*line=GetCommandLineW();uint32_t at=0;
    if(!line)die(80);
    for(uint32_t arg=0;arg<3;arg++) {
        while(at<32768&&separator(line[at]))at++;
        if(at==32768||!line[at])die(80);
        uint32_t count=0;int quoted=line[at]=='"';if(quoted)at++;
        for(;;) {
            if(at>=32768||count>=32767)die(80);
            WChar ch=line[at];
            if(quoted) {
                if(!ch)die(80);
                if(ch=='"') {at++;if(at>=32768)die(80);if(line[at]&&!separator(line[at]))die(80);break;}
            } else {
                if(!ch||separator(ch))break;
                if(ch=='"')die(80);
            }
            arguments[arg][count++]=ch;at++;
        }
        if(!count)die(80);
        arguments[arg][count]=0;
    }
    while(at<32768&&separator(line[at]))at++;
    if(at>=32768||line[at]||!absolute_path(arguments[1])||!absolute_path(arguments[2]))die(80);
}
static void read_fixture(void) {
    void*h=CreateFileW(arguments[2],0x80000000u,1,0,3,0x80u,0);
    if(h==(void*)(intptr_t)-1)die(81);
    int64_t bytes=0;if(!GetFileSizeEx(h,&bytes)||bytes<24||bytes>(int64_t)sizeof(fixture))die(82);
    uint32_t done=0;
    while(done<(uint32_t)bytes) {
        uint32_t got=0;
        if(!ReadFile(h,(unsigned char*)&fixture+done,(uint32_t)bytes-done,&got,0)||!got||got>(uint32_t)bytes-done)die(83);
        done+=got;
    }
    unsigned char extra=0;uint32_t got=0;
    if(!ReadFile(h,&extra,1,&got,0)||got||!CloseHandle(h))die(83);
    for(uint32_t i=0;i<8;i++)if(fixture.header.magic[i]!=input_magic[i])die(84);
    if(fixture.header.version!=1||fixture.header.profile>5||!fixture.header.count||fixture.header.count>C049_MAX_CASES||fixture.header.record_words!=C049_INPUT_WORDS)die(84);
    if((uint64_t)bytes!=24u+(uint64_t)fixture.header.count*sizeof(struct C049Input))die(84);
    for(uint32_t i=0;i<fixture.header.count;i++) {
        const struct C049Input*c=&fixture.cases[i];
        if(c->op>7||c->reset>1||(!i&&!c->reset)||c->reserved||(c->flags&~7u))die(85);
        if((c->flags&4u)&&(c->op!=4&&c->op!=5))die(85);
        if((c->flags&6u)==6u)die(85);
        if((c->flags&1u)&&(c->op==0||c->op==1))die(85);
        if((c->flags&2u)&&(c->op!=0&&c->op!=1&&c->op!=4&&c->op!=5))die(85);
        if(c->op==4&&c->a>C049_MAX_FRAMES)die(85);
        /* All exception masks are set; only supported baseline low16 bits may vary. */
        if((c->mxcsr&~0xffffu)||(c->mxcsr&0x1f80u)!=0x1f80u)die(85);
        if(c->state[0]!=C049_GUARD_BEFORE||c->state[13]!=C049_GUARD_AFTER||c->audio[0]!=C049_GUARD_BEFORE||c->audio[19]!=C049_GUARD_AFTER)die(85);
        for(uint32_t j=0;j<i;j++)if(fixture.cases[j].id==c->id)die(85);
    }
}
static void write_exact(const void*data,uint32_t bytes) {
    uint32_t done=0;void*out=GetStdHandle((uint32_t)-11);
    while(done<bytes) {uint32_t n=0;if(!WriteFile(out,(const unsigned char*)data+done,bytes-done,&n,0)||!n||n>bytes-done)die(88);done+=n;}
}
static float raw_float(uint32_t bits) { union {uint32_t bits;float value;} u;u.bits=bits;return u.value; }
static void load_exports(void*module) {
    query_api=(C049Query)GetProcAddress(module,"aud_query");
    info_api=(C049Query)GetProcAddress(module,"aud_completion_info_v1");
    prepare_api=(C049Prepare)GetProcAddress(module,"aud_prepare");
    set_api=(C049SetParam)GetProcAddress(module,"aud_set_param");
    process_api=(C049Process)GetProcAddress(module,"aud_process");
    read_api=(C049Read)GetProcAddress(module,"aud_completion_read_v1");
    reset_api=(C049Lifecycle)GetProcAddress(module,"aud_reset");
    release_api=(C049Lifecycle)GetProcAddress(module,"aud_release");
    if(!query_api||!info_api||!prepare_api||!set_api||!process_api||!read_api||!reset_api||!release_api)die(87);
}
static void one(const struct C049Input*c) {
    if(c->reset) {copy_words(state,c->state,14);copy_words(audio,c->audio,20);}
    result.id=c->id;result.op=c->op;result.flags=c->flags;result.reset=c->reset;result.reserved=0;
    copy_words(result.state_before,state,14);copy_words(result.audio_before,audio,20);
    poison(result.query,14);poison(result.info,8);poison(result.read,6);
    void*state_pointer=(c->flags&1u)?0:state+1;
    void*audio_pointer=(c->flags&2u)?0:((c->flags&4u)?state_pointer:audio+1);
    void*read_pointer=(c->flags&2u)?0:((c->flags&4u)?state_pointer:result.read+1);
    uint32_t host_mode=_mm_getcsr();_mm_setcsr(c->mxcsr);result.mxcsr_before=_mm_getcsr();
    switch(c->op) {
        case 0:result.status=query_api((c->flags&2u)?0:result.query+1,c->a);break;
        case 1:result.status=info_api((c->flags&2u)?0:result.info+1,c->a);break;
        case 2:result.status=prepare_api(state_pointer,c->a,raw_float(c->b),c->c);break;
        case 3:result.status=set_api(state_pointer,c->a,raw_float(c->b));break;
        case 4:result.status=process_api(state_pointer,0,audio_pointer,c->a);break;
        case 5:result.status=read_api(state_pointer,read_pointer,c->a);break;
        case 6:result.status=reset_api(state_pointer);break;
        default:result.status=release_api(state_pointer);break;
    }
    result.mxcsr_after=_mm_getcsr();_mm_setcsr(host_mode);
    copy_words(result.state_after,state,14);copy_words(result.audio_after,audio,20);
    write_exact(&result,sizeof(result));
}
void c049_entry(void) {
    parse_arguments();read_fixture();
    /* DLL_LOAD_DIR|SYSTEM32: no current-directory or user-directory search. */
    void*module=LoadLibraryExW(arguments[1],0,0x900u);if(!module)die(86);
    load_exports(module);
    for(uint32_t i=0;i<8;i++)output_header.magic[i]=output_magic[i];
    output_header.version=1;output_header.profile=fixture.header.profile;output_header.count=fixture.header.count;output_header.record_words=C049_OUTPUT_WORDS;
    write_exact(&output_header,sizeof(output_header));
    for(uint32_t i=0;i<fixture.header.count;i++)one(&fixture.cases[i]);
    if(!FreeLibrary(module))die(89);
    ExitProcess(0);
}