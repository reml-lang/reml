#include "../include/reml_runtime.h"
#include <limits.h>
#include <stdint.h>

int64_t reml_int_add_checked(int64_t left, int64_t right) {
    int64_t result;
    if (__builtin_add_overflow(left, right, &result)) {
        panic("integer addition trap");
    }
    return result;
}

int64_t reml_int_sub_checked(int64_t left, int64_t right) {
    int64_t result;
    if (__builtin_sub_overflow(left, right, &result)) {
        panic("integer subtraction trap");
    }
    return result;
}

int64_t reml_int_mul_checked(int64_t left, int64_t right) {
    int64_t result;
    if (__builtin_mul_overflow(left, right, &result)) {
        panic("integer multiplication trap");
    }
    return result;
}

int64_t reml_int_div_checked(int64_t left, int64_t right) {
    if (right == 0 || (left == INT64_MIN && right == -1)) {
        panic("integer division trap");
    }
    return left / right;
}

int64_t reml_int_rem_checked(int64_t left, int64_t right) {
    if (right == 0 || (left == INT64_MIN && right == -1)) {
        panic("integer remainder trap");
    }
    return left % right;
}
