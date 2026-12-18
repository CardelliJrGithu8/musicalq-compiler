/* C034 host probe. No DSP module is linked, loaded, or qualified here. */
#include <stdint.h>
#include <xmmintrin.h>
#include "data.h"
__declspec(dllimport) void * __stdcall GetStdHandle(uint32_t);
__declspec(dllimport) int __stdcall WriteFile(void *,const void *,uint32_t,uint32_t *,void *);
__declspec(dllimport) void __stdcall ExitProcess(uint32_t);
extern int aud_completion_info_v1(uint32_t *,uint32_t);
extern int aud_completion_read_v1(const uint32_t *,uint32_t *,uint32_t);

__declspec(align(16)) static uint32_t state[11];
__declspec(align(16)) static uint32_t output[8];
static uint32_t snapshot[11];
static char line[256];
static uint32_t length;
static void number(uint32_t value) {
    char reverse[10];uint32_t count=0;
    do {reverse[count++]=(char)('0'+value%10);value/=10;}while(value);
    while(count)line[length++]=reverse[--count];
    line[length++]='|';
}
static void report(uint32_t kind,uint32_t index,uint32_t mode,int status,uint32_t state_ok,uint32_t output_ok,uint32_t fp_before,uint32_t fp_after) {
    length=0;line[length++]='C';line[length++]='0';line[length++]='3';line[length++]='4';line[length++]='|';
    number(kind);number(index);number(mode);number((uint32_t)status);number(state_ok);number(output_ok);number(fp_before);number(fp_after);
    for(uint32_t i=1;i<=6;i++)number(output[i]);
    line[length-1]='\n';uint32_t written=0;
    if(!WriteFile(GetStdHandle((uint32_t)-11),line,length,&written,0)||written!=length)ExitProcess(90);
}
static uintptr_t pointer(uint32_t label,int for_state) {
    if(label==PTR_LIVE)return (uintptr_t)(for_state?state:output+1);
    if(label==PTR_LIVE_PLUS_ONE)return (uintptr_t)(for_state?state:output+1)+1;
    if(label==PTR_STATE)return (uintptr_t)state;
    if(label>=PTR_STATE_MINUS12&&label<=PTR_STATE_PLUS40)return (uintptr_t)state+STATE_DELTAS[label-PTR_STATE_MINUS12];
    return STATIC_POINTERS[label];
}
static uint32_t equal_state(void){for(uint32_t i=0;i<11;i++)if(state[i]!=snapshot[i])return 0;return 1;}
static void initialize(const uint32_t header[4],const uint32_t tuple[4]) {
    for(uint32_t i=0;i<4;i++)state[i]=header[i];
    state[4]=STATE_INITIAL;state[5]=PARAMETER_INITIAL0;state[6]=PARAMETER_INITIAL1;
    for(uint32_t i=0;i<4;i++)state[7+i]=tuple[i];
    for(uint32_t i=0;i<11;i++)snapshot[i]=state[i];
    output[0]=BEFORE_CANARY;output[7]=AFTER_CANARY;
    for(uint32_t i=1;i<=6;i++)output[i]=POISON_WORD;
}
static void one(uint32_t kind,uint32_t index,uint32_t mode,const struct Case *c,const uint32_t tuple[4]) {
    initialize(HEADERS[c->header],tuple);
    const uint32_t saved=_mm_getcsr();_mm_setcsr(mode);const uint32_t before=_mm_getcsr();
    int status=kind==0?aud_completion_info_v1((uint32_t*)pointer(c->output,0),c->size):
        aud_completion_read_v1((const uint32_t*)pointer(c->state,1),(uint32_t*)pointer(c->output,0),c->size);
    const uint32_t after=_mm_getcsr();_mm_setcsr(saved);
    uint32_t ok=output[0]==BEFORE_CANARY&&output[7]==AFTER_CANARY;
    for(uint32_t i=0;i<6;i++) {
        uint32_t want=POISON_WORD;
        if(c->status==0)want=kind==0?INFO_WORDS[i]:(i<4?tuple[i]:POISON_WORD);
        if(output[i+1]!=want)ok=0;
    }
    uint32_t untouched=equal_state();report(kind,index,mode,status,untouched,ok,before,after);
    if(status!=(int)c->status||!untouched||!ok||before!=mode||after!=mode)ExitProcess(1);
}
void leaf_probe_entry(void) {
    for(uint32_t m=0;m<MODE_COUNT;m++) {
        for(uint32_t i=0;i<INFO_CASE_COUNT;i++)one(0,i,MODES[m],&INFO_CASES[i],TUPLES[0]);
        for(uint32_t i=0;i<READ_CASE_COUNT;i++)one(1,i,MODES[m],&READ_CASES[i],TUPLES[0]);
        const struct Case good={16,PTR_LIVE,PTR_LIVE,0,0};
        for(uint32_t i=0;i<TUPLE_COUNT;i++)one(2,i,MODES[m],&good,TUPLES[i]);
    }
    ExitProcess(0);
}
