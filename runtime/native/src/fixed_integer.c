#include "../include/reml_fixed_integer.h"
#include "../include/reml_runtime.h"
#include <stdlib.h>

REML_FLOAT_POWI(float, reml_float_powi_f32_v1)
REML_FLOAT_POWI(double, reml_float_powi_f64_v1)

uint64_t reml_fixed_int_checked(
    uint64_t left, uint64_t right, int32_t operation, int32_t is_unsigned, int32_t bits
) {
    uint64_t result;
    if (!reml_fixed_int_result(left, right, operation, is_unsigned, bits, &result)) {
        abort();
    }
    return result;
}

uint64_t reml_fixed_int_propagating(
    uint64_t left, uint64_t right, int32_t operation, int32_t is_unsigned, int32_t bits
) {
    uint64_t result;
    if (reml_fixed_int_result(left, right, operation, is_unsigned, bits, &result)) {
        return result;
    }
    if (right == 0 && (operation == REML_FIXED_INT_DIV || operation == REML_FIXED_INT_REM)) {
        reml_panic_raise("division by zero", sizeof("division by zero") - 1);
    } else if (operation == REML_FIXED_INT_POW && (int64_t)right < 0) {
        reml_panic_raise("negative integer exponent", sizeof("negative integer exponent") - 1);
    } else if (operation >= REML_FIXED_INT_SHL && operation <= REML_FIXED_INT_LSHR) {
        reml_panic_raise("shift count out of range", sizeof("shift count out of range") - 1);
    } else {
        reml_panic_raise("integer overflow", sizeof("integer overflow") - 1);
    }
    return 0;
}
