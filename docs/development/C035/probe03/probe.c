/* C035 finite frozen-object body probe: no public module or lifecycle. */
#include <stdint.h>
#include <xmmintrin.h>
#include "probe_data.h"
__declspec(dllimport) void * __stdcall GetStdHandle(uint32_t);
__declspec(dllimport) int __stdcall WriteFile(void *,const void *,uint32_t,uint32_t *,void *);
__declspec(dllimport) void __stdcall ExitProcess(uint32_t);
extern void c035_completion_body(uint32_t *,const uint32_t *,const void *);
struct Buffer { uint32_t context[16],parameters[4],output[4098]; };
struct Block { const void *input; void *output; uint32_t frames,rate; };
_Static_assert(sizeof(struct Block)==24,"block extent");
__declspec(align(16)) static struct Buffer buffers[2],snapshots[2];
static struct Block block,block_before;
static char line[768];static uint32_t length;
static void number(uint32_t x){char r[10];uint32_t n=0;do{r[n++]=(char)('0'+x%10);x/=10;}while(x);while(n)line[length++]=r[--n];line[length++]='|';}
static uint32_t equal(const uint32_t *a,const uint32_t *b,uint32_t n){for(uint32_t i=0;i<n;i++)if(a[i]!=b[i])return 0;return 1;}
static void reset(uint32_t id){struct Buffer *b=&buffers[id];for(uint32_t i=0;i<16;i++)b->context[i]=0xa5a5a5a5;
 b->context[0]=0x13579bdf;b->context[CONTEXT_WORDS+1]=0x2468ace0;
 for(uint32_t i=0;i<STATE_WORDS;i++)b->context[1+i]=STATE_INITIAL[i];
 b->parameters[0]=0x13579bdf;b->parameters[3]=0x2468ace0;b->parameters[1]=PARAM_INITIAL[0];b->parameters[2]=PARAM_INITIAL[1];
 b->output[0]=0x13579bdf;b->output[4097]=0x2468ace0;for(uint32_t i=1;i<=4096;i++)b->output[i]=0xcdcdcdcd;
}
static void snapshot(void){for(uint32_t j=0;j<2;j++){for(uint32_t i=0;i<16;i++)snapshots[j].context[i]=buffers[j].context[i];for(uint32_t i=0;i<4;i++)snapshots[j].parameters[i]=buffers[j].parameters[i];for(uint32_t i=0;i<4098;i++)snapshots[j].output[i]=buffers[j].output[i];}}
static uint32_t same(uint32_t j){return equal(buffers[j].context,snapshots[j].context,16)&&equal(buffers[j].parameters,snapshots[j].parameters,4)&&equal(buffers[j].output,snapshots[j].output,4098);}
static void one(uint32_t index){const struct Case *c=&CASES[index];for(uint32_t i=0;i<2;i++)if(c->reset_mask&(1u<<i))reset(i);
 struct Buffer *b=&buffers[c->instance];b->parameters[1]=c->on;b->parameters[2]=c->off;
 if(c->frames)for(uint32_t i=1;i<=4096;i++)b->output[i]=0xcdcdcdcd;
 snapshot();block.input=0;block.output=b->output+1;block.frames=c->frames;block.rate=0x473b8000;block_before=block;
 uint32_t saved=_mm_getcsr();_mm_setcsr(c->mode);uint32_t before=_mm_getcsr();
 c035_completion_body(b->context+1,b->parameters+1,&block);
 uint32_t after=_mm_getcsr();_mm_setcsr(saved);
 uint32_t ok=equal(b->parameters,snapshots[c->instance].parameters,4)&&same(1-c->instance);
 ok&=b->context[0]==0x13579bdf&&b->context[CONTEXT_WORDS+1]==0x2468ace0;
 ok&=block.input==block_before.input&&block.output==block_before.output&&block.frames==block_before.frames&&block.rate==block_before.rate;
 if(!c->frames)ok&=same(c->instance);
 else for(uint32_t i=0;i<4098;i++){uint32_t want=i==0?0x13579bdf:(i==4097?0x2468ace0:(i<=c->frames?0:0xcdcdcdcd));if(b->output[i]!=want)ok=0;}
 uint32_t hash=2166136261u;for(uint32_t i=0;i<4098;i++)hash=(hash^b->output[i])*16777619u;
 length=0;line[length++]='C';line[length++]='0';line[length++]='3';line[length++]='5';line[length++]='|';
 number(index);number(c->mode);number(c->frames);number(c->instance);number(before);number(after);number(ok);number(hash);
 for(uint32_t i=0;i<16;i++)number(b->context[i]);for(uint32_t i=0;i<4;i++)number(b->parameters[i]);line[length-1]='\n';
 uint32_t written=0;if(!WriteFile(GetStdHandle((uint32_t)-11),line,length,&written,0)||written!=length)ExitProcess(90);
 if(!ok||before!=c->mode||after!=c->mode)ExitProcess(1);
}
void body_probe_entry(void){reset(0);reset(1);for(uint32_t i=0;i<CASE_COUNT;i++)one(i);ExitProcess(0);}
