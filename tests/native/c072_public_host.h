#ifndef C072_PUBLIC_HOST_H
#define C072_PUBLIC_HOST_H
#include <stdint.h>

#define C072_VERSION 1u
#define C072_PROFILE 1u
#define C072_MAX_CASES 128u
#define C072_MAX_FRAMES 4096u
#define C072_MAX_EVENTS 8u
#define C072_EXCESS_EVENTS 4097u
#define C072_INPUT_WORDS 4180u
#define C072_OUTPUT_WORDS 8349u
#define C072_ARRAY_WORDS 4166u
#define C072_MAX_INPUT_BYTES 2140184u
#define C072_MAX_OUTPUT_BYTES 4274712u
#define C072_GUARD_BEFORE 0x13579bdfu
#define C072_GUARD_AFTER 0x2468ace0u
#define C072_POISON 0xa5a5a5a5u

/* Fixed little-endian Windows AMD64 wire. No wire field is a pointer.
 * Event triples are raw [frame, parameter index, f32 bits] words. The parser
 * deliberately leaves event semantics to a separately admitted callee. */
struct C072Header {
    unsigned char magic[8];
    uint32_t version,profile,count,record_words;
};
struct C072Arrays {
    uint32_t state[2][14],audio[4098],events[26],query[14];
};
struct C072Input {
    uint32_t id,op,reset_state,state_mode,buffer_mode,event_mode;
    uint32_t arg0,arg1,arg2,event_count,caller_mxcsr,reserved0,reserved1;
    uint32_t instance;
    struct C072Arrays data;
};
struct C072Output {
    uint32_t id,op,status,mxcsr_before,mxcsr_after,reset_state;
    uint32_t state_mode,buffer_mode,event_mode,arg0,arg1,arg2,event_count;
    uint32_t reserved0,reserved1,reserved2,instance;
    struct C072Arrays before,after;
};
struct C072Check {
    unsigned char magic[8];
    uint32_t version,profile,count,input_record_words,output_record_words;
    uint32_t requested_frames,event_records,operation_mask,instance_mask,max_process_frames;
};

_Static_assert(sizeof(void*)==8,"AMD64 pointers required");
_Static_assert(sizeof(float)==4,"binary32 ABI required");
_Static_assert(sizeof(struct C072Header)==24,"header wire bytes");
_Static_assert(sizeof(struct C072Arrays)==C072_ARRAY_WORDS*4,"five guarded arrays");
_Static_assert(sizeof(struct C072Input)==C072_INPUT_WORDS*4,"input wire bytes");
_Static_assert(sizeof(struct C072Output)==C072_OUTPUT_WORDS*4,"output wire bytes");
_Static_assert(sizeof(struct C072Check)==48,"parse-only summary bytes");
_Static_assert(__builtin_offsetof(struct C072Input,instance)==13*4,"input instance offset");
_Static_assert(__builtin_offsetof(struct C072Input,data)==14*4,"input arrays offset");
_Static_assert(__builtin_offsetof(struct C072Output,instance)==16*4,"output instance offset");
_Static_assert(__builtin_offsetof(struct C072Output,before)==17*4,"output before offset");
_Static_assert(__builtin_offsetof(struct C072Output,after)==4183*4,"output after offset");
_Static_assert(24+C072_MAX_CASES*sizeof(struct C072Input)==C072_MAX_INPUT_BYTES,"maximum input bytes");
_Static_assert(24+C072_MAX_CASES*sizeof(struct C072Output)==C072_MAX_OUTPUT_BYTES,"maximum stdout bytes");
_Static_assert(C072_MAX_CASES*C072_MAX_FRAMES==524288,"requested frame bound");
_Static_assert(C072_MAX_CASES*C072_MAX_EVENTS==1024,"event record bound");

typedef uint32_t (*C072Query)(void*,uint32_t);
typedef uint32_t (*C072Prepare)(void*,uint32_t,float,uint32_t);
typedef uint32_t (*C072Lifecycle)(void*);
typedef uint32_t (*C072SetParam)(void*,uint32_t,float);
typedef uint32_t (*C072Process)(void*,const void*,void*,uint32_t);
typedef uint32_t (*C072ProcessEvents)(void*,const void*,void*,uint32_t,const void*,uint32_t);
typedef uint32_t (*C072Read)(const void*,void*,uint32_t);
#endif
