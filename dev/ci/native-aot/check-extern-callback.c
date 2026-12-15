#include <stdint.h>

typedef double (*callback_fn)(double);
typedef int32_t (*signed_callback_fn)(int32_t);

double reml_verify_ffi_call_callback(callback_fn callback, double value);
int32_t reml_verify_ffi_call_signed_callback(signed_callback_fn callback, int32_t value);
int64_t reml_verify_ffi_callbacks_completed(void);

#ifndef REML_VERIFY_FFI_ORACLE
static int64_t completed;

double reml_verify_ffi_call_callback(callback_fn callback, double value) {
    double result = callback(value);
    completed += 1;
    return result;
}

int32_t reml_verify_ffi_call_signed_callback(signed_callback_fn callback, int32_t value) {
    int32_t result = callback(value);
    completed += 1;
    return result;
}

int64_t reml_verify_ffi_callbacks_completed(void) {
    return completed;
}
#else
static double twice(double value) {
    return 2.0 * value;
}

static int32_t negate(int32_t value) {
    return -value;
}

int main(void) {
    const double result = reml_verify_ffi_call_callback(twice, 21.0);
    const int32_t signed_result = reml_verify_ffi_call_signed_callback(negate, -42);
    return reml_verify_ffi_callbacks_completed() == 2 && signed_result == 42 ? (int)result : 1;
}
#endif
