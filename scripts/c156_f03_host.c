/* C156 finite F03 no-CRT two-instance profile of the C072 public host.
 * Source and compilation grant no generated DSP execution authority. Normal mode requires a separate
 * reviewed launcher, source-specific image admission and resource checks.
 *
 *   host.exe --check-input ABSOLUTE_FIXTURE
 *   host.exe ABSOLUTE_DLL ABSOLUTE_FIXTURE
 *
 * Parse-only mode emits exactly 48 bytes and returns before DLL/export APIs,
 * MXCSR access or generated calls. Neither path contains an expected oracle.
 */
#include "c156_f03_host.h"
#include <xmmintrin.h>

/* Required by the MSVC float-argument ABI, without a CRT dependency. */
int _fltused=0;
typedef unsigned short WChar;
typedef long long (__stdcall *WinProc)(void);
__declspec(dllimport) WChar* __stdcall GetCommandLineW(void);
__declspec(dllimport) void* __stdcall CreateFileW(const WChar*,uint32_t,uint32_t,void*,uint32_t,uint32_t,void*);
__declspec(dllimport) int __stdcall GetFileSizeEx(void*,int64_t*);
__declspec(dllimport) int __stdcall ReadFile(void*,void*,uint32_t,uint32_t*,void*);
__declspec(dllimport) int __stdcall CloseHandle(void*);
__declspec(dllimport) void* __stdcall LoadLibraryExW(const WChar*,void*,uint32_t);
__declspec(dllimport) int __stdcall GetModuleHandleExW(uint32_t,const WChar*,void**);
__declspec(dllimport) uint32_t __stdcall GetModuleFileNameW(void*,WChar*,uint32_t);
__declspec(dllimport) WinProc __stdcall GetProcAddress(void*,const char*);
__declspec(dllimport) int __stdcall FreeLibrary(void*);
__declspec(dllimport) void* __stdcall GetStdHandle(uint32_t);
__declspec(dllimport) int __stdcall WriteFile(void*,const void*,uint32_t,uint32_t*,void*);
__declspec(dllimport) __declspec(noreturn) void __stdcall ExitProcess(uint32_t);

struct Fixture {
    struct C156Header header;
    struct C156Input cases[C156_MAX_CASES];
};
static struct Fixture fixture;
static struct C156Header output_header;
static struct C156Check check_summary;
static struct C156Output result;
__declspec(align(16)) static struct C156Arrays workspace;
static WChar arguments[3][32768];
static WChar loaded_path[32768];
static int check_input;
static C156Query query_api,query_events_api,info_api;
static C156Prepare prepare_api;
static C156Lifecycle reset_api,release_api;
static C156SetParam set_api;
static C156Process process_api;
static C156ProcessEvents process_events_api;
static C156Read read_api;
static const unsigned char input_magic[8]={'C','1','5','6','I','N',0,0};
static const unsigned char output_magic[8]={'C','1','5','6','O','U','T',0};
static const unsigned char check_magic[8]={'C','1','5','6','C','H','K',0};

_Static_assert(sizeof(WChar)==2,"Windows UTF16 code units");
_Static_assert(sizeof(struct Fixture)==C156_MAX_INPUT_BYTES,"bounded static fixture");

__declspec(noreturn) static void die(uint32_t status) { ExitProcess(status); }
static void copy_words(uint32_t*destination,const uint32_t*source,uint32_t count) {
    for(uint32_t i=0;i<count;i++)destination[i]=source[i];
}
static void copy_arrays(struct C156Arrays*destination,const struct C156Arrays*source) {
    copy_words(destination->state[0],source->state[0],15);
    copy_words(destination->state[1],source->state[1],15);
    copy_words(destination->audio,source->audio,66);
    copy_words(destination->events,source->events,146);
    copy_words(destination->query,source->query,14);
}
static void initialize_state_banks(void) {
    for(uint32_t bank=0;bank<2;bank++) {
        workspace.state[bank][0]=C156_GUARD_BEFORE;
        for(uint32_t word=1;word<14;word++)workspace.state[bank][word]=C156_POISON;
        workspace.state[bank][14]=C156_GUARD_AFTER;
    }
}
static int guarded(const uint32_t*words,uint32_t count) {
    return words[0]==C156_GUARD_BEFORE&&words[count-1]==C156_GUARD_AFTER;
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

static void validate_case(const struct C156Input*item,uint32_t index,uint32_t seen_instances) {
    if(item->id<1||item->id>C156_MAX_CASES||item->op>9||item->reset_state>1
        ||item->instance>1||item->state_mode>2||item->buffer_mode>4||item->event_mode>5
        ||item->reserved0||item->reserved1)die(2);
    if(!(seen_instances&(1u<<item->instance))&&!item->reset_state)die(2);
    for(uint32_t previous=0;previous<index;previous++)if(fixture.cases[previous].id==item->id)die(2);
    if(query_operation(item->op)&&item->state_mode)die(2);
    if(!buffer_operation(item->op)&&item->buffer_mode)die(2);
    if(item->buffer_mode==3&&item->op!=4&&item->op!=5&&item->op!=9)die(2);
    if(item->buffer_mode==4&&item->op!=9)die(2);
    if(item->op==9) {
        if(item->event_count>C156_MAX_EVENTS&&item->event_count!=C156_EXCESS_EVENTS)die(2);
        if(item->event_count!=C156_EXCESS_EVENTS
            &&(item->event_mode==3||item->event_mode==5)&&item->event_count>4)die(2);
        if(item->event_count!=C156_EXCESS_EVENTS&&item->event_mode==4&&item->event_count>21)die(2);
    } else if(item->event_mode||item->event_count)die(2);
    if(item->op==4||item->op==9) {
        if(item->arg0>C156_MAX_FRAMES)die(2);
        if(item->buffer_mode==3&&item->arg0>12)die(2);
        if(item->buffer_mode==4&&item->arg0>64)die(2);
    }
    if((query_operation(item->op)||item->op==4||item->op==5||item->op==9)&&(item->arg1||item->arg2))die(2);
    if((item->op==2||item->op==6)&&(item->arg0||item->arg1||item->arg2))die(2);
    if(item->op==3&&item->arg0)die(2);
    if(item->caller_mxcsr!=0x1f80u&&item->caller_mxcsr!=0x1fa5u
        &&item->caller_mxcsr!=0x7f80u&&item->caller_mxcsr!=0x9fc0u)die(2);
    if(!guarded(item->data.state[0],15)||!guarded(item->data.state[1],15)
        ||!guarded(item->data.audio,66)||!guarded(item->data.events,146)||!guarded(item->data.query,14))die(2);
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
    if(!ReadFile(file,&extra,1,&got,0))close_and_die(file,3);
    if(got)close_and_die(file,2);
    if(!CloseHandle(file))die(3);
    for(uint32_t i=0;i<8;i++)if(fixture.header.magic[i]!=input_magic[i])die(2);
    if(fixture.header.version!=C156_VERSION||fixture.header.profile!=C156_PROFILE
        ||!fixture.header.count||fixture.header.count>C156_MAX_CASES
        ||fixture.header.record_words!=C156_INPUT_WORDS)die(2);
    if((uint64_t)bytes!=24u+(uint64_t)fixture.header.count*sizeof(struct C156Input))die(2);
    uint32_t seen_instances=0;
    for(uint32_t i=0;i<fixture.header.count;i++) {
        validate_case(&fixture.cases[i],i,seen_instances);
        seen_instances|=1u<<fixture.cases[i].instance;
    }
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
    check_summary.version=C156_VERSION;check_summary.profile=C156_PROFILE;
    check_summary.count=fixture.header.count;check_summary.input_record_words=C156_INPUT_WORDS;
    check_summary.output_record_words=C156_OUTPUT_WORDS;
    check_summary.requested_frames=0;check_summary.event_records=0;check_summary.operation_mask=0;
    check_summary.instance_mask=0;check_summary.max_process_frames=0;
    for(uint32_t i=0;i<fixture.header.count;i++) {
        const struct C156Input*item=&fixture.cases[i];
        if(item->op==4||item->op==9) {
            check_summary.requested_frames+=item->arg0;
            if(item->arg0>check_summary.max_process_frames)check_summary.max_process_frames=item->arg0;
        }
        if(item->op==9&&item->event_count!=C156_EXCESS_EVENTS)check_summary.event_records+=item->event_count;
        check_summary.operation_mask|=1u<<item->op;
        check_summary.instance_mask|=1u<<item->instance;
    }
    write_exact(&check_summary,sizeof(check_summary));
}
/* All selectors return fixed physical interiors or NULL. Only the selected
 * state bank is addressable; the host never dereferences these pointers. */
static void*state_pointer(const struct C156Input*item) {
    if(item->state_mode==1)return 0;
    return (unsigned char*)(workspace.state[item->instance]+1)+(item->state_mode==2?1:0);
}
static void*buffer_pointer(const struct C156Input*item) {
    if(item->buffer_mode==1)return 0;
    if(item->buffer_mode==3)return workspace.state[item->instance]+1;
    if(item->buffer_mode==4)return workspace.events+1;
    uint32_t*normal=(item->op==4||item->op==9)?workspace.audio+1:workspace.query+1;
    return (unsigned char*)normal+(item->buffer_mode==2?1:0);
}
static const void*event_pointer(const struct C156Input*item) {
    if(item->event_mode==1)return 0;
    if(item->event_mode==3)return workspace.state[item->instance]+1;
    if(item->event_mode==4)return workspace.audio+1;
    if(item->event_mode==5)return workspace.query+1;
    return (const unsigned char*)(workspace.events+1)+(item->event_mode==2?1:0);
}
static float raw_float(uint32_t bits) {
    union { uint32_t bits;float value; } word;
    word.bits=bits;return word.value;
}
static WinProc owned_export(void*module,const char*name) {
    WinProc proc=GetProcAddress(module,name);void*owner=0;
    if(!proc||!GetModuleHandleExW(6,(const WChar*)(uintptr_t)proc,&owner)||owner!=module)die(5);
    return proc;
}
static void load_exports(void*module) {
    query_api=(C156Query)owned_export(module,"aud_query");
    prepare_api=(C156Prepare)owned_export(module,"aud_prepare");
    reset_api=(C156Lifecycle)owned_export(module,"aud_reset");
    set_api=(C156SetParam)owned_export(module,"aud_set_param");
    process_api=(C156Process)owned_export(module,"aud_process");
    read_api=(C156Read)owned_export(module,"aud_completion_read_v1");
    release_api=(C156Lifecycle)owned_export(module,"aud_release");
    info_api=(C156Query)owned_export(module,"aud_completion_info_v1");
    query_events_api=(C156Query)owned_export(module,"aud_query_events");
    process_events_api=(C156ProcessEvents)owned_export(module,"aud_process_events");
    if(!query_api||!prepare_api||!reset_api||!set_api||!process_api||!read_api
        ||!release_api||!info_api||!query_events_api||!process_events_api)die(5);
}
static void preflight_query(C156Query query,const uint32_t*expected,uint32_t count,uint32_t kind) {
    struct { unsigned char magic[8];uint32_t kind,status,before,after,words[14]; } report;
    _Static_assert(sizeof(report)==80,"bounded preflight failure receipt");
    const unsigned char tag[8]={'C','1','5','6','P','R','E',0};
    for(uint32_t i=0;i<8;i++)report.magic[i]=tag[i];
    for(uint32_t i=0;i<14;i++)report.words[i]=C156_POISON;
    report.words[0]=C156_GUARD_BEFORE;report.words[13]=C156_GUARD_AFTER;
    report.kind=kind;report.before=_mm_getcsr();
    report.status=query(report.words+1,count*4);report.after=_mm_getcsr();
    int valid=!report.status&&report.before==report.after
        &&report.words[0]==C156_GUARD_BEFORE&&report.words[13]==C156_GUARD_AFTER;
    for(uint32_t i=0;i<count;i++)if(report.words[i+1]!=expected[i])valid=0;
    for(uint32_t i=count+1;i<13;i++)if(report.words[i]!=C156_POISON)valid=0;
    if(!valid) {
        uint32_t done=0;void*out=GetStdHandle((uint32_t)-12);
        while(done<sizeof(report)) {
            uint32_t n=0;
            if(!WriteFile(out,(const unsigned char*)&report+done,sizeof(report)-done,&n,0)||!n||n>sizeof(report)-done)break;
            done+=n;
        }
        die(5);
    }
}
static void one(const struct C156Input*item) {
    if(item->reset_state)copy_words(workspace.state[item->instance],item->data.state[item->instance],15);
    copy_words(workspace.audio,item->data.audio,66);
    copy_words(workspace.events,item->data.events,146);
    copy_words(workspace.query,item->data.query,14);
    result.id=item->id;result.op=item->op;result.reset_state=item->reset_state;
    result.state_mode=item->state_mode;result.buffer_mode=item->buffer_mode;result.event_mode=item->event_mode;
    result.arg0=item->arg0;result.arg1=item->arg1;result.arg2=item->arg2;result.event_count=item->event_count;
    result.reserved0=0;result.reserved1=0;result.reserved2=0;result.instance=item->instance;
    copy_arrays(&result.before,&workspace);
    void*state=state_pointer(item);
    void*buffer=buffer_pointer(item);
    const void*events=event_pointer(item);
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
    result.mxcsr_after=_mm_getcsr();
    result.read_status=UINT32_MAX;result.read_mxcsr_before=0;result.read_mxcsr_after=0;result.raw_eligible=0;
    if((item->op==4||item->op==9)&&!result.status&&item->arg0) {
        result.read_mxcsr_before=_mm_getcsr();
        result.read_status=read_api(state,workspace.query+1,16);
        result.read_mxcsr_after=_mm_getcsr();
        const uint32_t*public_state=workspace.state[item->instance]+1;
        /* Raw conformance eligibility only. No allocator or provenance lease exists here. */
        result.raw_eligible=!result.read_status&&workspace.query[1]==3
            &&workspace.query[2]==public_state[6]&&workspace.query[3]==public_state[6]
            &&!workspace.query[4]&&public_state[6]&&public_state[6]==public_state[7];
    }
    _mm_setcsr(host_mode);
    copy_arrays(&result.after,&workspace);
    write_exact(&result,sizeof(result));
}
void c156_f03_entry(void) {
    parse_arguments();read_fixture();
    if(check_input) { write_check();ExitProcess(0); }
    /* The external launcher authenticates under an overlapping deny-write/delete hold. */
    void*image=CreateFileW(arguments[1],0x80000000u,1,0,3,0x80u,0);
    if(image==(void*)(intptr_t)-1)die(4);
    /* LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32. */
    void*module=LoadLibraryExW(arguments[1],0,0x900u);
    if(!module)die(4);
    uint32_t loaded=GetModuleFileNameW(module,loaded_path,32768);
    if(!loaded||loaded>=32768||loaded_path[loaded]||arguments[1][loaded])die(4);
    for(uint32_t i=0;i<loaded;i++)if(loaded_path[i]!=arguments[1][i])die(4);
    load_exports(module);
    static const uint32_t requirements[]={1,48,52,4,3,0,1,4096,0,0,8000,192000};
    static const uint32_t completion[]={1,16,1,0,1,0};
    static const uint32_t events[]={1,20,12,4,4096};
    preflight_query(query_api,requirements,12,0);
    preflight_query(info_api,completion,6,7);
    preflight_query(query_events_api,events,5,8);
    initialize_state_banks();
    for(uint32_t i=0;i<8;i++)output_header.magic[i]=output_magic[i];
    output_header.version=C156_VERSION;output_header.profile=C156_PROFILE;
    output_header.count=fixture.header.count;output_header.record_words=C156_OUTPUT_WORDS;
    write_exact(&output_header,sizeof(output_header));
    for(uint32_t i=0;i<fixture.header.count;i++)one(&fixture.cases[i]);
    if(!FreeLibrary(module))die(6);
    if(!CloseHandle(image))die(6);
    ExitProcess(0);
}
