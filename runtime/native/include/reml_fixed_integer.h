/* Native and Wasm Core share ordinary fixed-width arithmetic. */
#ifndef REML_FIXED_INTEGER_H
#define REML_FIXED_INTEGER_H

#include <stdint.h>

enum reml_fixed_int_operation {
    REML_FIXED_INT_ADD = 0,
    REML_FIXED_INT_SUB = 1,
    REML_FIXED_INT_MUL = 2,
    REML_FIXED_INT_DIV = 3,
    REML_FIXED_INT_REM = 4,
    REML_FIXED_INT_POW = 5,
    REML_FIXED_INT_SHL = 6,
    REML_FIXED_INT_SHR = 7,
    REML_FIXED_INT_LSHR = 8,
};

/* 浮動小数点へ換算すると失われる指数の下位ビットを保持する。 */
#define REML_FLOAT_POWI(TYPE, NAME) \
    TYPE NAME(TYPE base, int64_t exponent) { \
        TYPE result = 1; \
        TYPE factor = exponent < 0 ? (TYPE)1 / base : base; \
        uint64_t remaining = exponent < 0 ? 0 - (uint64_t)exponent : (uint64_t)exponent; \
        while (remaining) { \
            if (remaining & 1) result *= factor; \
            remaining >>= 1; \
            if (remaining) factor *= factor; \
        } \
        return result; \
    }

static inline int reml_fixed_int_cast_fits(
    int64_t value, int32_t source_kind, int32_t target_kind, int32_t bits
) {
    if (target_kind == 0) {
        uint64_t magnitude = UINT64_C(1) << (bits - 1);
        int64_t high = (int64_t)(magnitude - 1);
        return source_kind == 1 ? (uint64_t)value <= (uint64_t)high
                                : value >= -high - 1 && value <= high;
    }
    return (source_kind == 1 || value >= 0) && (uint64_t)value <= (UINT64_MAX >> (64 - bits));
}

/* Test the truncated value before any cast. The exclusive upper bound is exactly representable. */
static inline int reml_fixed_float_cast_fits(double truncated, int32_t target_kind, int32_t bits) {
    if (target_kind == 0) {
        double magnitude = (double)(UINT64_C(1) << (bits - 1));
        return truncated >= -magnitude && truncated < magnitude;
    }
    double limit = bits == 64 ? 0x1p64 : (double)(UINT64_C(1) << bits);
    return truncated >= 0.0 && truncated < limit;
}

static inline int reml_fixed_int_power(
    uint64_t left, uint64_t exponent, int32_t is_unsigned, int32_t bits, uint64_t *out
) {
    int negative_base = !is_unsigned && (int64_t)left < 0;
    int negative_result = negative_base && (exponent & 1);
    uint64_t base = negative_base ? 0 - left : left;
    uint64_t limit = is_unsigned
        ? UINT64_MAX >> (64 - bits)
        : (UINT64_C(1) << (bits - 1)) - !negative_result;
    uint64_t result = 1;
    while (exponent) {
        if (exponent & 1) {
            if (base && result > limit / base) return 0;
            result *= base;
        }
        exponent >>= 1;
        if (!exponent) break;
        if (base && base > limit / base) return 0;
        base *= base;
    }
    *out = negative_result ? 0 - result : result;
    return 1;
}

/* Signed arguments are sign-extended. Unsigned arguments and results use 64-bit bit patterns. */
static inline int reml_fixed_int_result(
    uint64_t left, uint64_t right, int32_t operation, int32_t is_unsigned,
    int32_t bits, uint64_t *out
) {
    if (bits != 8 && bits != 16 && bits != 32 && bits != 64) {
        return 0;
    }
    if (operation == REML_FIXED_INT_POW) {
        return (int64_t)right >= 0 && reml_fixed_int_power(left, right, is_unsigned, bits, out);
    }
    if (operation >= REML_FIXED_INT_SHL && operation <= REML_FIXED_INT_LSHR) {
        if (right >= (uint64_t)bits) return 0;
        uint64_t mask = UINT64_MAX >> (64 - bits);
        uint64_t sign_bit = UINT64_C(1) << (bits - 1);
        uint64_t value = left & mask;
        if (operation == REML_FIXED_INT_SHL) {
            value = (value << right) & mask;
        } else {
            int fill = operation == REML_FIXED_INT_SHR && !is_unsigned && (value & sign_bit);
            value >>= right;
            if (fill) value |= mask ^ (mask >> right);
        }
        *out = !is_unsigned && (value & sign_bit) ? value | ~mask : value;
        return 1;
    }
    if (is_unsigned) {
        uint64_t limit = UINT64_MAX >> (64 - bits);
        if (left > limit || right > limit) {
            return 0;
        }
        switch (operation) {
            case REML_FIXED_INT_ADD:
                if (left > limit - right) return 0;
                *out = left + right;
                return 1;
            case REML_FIXED_INT_SUB:
                if (left < right) return 0;
                *out = left - right;
                return 1;
            case REML_FIXED_INT_MUL:
                if (right && left > limit / right) return 0;
                *out = left * right;
                return 1;
            case REML_FIXED_INT_DIV:
                if (!right) return 0;
                *out = left / right;
                return 1;
            case REML_FIXED_INT_REM:
                if (!right) return 0;
                *out = left % right;
                return 1;
            default:
                return 0;
        }
    }
    if (bits == 64) {
        int64_t lhs = (int64_t)left;
        int64_t rhs = (int64_t)right;
        int64_t result;
        switch (operation) {
            case REML_FIXED_INT_ADD:
                if (__builtin_add_overflow(lhs, rhs, &result)) return 0;
                break;
            case REML_FIXED_INT_SUB:
                if (__builtin_sub_overflow(lhs, rhs, &result)) return 0;
                break;
            case REML_FIXED_INT_MUL: {
                // wasm32 で128ビット演算が必要にならないように、符号なしの絶対値を比較する。
                uint64_t a = lhs < 0 ? 0 - left : left;
                uint64_t b = rhs < 0 ? 0 - right : right;
                uint64_t limit = (UINT64_C(1) << 63) - ((lhs < 0) == (rhs < 0));
                if (b && a > limit / b) return 0;
                result = lhs * rhs;
                break;
            }
            case REML_FIXED_INT_DIV:
                if (!rhs || (lhs == INT64_MIN && rhs == -1)) return 0;
                result = lhs / rhs;
                break;
            case REML_FIXED_INT_REM:
                if (!rhs) return 0;
                // INT64_MIN % -1 は Reml では0。Cの未定義動作を避ける。
                result = rhs == -1 ? 0 : lhs % rhs;
                break;
            default:
                return 0;
        }
        *out = (uint64_t)result;
        return 1;
    }
    int64_t minimum = -(INT64_C(1) << (bits - 1));
    int64_t maximum = -minimum - 1;
    int64_t lhs = (int64_t)left;
    int64_t rhs = (int64_t)right;
    if (lhs < minimum || lhs > maximum || rhs < minimum || rhs > maximum) {
        return 0;
    }
    int64_t result;
    switch (operation) {
        case REML_FIXED_INT_ADD: result = lhs + rhs; break;
        case REML_FIXED_INT_SUB: result = lhs - rhs; break;
        case REML_FIXED_INT_MUL: result = lhs * rhs; break;
        case REML_FIXED_INT_DIV:
            if (!rhs) return 0;
            result = lhs / rhs;
            break;
        case REML_FIXED_INT_REM:
            if (!rhs) return 0;
            result = lhs % rhs;
            break;
        default:
            return 0;
    }
    if (result < minimum || result > maximum) {
        return 0;
    }
    *out = (uint64_t)result;
    return 1;
}

#endif
