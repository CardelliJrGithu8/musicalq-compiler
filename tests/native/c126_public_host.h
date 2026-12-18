#ifndef C126_PUBLIC_HOST_H
#define C126_PUBLIC_HOST_H
#include <stdint.h>

#if !defined(_WIN64) || (!defined(_M_X64) && !defined(__x86_64__))
#error C126 requires the Windows AMD64 ABI
#endif
#if defined(__BYTE_ORDER__) && __BYTE_ORDER__ != __ORDER_LITTLE_ENDIAN__
#error C126 requires little-endian words
#endif

#define C126_VERSION 1u
#define C126_PROFILE 1u
#define C126_MAX_CASES 128u
#define C126_MAX_FRAMES 64u
#define C126_STATE_WORDS 11u
#define C126_STATE_BANK_WORDS 13u
#define C126_AUDIO_WORDS 66u
#define C126_QUERY_WORDS 14u
#define C126_INPUT_WORDS 186u
#define C126_OUTPUT_WORDS 361u
#define C126_ARRAY_WORDS 172u
#define C126_MAX_INPUT_BYTES 95256u
#define C126_MAX_OUTPUT_BYTES 184856u
#define C126_GUARD_BEFORE 0x13579bdfu
#define C126_GUARD_AFTER 0x2468ace0u
#define C126_POISON 0xa5a5a5a5u

/* Fixed little-endian, pointer-free profile. The host checks transport and
 * mapped backing bounds, not the status or numerical meaning of a call. */
struct C126Header {
    unsigned char magic[8];
    uint32_t version,profile,count,record_words;
};
struct C126Arrays {
    uint32_t state[2][C126_STATE_BANK_WORDS];
    uint32_t input[C126_AUDIO_WORDS],output[C126_AUDIO_WORDS];
    uint32_t query[C126_QUERY_WORDS];
};
struct C126Input {
    uint32_t id,op,reset_state,state_mode,input_mode,output_mode;
    uint32_t arg0,arg1,arg2,caller_mxcsr,reserved0,reserved1,reserved2,instance;
    struct C126Arrays data;
};
struct C126Output {
    uint32_t id,op,status,mxcsr_before,mxcsr_after,reset_state;
    uint32_t state_mode,input_mode,output_mode,arg0,arg1,arg2,host_dispatch_ordinal;
    uint32_t reserved0,reserved1,reserved2,instance;
    struct C126Arrays before,after;
};
struct C126Check {
    unsigned char magic[8];
    uint32_t version,profile,count,input_record_words,output_record_words;
    uint32_t requested_frames,process_records,operation_mask,instance_mask,max_process_frames;
};

_Static_assert(sizeof(void*)==8,"AMD64 pointers required");
_Static_assert(sizeof(float)==4,"binary32 ABI required");
_Static_assert(sizeof(uint32_t)==4&&sizeof(int32_t)==4,"32-bit wire/status words");
_Static_assert(sizeof(struct C126Header)==24,"header wire bytes");
_Static_assert(sizeof(struct C126Arrays)==C126_ARRAY_WORDS*4,"five guarded arrays");
_Static_assert(sizeof(struct C126Input)==C126_INPUT_WORDS*4,"input wire bytes");
_Static_assert(sizeof(struct C126Output)==C126_OUTPUT_WORDS*4,"output wire bytes");
_Static_assert(sizeof(struct C126Check)==48,"parse-only summary bytes");
_Static_assert((C126_STATE_BANK_WORDS-2)*4==44,"exact guarded instance bytes");
_Static_assert(C126_STATE_WORDS+2==C126_STATE_BANK_WORDS,"no gap after instance");
_Static_assert(__builtin_offsetof(struct C126Arrays,state[0][12])==48,"bank0 immediate trailing guard");
_Static_assert(__builtin_offsetof(struct C126Arrays,state[1][12])==100,"bank1 immediate trailing guard");
_Static_assert(__builtin_offsetof(struct C126Arrays,input)==104,"input backing offset");
_Static_assert(__builtin_offsetof(struct C126Arrays,output)==368,"output backing offset");
_Static_assert(__builtin_offsetof(struct C126Arrays,query)==632,"query backing offset");
_Static_assert(__builtin_offsetof(struct C126Input,instance)==13*4,"input instance offset");
_Static_assert(__builtin_offsetof(struct C126Input,data)==56,"input arrays offset");
_Static_assert(__builtin_offsetof(struct C126Output,instance)==16*4,"output instance offset");
_Static_assert(__builtin_offsetof(struct C126Output,before)==68,"output before offset");
_Static_assert(__builtin_offsetof(struct C126Output,after)==756,"output after offset");
_Static_assert(24+C126_MAX_CASES*sizeof(struct C126Input)==C126_MAX_INPUT_BYTES,"maximum fixture bytes");
_Static_assert(24+C126_MAX_CASES*sizeof(struct C126Output)==C126_MAX_OUTPUT_BYTES,"maximum binary stdout bytes");
_Static_assert(C126_MAX_CASES*C126_MAX_FRAMES==8192,"requested frame sum bound");

/* Status is i32 in the public ABI; its exact low32 bits are captured as u32.
 * Audio pointers remain opaque here so malformed-alignment probes are never
 * dereferenced or given a C float-alignment assumption by the host. */
typedef int32_t (*C126Query)(void*,uint32_t);
typedef int32_t (*C126Prepare)(void*,uint32_t,float,uint32_t);
typedef int32_t (*C126Lifecycle)(void*);
typedef int32_t (*C126SetParam)(void*,uint32_t,float);
typedef int32_t (*C126Process)(void*,const void*,void*,uint32_t);
#endif
