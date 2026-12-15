#include <stddef.h>
#include <stdint.h>

uint32_t add_samples(uint16_t *left, size_t left_count,
                     uint16_t *right, size_t right_count) {
    for (size_t index = 0; index < left_count; ++index) {
        left[index] += 1;
    }
    for (size_t index = 0; index < right_count; ++index) {
        right[index] += 2;
    }
    return 1;
}
