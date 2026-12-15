/**
 * @file string_concat.c
 * @brief String concatenation utilities.
 *
 * Corresponds to LLVM IR `@reml_str_concat(Str, Str) -> Str`.
 * Concatenates two strings and returns a new `reml_string_t`.
 */

#include "../include/reml_runtime.h"
#include <string.h>

/**
 * @brief Concatenates two strings and returns the result.
 *
 * @param left Left-hand string.
 * @param right Right-hand string.
 * @return Concatenated result owned by the caller. Inputs are borrowed.
 *
 * @note Treats inputs with `data == NULL` or `length < 0` as empty.
 * @note Uses mem_alloc when both inputs are nonempty. If one input is empty, shares the other input's storage.
 */
reml_string_t reml_str_concat(reml_string_t left, reml_string_t right) {
    int64_t left_len = left.length;
    int64_t right_len = right.length;
    if (left.data == NULL || left_len < 0) {
        left_len = 0;
    }
    if (right.data == NULL || right_len < 0) {
        right_len = 0;
    }
    if (left_len == 0) {
        if (right_len == 0) {
            return (reml_string_t){"", 0};
        }
        reml_string_retain(right);
        return right;
    }
    if (right_len == 0) {
        reml_string_retain(left);
        return left;
    }
    if (left_len > INT64_MAX - right_len) {
        panic("invalid string concatenation");
    }
    int64_t total_len = left_len + right_len;
    char* buf = (char*)mem_alloc((size_t)total_len + 1);
    reml_string_register_owned_data(buf);
    if (left_len > 0) {
        memcpy(buf, left.data, (size_t)left_len);
    }
    if (right_len > 0) {
        memcpy(buf + left_len, right.data, (size_t)right_len);
    }
    buf[total_len] = '\0';
    reml_string_t result = {buf, total_len};
    return result;
}
