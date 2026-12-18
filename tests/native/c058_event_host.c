/* C058 prospective no-CRT event host. No DLL execution is authorized by source
 * or by compiling this executable. Normal mode requires a future independently
 * reviewed bounded launcher binding host, DLL, fixture and resource admission.
 *
 *   host.exe --check-input ABSOLUTE_FIXTURE
 *   host.exe ABSOLUTE_DLL ABSOLUTE_FIXTURE
 *
 * Parse-only mode emits the separate 40-byte check summary and exits before
 * any DLL loading/export lookup, MXCSR access or generated function call.
 * There is no expected-result oracle in either path.
 */
#include "c058_event_host.h"
#include <xmmintrin.h>

/* Required by the MSVC float-argument ABI, without adding a CRT dependency. */
int _fltused=0;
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
__declspec(dllimport) __declspec(noreturn) void __stdcall ExitProcess(uint32_t);

struct Fixture {
    struct C058Header header;
    struct C058Input cases[C058_MAX_CASES];
};
static struct Fixture fixture;
static struct C058Header output_header;
static struct C058Check check_summary;
static struct C058Output result;
__declspec(align(16)) static struct C058Arrays workspace;
static WChar arguments[3][32768];
static int check_input;
static C058Query query_api,query_events_api,info_api;
static C058Prepare prepare_api;
static C058Lifecycle reset_api,release_api;
static C058SetParam set_api;
static C058Process process_api;
static C058ProcessEvents process_events_api;
static C058Read read_api;
static const unsigned char input_magic[8]={'C','0','5','8','I','N',0,0};
static const unsigned char output_magic[8]={'C','0','5','8','O','U','T',0};
static const unsigned char check_magic[8]={'C','0','5','8','C','H','K',0};

_Static_assert(sizeof(WChar)==2,"Windows UTF16 code units");
_Static_assert(sizeof(struct Fixture)==24+C058_MAX_CASES*C058_INPUT_WORDS*4,"bounded fixture");

__declspec(noreturn) static void die(uint32_t status) { ExitProcess(status); }
static void copy_words(uint32_t*destination,const uint32_t*source,uint32_t count) {
    for(uint32_t i=0;i<count;i++)destination[i]=source[i];
}
static void copy_arrays(struct C058Arrays*destination,const struct C058Arrays*source) {
    copy_words(destination->state,source->state,14);
    copy_words(destination->audio,source->audio,20);
    copy_words(destination->events,source->events,26);
    copy_words(destination->query,source->query,14);
}
static int guarded(const uint32_t*words,uint32_t count) {
    return words[0]==C058_GUARD_BEFORE&&words[count-1]==C058_GUARD_AFTER;
}
static int separator(WChar ch) { return ch==' '||ch=='\t'; }
static int word_equals(const WChar*word,const char*expected) {
    uint32_t i=0;
    while(expected[i]) { if(word[i]!=(unsigned char)expected[i])return 0;i++; }
    return word[i]==0;
}
/* Ordinary absolute drive paths only: no alternate streams, slash variants,
 * empty/dot components, trailing dot/space, or command-line quote escapes. */
static int absolute_path(const WChar*path) {
    if(!((path[0]>='A'&&path[0]<='Z')||(path[0]>='a'&&path[0]<='z'))||path[1]!=':'||path[2]!='\\')return 0;
    uint32_t start=3;
    for(uint32_t i=3;;i++) {
        WChar ch=path[i];
        if(ch=='/'||ch==':'||ch=='"'||ch=='<'||ch=='>'||ch=='|'||ch=='?'||ch=='*'||(ch&&ch<32))return 0;
        if(ch=='\\'||ch==0) {
            uint32_t length=i-start;
            if(!length||path[i-1]=='.'||path[i-1]==' ')return 0;
            if((length==1&&path[start]=='.')||(length==2&&path[start]=='.'&&path[start+1]=='.'))return 0;
            if(!ch)return 1;
            start=i+1;
        }
    }
}
/* A deliberately restricted whole-token quoting subset, identical in both
 * modes. Exactly executable plus two nonempty arguments are accepted. */
static void parse_arguments(void) {
    const WChar*line=GetCommandLineW();uint32_t at=0;
    if(!line)die(2);
    for(uint32_t argument=0;argument<3;argument++) {
        while(at<32768&&separator(line[at]))at++;
        if(at>=32768||!line[at])die(2);
        uint32_t count=0;int quoted=line[at]=='"';if(quoted)at++;
        for(;;) {
            if(at>=32768||count>=32767)die(2);
            WChar ch=line[at];
            if(quoted) {
                if(!ch)die(2);
                if(ch=='"') { at++;if(at>=32768||(line[at]&&!separator(line[at])))die(2);break; }
            } else {
                if(!ch||separator(ch))break;
                if(ch=='"')die(2);
            }
            arguments[argument][count++]=ch;at++;
        }
        if(!count)die(2);
        arguments[argument][count]=0;
    }
    while(at<32768&&separator(line[at]))at++;
    if(at>=32768||line[at]||!absolute_path(arguments[2]))die(2);
    check_input=word_equals(arguments[1],"--check-input");
    if(!check_input&&!absolute_path(arguments[1]))die(2);
}
static void close_and_die(void*file,uint32_t status) {
    if(!CloseHandle(file))die(3);
    die(status);
}
static int query_operation(uint32_t op) { return op==0||op==7||op==8; }
static int buffer_operation(uint32_t op) { return query_operation(op)||op==4||op==5||op==9; }

static void validate_case(const struct C058Input*item,uint32_t index) {
    if(item->id<1||item->id>C058_MAX_CASES||item->op>9||item->reset_state>1
        ||(!index&&!item->reset_state)||item->state_mode>2||item->buffer_mode>4||item->event_mode>5
        ||item->reserved0||item->reserved1)die(2);
    for(uint32_t previous=0;previous<index;previous++)if(fixture.cases[previous].id==item->id)die(2);
    if(query_operation(item->op)&&item->state_mode)die(2);
    if(!buffer_operation(item->op)&&item->buffer_mode)die(2);
    if(item->buffer_mode==3&&item->op!=4&&item->op!=5&&item->op!=9)die(2);
    if(item->buffer_mode==4&&item->op!=9)die(2);
    if(item->op==9) {
        if(item->event_count>C058_MAX_EVENTS&&item->event_count!=C058_EXCESS_EVENTS)die(2);
        if(item->event_count!=C058_EXCESS_EVENTS) {
            if((item->event_mode==3||item->event_mode==5)&&item->event_count>4)die(2);
            if(item->event_mode==4&&item->event_count>6)die(2);
        }
    } else if(item->event_mode||item->event_count)die(2);
    if((item->op==4||item->op==9)&&item->arg0>C058_MAX_FRAMES)die(2);
    if((query_operation(item->op)||item->op==4||item->op==5||item->op==9)&&(item->arg1||item->arg2))die(2);
    if((item->op==2||item->op==6)&&(item->arg0||item->arg1||item->arg2))die(2);
    if(item->op==3&&item->arg0)die(2);
    if(item->caller_mxcsr!=0x1f80u&&item->caller_mxcsr!=0x1fa5u
        &&item->caller_mxcsr!=0x7f80u&&item->caller_mxcsr!=0x9fc0u)die(2);
    if(!guarded(item->data.state,14)||!guarded(item->data.audio,20)
        ||!guarded(item->data.events,26)||!guarded(item->data.query,14))die(2);
}
static void read_fixture(void) {
    void*file=CreateFileW(arguments[2],0x80000000u,1,0,3,0x80u,0);
    if(file==(void*)(intptr_t)-1)die(3);
    int64_t bytes=0;
    if(!GetFileSizeEx(file,&bytes))close_and_die(file,3);
    if(bytes<24||bytes>(int64_t)sizeof(fixture))close_and_die(file,2);
    uint32_t done=0;
    while(done<(uint32_t)bytes) {
        uint32_t got=0;
        if(!ReadFile(file,(unsigned char*)&fixture+done,(uint32_t)bytes-done,&got,0)||!got||got>(uint32_t)bytes-done)close_and_die(file,3);
        done+=got;
    }
    unsigned char extra=0;uint32_t got=0;
    if(!ReadFile(file,&extra,1,&got,0)||got)close_and_die(file,3);
    if(!CloseHandle(file))die(3);
    for(uint32_t i=0;i<8;i++)if(fixture.header.magic[i]!=input_magic[i])die(2);
    if(fixture.header.version!=C058_VERSION||fixture.header.profile!=C058_PROFILE
        ||!fixture.header.count||fixture.header.count>C058_MAX_CASES
        ||fixture.header.record_words!=C058_INPUT_WORDS)die(2);
    if((uint64_t)bytes!=24u+(uint64_t)fixture.header.count*sizeof(struct C058Input))die(2);
    for(uint32_t i=0;i<fixture.header.count;i++)validate_case(&fixture.cases[i],i);
}
static void write_exact(const void*data,uint32_t bytes) {
    uint32_t done=0;void*output=GetStdHandle((uint32_t)-11);
    while(done<bytes) {
        uint32_t written=0;
        if(!WriteFile(output,(const unsigned char*)data+done,bytes-done,&written,0)||!written||written>bytes-done)die(3);
        done+=written;
    }
}
static void write_check(void) {
    for(uint32_t i=0;i<8;i++)check_summary.magic[i]=check_magic[i];
    check_summary.version=C058_VERSION;check_summary.profile=C058_PROFILE;
    check_summary.count=fixture.header.count;check_summary.input_record_words=C058_INPUT_WORDS;
    check_summary.output_record_words=C058_OUTPUT_WORDS;
    check_summary.requested_frames=0;check_summary.event_records=0;check_summary.operation_mask=0;
    for(uint32_t i=0;i<fixture.header.count;i++) {
        const struct C058Input*item=&fixture.cases[i];
        if(item->op==4||item->op==9)check_summary.requested_frames+=item->arg0;
        if(item->op==9&&item->event_count!=C058_EXCESS_EVENTS)check_summary.event_records+=item->event_count;
        check_summary.operation_mask|=1u<<item->op;
    }
    write_exact(&check_summary,sizeof(check_summary));
}
/* All selectors return fixed physical interiors or NULL. The host never
 * dereferences the selected pointers; it snapshots the complete owned arrays. */
static void*state_pointer(uint32_t mode) {
    if(mode==1)return 0;
    return (unsigned char*)(workspace.state+1)+(mode==2?1:0);
}
static void*buffer_pointer(const struct C058Input*item) {
    if(item->buffer_mode==1)return 0;
    if(item->buffer_mode==3)return workspace.state+1;
    if(item->buffer_mode==4)return workspace.events+1;
    uint32_t*normal=(item->op==4||item->op==9)?workspace.audio+1:workspace.query+1;
    return (unsigned char*)normal+(item->buffer_mode==2?1:0);
}
static const void*event_pointer(uint32_t mode) {
    if(mode==1)return 0;
    if(mode==3)return workspace.state+1;
    if(mode==4)return workspace.audio+1;
    if(mode==5)return workspace.query+1;
    return (const unsigned char*)(workspace.events+1)+(mode==2?1:0);
}
static float raw_float(uint32_t bits) {
    union { uint32_t bits;float value; } word;
    word.bits=bits;return word.value;
}
static void load_exports(void*module) {
    query_api=(C058Query)GetProcAddress(module,"aud_query");
    prepare_api=(C058Prepare)GetProcAddress(module,"aud_prepare");
    reset_api=(C058Lifecycle)GetProcAddress(module,"aud_reset");
    set_api=(C058SetParam)GetProcAddress(module,"aud_set_param");
    process_api=(C058Process)GetProcAddress(module,"aud_process");
    read_api=(C058Read)GetProcAddress(module,"aud_completion_read_v1");
    release_api=(C058Lifecycle)GetProcAddress(module,"aud_release");
    info_api=(C058Query)GetProcAddress(module,"aud_completion_info_v1");
    query_events_api=(C058Query)GetProcAddress(module,"aud_query_events");
    process_events_api=(C058ProcessEvents)GetProcAddress(module,"aud_process_events");
    if(!query_api||!prepare_api||!reset_api||!set_api||!process_api||!read_api
        ||!release_api||!info_api||!query_events_api||!process_events_api)die(5);
}
static void one(const struct C058Input*item) {
    if(item->reset_state)copy_words(workspace.state,item->data.state,14);
    copy_words(workspace.audio,item->data.audio,20);
    copy_words(workspace.events,item->data.events,26);
    copy_words(workspace.query,item->data.query,14);
    result.id=item->id;result.op=item->op;result.reset_state=item->reset_state;
    result.state_mode=item->state_mode;result.buffer_mode=item->buffer_mode;result.event_mode=item->event_mode;
    result.arg0=item->arg0;result.arg1=item->arg1;result.arg2=item->arg2;result.event_count=item->event_count;
    result.reserved0=0;result.reserved1=0;result.reserved2=0;
    copy_arrays(&result.before,&workspace);
    void*state=state_pointer(item->state_mode);
    void*buffer=buffer_pointer(item);
    const void*events=event_pointer(item->event_mode);
    uint32_t host_mode=_mm_getcsr();
    _mm_setcsr(item->caller_mxcsr);result.mxcsr_before=_mm_getcsr();
    switch(item->op) {
        case 0:result.status=query_api(buffer,item->arg0);break;
        case 1:result.status=prepare_api(state,item->arg0,raw_float(item->arg2),item->arg1);break;
        case 2:result.status=reset_api(state);break;
        case 3:result.status=set_api(state,item->arg1,raw_float(item->arg2));break;
        case 4:result.status=process_api(state,0,buffer,item->arg0);break;
        case 5:result.status=read_api(state,buffer,item->arg0);break;
        case 6:result.status=release_api(state);break;
        case 7:result.status=info_api(buffer,item->arg0);break;
        case 8:result.status=query_events_api(buffer,item->arg0);break;
        default:result.status=process_events_api(state,0,buffer,item->arg0,events,item->event_count);break;
    }
    result.mxcsr_after=_mm_getcsr();_mm_setcsr(host_mode);
    copy_arrays(&result.after,&workspace);
    write_exact(&result,sizeof(result));
}
void c058_entry(void) {
    parse_arguments();read_fixture();
    if(check_input) { write_check();ExitProcess(0); }
    /* LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32. */
    void*module=LoadLibraryExW(arguments[1],0,0x900u);
    if(!module)die(4);
    load_exports(module);
    for(uint32_t i=0;i<8;i++)output_header.magic[i]=output_magic[i];
    output_header.version=C058_VERSION;output_header.profile=C058_PROFILE;
    output_header.count=fixture.header.count;output_header.record_words=C058_OUTPUT_WORDS;
    write_exact(&output_header,sizeof(output_header));
    for(uint32_t i=0;i<fixture.header.count;i++)one(&fixture.cases[i]);
    if(!FreeLibrary(module))die(6);
    ExitProcess(0);
}
