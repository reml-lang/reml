#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <zlib.h>

size_t format_label(char *destination, size_t capacity) {
    puts("C output entered");
    const int written = snprintf(destination, capacity, "sensor-%d", 42);
    return written >= 0 && (size_t)written < capacity ? (size_t)written : SIZE_MAX;
}

size_t update_label(char *destination, size_t capacity) {
    if (capacity < sizeof "sensor-42" || memcmp(destination, "sensor-42", sizeof "sensor-42") != 0) {
        return SIZE_MAX;
    }
    destination[0] = 'S';
    return sizeof "sensor-42" - 1;
}

size_t missing_terminator(char *destination, size_t capacity) {
    if (capacity < 2) {
        return SIZE_MAX;
    }
    destination[0] = 'X';
    return 1;
}

size_t invalid_length(uint8_t *destination, size_t capacity) {
    if (capacity == 0 || capacity == SIZE_MAX) {
        return SIZE_MAX;
    }
    destination[0] = 7;
    return capacity + 1;
}

size_t checked_compress2(Bytef *destination, size_t capacity) {
    static const Bytef source[] = {'r', 'e', 'm', 'l'};
    const uLong source_length = (uLong)sizeof source;
    uLongf written = (uLongf)capacity;
    if ((size_t)written != capacity) {
        return SIZE_MAX;
    }
    const int status = compress2(destination, &written, source, source_length, 0);
    if (status != Z_OK || written > capacity) {
        return SIZE_MAX;
    }
    Bytef decoded[sizeof source];
    uLongf decoded_length = sizeof decoded;
    if (uncompress(decoded, &decoded_length, destination, written) != Z_OK
        || decoded_length != source_length || memcmp(source, decoded, sizeof source) != 0) {
        return SIZE_MAX;
    }
    return (size_t)written;
}
