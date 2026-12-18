#ifndef C156_F03_HOST_H
#define C156_F03_HOST_H
#include <stdint.h>
#define C156_VERSION 1u
#define C156_PROFILE 156u
#define C156_MAX_CASES 128u
#define C156_MAX_FRAMES 64u
#define C156_MAX_EVENTS 48u
#define C156_EXCESS_EVENTS 4097u
#define C156_INPUT_WORDS 270u
#define C156_OUTPUT_WORDS 533u
#define C156_ARRAY_WORDS 256u
#define C156_MAX_INPUT_BYTES 138264u
#define C156_MAX_OUTPUT_BYTES 272920u
#define C156_GUARD_BEFORE 0x13579bdfu
#define C156_GUARD_AFTER 0x2468ace0u
#define C156_POISON 0xa5a5a5a5u

struct C156Header { unsigned char magic[8]; uint32_t version,profile,count,record_words; };
struct C156Arrays { uint32_t state[2][15],audio[66],events[146],query[14]; };
struct C156Input {
    uint32_t id,op,reset_state,state_mode,buffer_mode,event_mode;
    uint32_t arg0,arg1,arg2,event_count,caller_mxcsr,reserved0,reserved1,instance;
    struct C156Arrays data;
};
struct C156Output {
    uint32_t id,op,status,mxcsr_before,mxcsr_after,reset_state;
    uint32_t state_mode,buffer_mode,event_mode,arg0,arg1,arg2,event_count;
    uint32_t reserved0,reserved1,reserved2,instance;
    uint32_t read_status,read_mxcsr_before,read_mxcsr_after,raw_eligible;
    struct C156Arrays before,after;
};
struct C156Check {
    unsigned char magic[8];
    uint32_t version,profile,count,input_record_words,output_record_words;
    uint32_t requested_frames,event_records,operation_mask,instance_mask,max_process_frames;
};
_Static_assert(sizeof(void*)==8 && sizeof(float)==4,"Windows AMD64 ABI");
_Static_assert(sizeof(struct C156Header)==24,"header");
_Static_assert(sizeof(struct C156Arrays)==C156_ARRAY_WORDS*4,"guarded arrays");
_Static_assert(sizeof(struct C156Input)==C156_INPUT_WORDS*4,"input");
_Static_assert(sizeof(struct C156Output)==C156_OUTPUT_WORDS*4,"complete output");
_Static_assert(sizeof(struct C156Check)==48,"parse-only summary");
_Static_assert(__builtin_offsetof(struct C156Input,data)==14*4,"input prefix");
_Static_assert(__builtin_offsetof(struct C156Output,before)==21*4,"output prefix");
_Static_assert(__builtin_offsetof(struct C156Output,after)==277*4,"output before extent");
_Static_assert(24+C156_MAX_CASES*sizeof(struct C156Input)==C156_MAX_INPUT_BYTES,"input cap");
_Static_assert(24+C156_MAX_CASES*sizeof(struct C156Output)==C156_MAX_OUTPUT_BYTES,"stdout cap");
_Static_assert(C156_MAX_OUTPUT_BYTES<2*1024*1024,"fits bounded parent pipe");
_Static_assert(C156_MAX_CASES*C156_MAX_FRAMES==8192,"requested frame cap");
_Static_assert(C156_MAX_CASES*C156_MAX_EVENTS==6144,"physical event record cap");
typedef uint32_t (*C156Query)(void*,uint32_t);
typedef uint32_t (*C156Prepare)(void*,uint32_t,float,uint32_t);
typedef uint32_t (*C156Lifecycle)(void*);
typedef uint32_t (*C156SetParam)(void*,uint32_t,float);
typedef uint32_t (*C156Process)(void*,const void*,void*,uint32_t);
typedef uint32_t (*C156ProcessEvents)(void*,const void*,void*,uint32_t,const void*,uint32_t);
typedef uint32_t (*C156Read)(const void*,void*,uint32_t);
#endif
