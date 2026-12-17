#include "../include/reml_runtime.h"
#include <limits.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

void* reml_str_concat_parts(
    const uint8_t* left_data,
    int64_t left_length,
    const uint8_t* right_data,
    int64_t right_length,
    int64_t* out_length
) {
    if (left_length < 0 || right_length < 0 || out_length == NULL ||
        (left_length > 0 && left_data == NULL) ||
        (right_length > 0 && right_data == NULL) ||
        left_length > INT64_MAX - right_length) {
        abort();
    }
    int64_t length = left_length + right_length;
    uint8_t* data = (uint8_t*)mem_alloc((size_t)length + 1);
    if (data == NULL) {
        abort();
    }
    if (left_length > 0) {
        memcpy(data, left_data, (size_t)left_length);
    }
    if (right_length > 0) {
        memcpy(data + left_length, right_data, (size_t)right_length);
    }
    data[length] = 0;
    *out_length = length;
    return data;
}
