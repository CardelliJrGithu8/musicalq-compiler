/* C126 bounded six-export, two-instance public host, adapted from frozen C072.
 * Source/build/parse-only qualification grants zero generated-DLL execution
 * authority. Normal mode requires a separately reviewed native plan, actual
 * image admission and fresh usage/source/resource checks.
 *
 *   host.exe --check-input ABSOLUTE_FIXTURE
 *   host.exe ABSOLUTE_DLL ABSOLUTE_FIXTURE
 *
 * Parse-only emits exactly48 bytes before loader/export/MXCSR/generated calls.
 * No expected status, oracle or generated-entry instrumentation lives here.
 */
#include "c126_public_host.h"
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
__declspec(dllimport) WinProc __stdcall GetProcAddress(void*,const char*);
__declspec(dllimport) int __stdcall FreeLibrary(void*);
__declspec(dllimport) void* __stdcall GetStdHandle(uint32_t);
__declspec(dllimport) int __stdcall WriteFile(void*,const void*,uint32_t,uint32_t*,void*);
__declspec(dllimport) __declspec(noreturn) void __stdcall ExitProcess(uint32_t);

struct Fixture {
    struct C126Header header;
    struct C126Input cases[C126_MAX_CASES];
};
static struct Fixture fixture;
static struct C126Header output_header;
static struct C126Check check_summary;
static struct C126Output result;
__declspec(align(16)) static struct C126Arrays workspace;
static WChar arguments[3][32768];
static int check_input;
static uint32_t dispatch_ordinal;
static C126Query query_api;
static C126Prepare prepare_api;
static C126Lifecycle reset_api,release_api;
static C126SetParam set_api;
static C126Process process_api;
static const unsigned char input_magic[8]={'C','1','2','6','I','N',0,0};
static const unsigned char output_magic[8]={'C','1','2','6','O','U','T',0};
static const unsigned char check_magic[8]={'C','1','2','6','C','H','K',0};

_Static_assert(sizeof(WChar)==2,"Windows UTF16 code units");
_Static_assert(sizeof(struct Fixture)==C126_MAX_INPUT_BYTES,"bounded static fixture");

__declspec(noreturn) static void die(uint32_t status) { ExitProcess(status); }
static void copy_words(uint32_t*destination,const uint32_t*source,uint32_t count) {
    for(uint32_t i=0;i<count;i++)destination[i]=source[i];
}
static void copy_arrays(struct C126Arrays*destination,const struct C126Arrays*source) {
    copy_words(destination->state[0],source->state[0],C126_STATE_BANK_WORDS);
    copy_words(destination->state[1],source->state[1],C126_STATE_BANK_WORDS);
    copy_words(destination->input,source->input,C126_AUDIO_WORDS);
    copy_words(destination->output,source->output,C126_AUDIO_WORDS);
    copy_words(destination->query,source->query,C126_QUERY_WORDS);
}
static void initialize_state_banks(void) {
    for(uint32_t bank=0;bank<2;bank++) {
        workspace.state[bank][0]=C126_GUARD_BEFORE;
        for(uint32_t word=1;word<=C126_STATE_WORDS;word++)workspace.state[bank][word]=C126_POISON;
        workspace.state[bank][C126_STATE_BANK_WORDS-1]=C126_GUARD_AFTER;
    }
}
static int guarded(const uint32_t*words,uint32_t count) {
    return words[0]==C126_GUARD_BEFORE&&words[count-1]==C126_GUARD_AFTER;
}
static int separator(WChar ch) { return ch==' '||ch=='\t'; }
static int word_equals(const WChar*word,const char*expected) {
    uint32_t i=0;
    while(expected[i]) { if(word[i]!=(unsigned char)expected[i])return 0;i++; }
    return word[i]==0;
}
/* The same restricted absolute-drive-path and whole-token quoting grammar as
 * C072: no alternate streams, slash variants, dot components or quote escapes. */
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

/* Offsets are internal host values, never wire pointers. Use integer ranges
 * and a byte pointer to the complete workspace, not past-bank typed pointer
 * arithmetic. A deliberately refused audio range may cross a guard/neighbor
 * array while remaining wholly inside this688-byte captured object. */
#define C126_NULL_OFFSET 0xffffffffu
static uint32_t selected_state_offset(const struct C126Input*item) {
    return (uint32_t)__builtin_offsetof(struct C126Arrays,state)+item->instance*C126_STATE_BANK_WORDS*4u+4u;
}
static uint32_t state_offset(const struct C126Input*item) {
    if(item->state_mode==1)return C126_NULL_OFFSET;
    return selected_state_offset(item)+(item->state_mode==2?1u:0u);
}
static uint32_t input_offset(const struct C126Input*item) {
    uint32_t own=(uint32_t)__builtin_offsetof(struct C126Arrays,input)+4u;
    uint32_t output=(uint32_t)__builtin_offsetof(struct C126Arrays,output)+4u;
    switch(item->input_mode) {
        case 0:return own;
        case 1:return C126_NULL_OFFSET;
        case 2:return own+1u;
        case 3:return output;
        case 4:return output+4u;
        default:return selected_state_offset(item);
    }
}
static uint32_t output_offset(const struct C126Input*item) {
    uint32_t own=(uint32_t)__builtin_offsetof(struct C126Arrays,output)+4u;
    if(item->op==0)own=(uint32_t)__builtin_offsetof(struct C126Arrays,query)+4u;
    switch(item->output_mode) {
        case 0:return own;
        case 1:return C126_NULL_OFFSET;
        case 2:return own+1u;
        default:return selected_state_offset(item);
    }
}
static void mapped_range(uint32_t offset,uint32_t bytes) {
    if(offset==C126_NULL_OFFSET)return;
    if(offset>=(uint32_t)sizeof(workspace)||bytes>(uint32_t)sizeof(workspace)-offset)die(2);
}
static void*workspace_pointer(uint32_t offset) {
    if(offset==C126_NULL_OFFSET)return 0;
    return (unsigned char*)&workspace+offset;
}
static int allowed_operation(uint32_t op) {
    return op==0||op==1||op==2||op==3||op==4||op==6;
}
static void validate_case(const struct C126Input*item,uint32_t index,uint32_t seen_instances) {
    if(!allowed_operation(item->op)||item->reset_state>1
        ||item->instance>1||item->state_mode>2||item->input_mode>5||item->output_mode>3
        ||item->reserved0||item->reserved1||item->reserved2)die(2);
    if(!(seen_instances&(1u<<item->instance))&&!item->reset_state)die(2);
    /* The record count is bounded128; a unique case identifier is any u32. */
    for(uint32_t previous=0;previous<index;previous++)if(fixture.cases[previous].id==item->id)die(2);
    if(item->op!=4&&item->input_mode)die(2);
    if(item->op==0&&item->output_mode>2)die(2);
    if(item->op!=0&&item->op!=4&&item->output_mode)die(2);
    if((item->op==0||item->op==4)&&(item->arg1||item->arg2))die(2);
    if((item->op==2||item->op==6)&&(item->arg0||item->arg1||item->arg2))die(2);
    if(item->op==3&&item->arg0)die(2);
    if(item->op==4&&item->arg0>C126_MAX_FRAMES)die(2);
    if(item->caller_mxcsr!=0x1f80u&&item->caller_mxcsr!=0x1fa5u
        &&item->caller_mxcsr!=0x7f80u&&item->caller_mxcsr!=0x9fc0u)die(2);
    if(!guarded(item->data.state[0],C126_STATE_BANK_WORDS)
        ||!guarded(item->data.state[1],C126_STATE_BANK_WORDS)
        ||!guarded(item->data.input,C126_AUDIO_WORDS)||!guarded(item->data.output,C126_AUDIO_WORDS)
        ||!guarded(item->data.query,C126_QUERY_WORDS))die(2);
    /* Query ignores state_mode. No floating rate, capacity, preparation magic,
     * parameter index, overlap or expected generated status is prevalidated. */
    if(item->op!=0)mapped_range(state_offset(item),44u);
    if(item->op==0)mapped_range(output_offset(item),48u);
    if(item->op==4) {
        uint32_t bytes=item->arg0*4u; /* arg0 is already bounded64. */
        mapped_range(input_offset(item),bytes);
        mapped_range(output_offset(item),bytes);
    }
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
    if(fixture.header.version!=C126_VERSION||fixture.header.profile!=C126_PROFILE
        ||!fixture.header.count||fixture.header.count>C126_MAX_CASES
        ||fixture.header.record_words!=C126_INPUT_WORDS)die(2);
    if((uint64_t)bytes!=24u+(uint64_t)fixture.header.count*sizeof(struct C126Input))die(2);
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
    check_summary.version=C126_VERSION;check_summary.profile=C126_PROFILE;
    check_summary.count=fixture.header.count;check_summary.input_record_words=C126_INPUT_WORDS;
    check_summary.output_record_words=C126_OUTPUT_WORDS;
    check_summary.requested_frames=0;check_summary.process_records=0;check_summary.operation_mask=0;
    check_summary.instance_mask=0;check_summary.max_process_frames=0;
    for(uint32_t i=0;i<fixture.header.count;i++) {
        const struct C126Input*item=&fixture.cases[i];
        if(item->op==4) {
            check_summary.process_records++;
            check_summary.requested_frames+=item->arg0;
            if(item->arg0>check_summary.max_process_frames)check_summary.max_process_frames=item->arg0;
        }
        check_summary.operation_mask|=1u<<item->op;
        check_summary.instance_mask|=1u<<item->instance;
    }
    write_exact(&check_summary,sizeof(check_summary));
}
static float raw_float(uint32_t bits) {
    union { uint32_t bits;float value; } word;
    word.bits=bits;return word.value;
}
static void load_exports(void*module) {
    query_api=(C126Query)GetProcAddress(module,"aud_query");
    prepare_api=(C126Prepare)GetProcAddress(module,"aud_prepare");
    reset_api=(C126Lifecycle)GetProcAddress(module,"aud_reset");
    set_api=(C126SetParam)GetProcAddress(module,"aud_set_param");
    process_api=(C126Process)GetProcAddress(module,"aud_process");
    release_api=(C126Lifecycle)GetProcAddress(module,"aud_release");
    if(!query_api||!prepare_api||!reset_api||!set_api||!process_api||!release_api)die(5);
}
static void one(const struct C126Input*item) {
    if(item->reset_state)copy_words(workspace.state[item->instance],item->data.state[item->instance],C126_STATE_BANK_WORDS);
    copy_words(workspace.input,item->data.input,C126_AUDIO_WORDS);
    copy_words(workspace.output,item->data.output,C126_AUDIO_WORDS);
    copy_words(workspace.query,item->data.query,C126_QUERY_WORDS);
    result.id=item->id;result.op=item->op;result.reset_state=item->reset_state;
    result.state_mode=item->state_mode;result.input_mode=item->input_mode;result.output_mode=item->output_mode;
    result.arg0=item->arg0;result.arg1=item->arg1;result.arg2=item->arg2;
    result.reserved0=0;result.reserved1=0;result.reserved2=0;result.instance=item->instance;
    copy_arrays(&result.before,&workspace);
    void*state=workspace_pointer(state_offset(item));
    const void*input=workspace_pointer(input_offset(item));
    void*output=workspace_pointer(output_offset(item));
    uint32_t host_mode=_mm_getcsr();
    _mm_setcsr(item->caller_mxcsr);result.mxcsr_before=_mm_getcsr();
    result.host_dispatch_ordinal=++dispatch_ordinal;
    switch(item->op) {
        case 0:result.status=(uint32_t)query_api(output,item->arg0);break;
        case 1:result.status=(uint32_t)prepare_api(state,item->arg0,raw_float(item->arg2),item->arg1);break;
        case 2:result.status=(uint32_t)reset_api(state);break;
        case 3:result.status=(uint32_t)set_api(state,item->arg1,raw_float(item->arg2));break;
        case 4:result.status=(uint32_t)process_api(state,input,output,item->arg0);break;
        case 6:result.status=(uint32_t)release_api(state);break;
        default:die(2);
    }
    result.mxcsr_after=_mm_getcsr();_mm_setcsr(host_mode);
    copy_arrays(&result.after,&workspace);
    write_exact(&result,sizeof(result));
}
void c126_entry(void) {
    parse_arguments();read_fixture();
    if(check_input) { write_check();ExitProcess(0); }
    /* LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32. */
    void*module=LoadLibraryExW(arguments[1],0,0x900u);
    if(!module)die(4);
    load_exports(module);
    initialize_state_banks();
    for(uint32_t i=0;i<8;i++)output_header.magic[i]=output_magic[i];
    output_header.version=C126_VERSION;output_header.profile=C126_PROFILE;
    output_header.count=fixture.header.count;output_header.record_words=C126_OUTPUT_WORDS;
    write_exact(&output_header,sizeof(output_header));
    for(uint32_t i=0;i<fixture.header.count;i++)one(&fixture.cases[i]);
    if(!FreeLibrary(module))die(6);
    ExitProcess(0);
}
