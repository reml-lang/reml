#include <stddef.h>
#include <stdint.h>
#include <stdio.h>

uint32_t inspect_elements(const uint16_t *samples, size_t count) {
    puts("C region entered");
    if (count == 0) {
        return samples == NULL ? 10 : 20;
    }
    uint32_t total = 0;
    for (size_t index = 0; index < count; ++index) {
        total += samples[index];
    }
    return total;
}

uint32_t inspect_bytes(const uint16_t *samples, size_t byte_count) {
    return inspect_elements(samples, byte_count / sizeof(*samples));
}
