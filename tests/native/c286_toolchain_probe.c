#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <immintrin.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "c126_public_host.h"

#if __has_feature(address_sanitizer)
static __declspec(noinline) int read_heap_sample(size_t index) {
    volatile int *samples = malloc(4 * sizeof(int));
    if (!samples) {
        return 70;
    }
    for (size_t i = 0; i < 4; ++i) {
        samples[i] = (int)i;
    }
    int result = samples[index];
    free((void *)samples);
    return result;
}
#endif

int main(int argc, char **argv) {
#if __has_feature(address_sanitizer)
    if (argc == 2 && strcmp(argv[1], "invalid-sample") == 0) {
        return read_heap_sample(4);
    }
    if (read_heap_sample(2) != 2) {
        return 71;
    }
#endif
    if (argc != 1 || !argv[0]) {
        return 64;
    }

    LARGE_INTEGER frequency, before, after;
    if (!QueryPerformanceFrequency(&frequency) || frequency.QuadPart <= 0 ||
        !QueryPerformanceCounter(&before)) {
        return 72;
    }
    volatile float input = -0.625f;
    float output = _mm_cvtss_f32(_mm_mul_ss(_mm_set_ss(input), _mm_set_ss(0.5f)));
    uint32_t bits;
    memcpy(&bits, &output, sizeof(bits));
    if (bits != 0xbea00000u || !QueryPerformanceCounter(&after) ||
        after.QuadPart < before.QuadPart) {
        return 73;
    }
    printf("host-wire=%zu/%zu f32=%08x qpc=ok asan=%d\n",
           sizeof(struct C126Input), sizeof(struct C126Output),
           (unsigned)bits, __has_feature(address_sanitizer));
    return 0;
}
