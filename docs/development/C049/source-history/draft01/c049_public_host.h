#ifndef C049_PUBLIC_HOST_H
#define C049_PUBLIC_HOST_H
#include <stdint.h>
#define C049_MAX_CASES 64u
#define C049_MAX_FRAMES 18u
#define C049_INPUT_WORDS 43u
#define C049_OUTPUT_WORDS 104u
#define C049_GUARD_BEFORE 0x13579bdfu
#define C049_GUARD_AFTER 0x2468ace0u
#define C049_POISON 0xa5a5a5a5u
/* Little-endian wire, Windows AMD64 only. No pointers occur in either record. */
struct C049Header { unsigned char magic[8]; uint32_t version,profile,count,record_words; };
struct C049Input { uint32_t id,op,reset,flags,a,b,c,mxcsr,reserved; uint32_t state[14],audio[20]; };
struct C049Output { uint32_t id,op,status,mxcsr_before,mxcsr_after,flags,reset,reserved;
    uint32_t state_before[14],state_after[14],audio_before[20],audio_after[20],query[14],info[8],read[6]; };
_Static_assert(sizeof(void*)==8,"AMD64 host only");
_Static_assert(sizeof(struct C049Header)==24,"header wire bytes");
_Static_assert(sizeof(struct C049Input)==C049_INPUT_WORDS*4,"input wire bytes");
_Static_assert(sizeof(struct C049Output)==C049_OUTPUT_WORDS*4,"output wire bytes");
typedef uint32_t (*C049Query)(void*,uint32_t);
typedef uint32_t (*C049Prepare)(void*,uint32_t,float,uint32_t);
typedef uint32_t (*C049Lifecycle)(void*);
typedef uint32_t (*C049SetParam)(void*,uint32_t,float);
typedef uint32_t (*C049Process)(void*,const void*,void*,uint32_t);
typedef uint32_t (*C049Read)(const void*,void*,uint32_t);
#endif