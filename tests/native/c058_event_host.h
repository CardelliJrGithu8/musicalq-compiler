#ifndef C058_EVENT_HOST_H
#define C058_EVENT_HOST_H
#include <stdint.h>

#define C058_VERSION 1u
#define C058_PROFILE 0u
#define C058_MAX_CASES 64u
#define C058_MAX_FRAMES 18u
#define C058_MAX_EVENTS 8u
#define C058_EXCESS_EVENTS 4097u
#define C058_INPUT_WORDS 87u
#define C058_OUTPUT_WORDS 164u
#define C058_ARRAY_WORDS 74u
#define C058_GUARD_BEFORE 0x13579bdfu
#define C058_GUARD_AFTER 0x2468ace0u
#define C058_POISON 0xa5a5a5a5u

/* Fixed little-endian Windows AMD64 wire. No wire field is a pointer.
 * Event triples are raw [frame, parameter index, f32 bits] words. Semantic
 * event errors are deliberately not interpreted by the host parser. */
struct C058Header {
    unsigned char magic[8];
    uint32_t version,profile,count,record_words;
};
struct C058Arrays {
    uint32_t state[14],audio[20],events[26],query[14];
};
struct C058Input {
    uint32_t id,op,reset_state,state_mode,buffer_mode,event_mode;
    uint32_t arg0,arg1,arg2,event_count,caller_mxcsr,reserved0,reserved1;
    struct C058Arrays data;
};
struct C058Output {
    uint32_t id,op,status,mxcsr_before,mxcsr_after,reset_state;
    uint32_t state_mode,buffer_mode,event_mode,arg0,arg1,arg2,event_count;
    uint32_t reserved0,reserved1,reserved2;
    struct C058Arrays before,after;
};
struct C058Check {
    unsigned char magic[8];
    uint32_t version,profile,count,input_record_words,output_record_words;
    uint32_t requested_frames,event_records,operation_mask;
};

_Static_assert(sizeof(void*)==8,"AMD64 pointers required");
_Static_assert(sizeof(float)==4,"binary32 ABI required");
_Static_assert(sizeof(struct C058Header)==24,"header wire bytes");
_Static_assert(sizeof(struct C058Arrays)==C058_ARRAY_WORDS*4,"four guarded arrays");
_Static_assert(sizeof(struct C058Input)==C058_INPUT_WORDS*4,"input wire bytes");
_Static_assert(sizeof(struct C058Output)==C058_OUTPUT_WORDS*4,"output wire bytes");
_Static_assert(sizeof(struct C058Check)==40,"parse-only summary bytes");
_Static_assert(__builtin_offsetof(struct C058Input,data)==13*4,"input arrays offset");
_Static_assert(__builtin_offsetof(struct C058Output,before)==16*4,"output before offset");
_Static_assert(__builtin_offsetof(struct C058Output,after)==90*4,"output after offset");
_Static_assert(24+C058_MAX_CASES*sizeof(struct C058Output)<=65536,"stdout bound");

typedef uint32_t (*C058Query)(void*,uint32_t);
typedef uint32_t (*C058Prepare)(void*,uint32_t,float,uint32_t);
typedef uint32_t (*C058Lifecycle)(void*);
typedef uint32_t (*C058SetParam)(void*,uint32_t,float);
typedef uint32_t (*C058Process)(void*,const void*,void*,uint32_t);
typedef uint32_t (*C058ProcessEvents)(void*,const void*,void*,uint32_t,const void*,uint32_t);
typedef uint32_t (*C058Read)(const void*,void*,uint32_t);
#endif
