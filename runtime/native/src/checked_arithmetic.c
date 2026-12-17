#include "../include/reml_runtime.h"
#include <limits.h>
#include <stdint.h>
#include <stdlib.h>

int64_t reml_int_add_checked(int64_t left, int64_t right) {
#if defined(__GNUC__) || defined(__clang__)
    int64_t result;
    if (__builtin_add_overflow(left, right, &result)) {
        abort();
    }
    return result;
#else
    if ((right > 0 && left > INT64_MAX - right) ||
        (right < 0 && left < INT64_MIN - right)) {
        abort();
    }
    return left + right;
#endif
}

int64_t reml_int_sub_checked(int64_t left, int64_t right) {
#if defined(__GNUC__) || defined(__clang__)
    int64_t result;
    if (__builtin_sub_overflow(left, right, &result)) {
        abort();
    }
    return result;
#else
    if ((right < 0 && left > INT64_MAX + right) ||
        (right > 0 && left < INT64_MIN + right)) {
        abort();
    }
    return left - right;
#endif
}

int64_t reml_int_mul_checked(int64_t left, int64_t right) {
#if defined(__GNUC__) || defined(__clang__)
    int64_t result;
    if (__builtin_mul_overflow(left, right, &result)) {
        abort();
    }
    return result;
#else
    if (left == 0 || right == 0) {
        return 0;
    }
    if (left > 0) {
        if (right > 0) {
            if (left > INT64_MAX / right) {
                abort();
            }
        } else {
            if (right < INT64_MIN / left) {
                abort();
            }
        }
    } else {
        if (right > 0) {
            if (left < INT64_MIN / right) {
                abort();
            }
        } else {
            if (right == -1 && left == INT64_MIN) {
                abort();
            }
            if (left < INT64_MAX / right) {
                abort();
            }
        }
    }
    return left * right;
#endif
}

int64_t reml_int_div_checked(int64_t left, int64_t right) {
    if (right == 0 || (left == INT64_MIN && right == -1)) {
        abort();
    }
    return left / right;
}

int64_t reml_int_rem_checked(int64_t left, int64_t right) {
    if (right == 0 || (left == INT64_MIN && right == -1)) {
        abort();
    }
    return left % right;
}
