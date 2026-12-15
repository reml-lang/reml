#include <stdbool.h>
#include <stdint.h>

typedef int8_t (*calculate_fn)(int8_t, uint16_t, float, bool);
typedef double (*float_fn)(double);

int8_t reml_verify_ffi_indirect_mix(int8_t, uint16_t, float, bool);
calculate_fn reml_verify_ffi_select_target(bool);
int8_t reml_verify_ffi_apply_target(calculate_fn);
double reml_verify_ffi_apply_float_target(float_fn, double);
calculate_fn reml_verify_ffi_null_target(void);
void reml_verify_ffi_indirect_void(void);
int64_t reml_verify_ffi_indirect_void_calls(void);

#ifndef REML_VERIFY_FFI_ORACLE
static int64_t void_calls;

int8_t reml_verify_ffi_indirect_mix(int8_t first, uint16_t second, float scale, bool flag) {
    return (int8_t)(first + second + (int)scale + flag);
}

static int8_t other_calculation(int8_t first, uint16_t second, float scale, bool flag) {
    return (int8_t)(first - second + (int)scale + flag);
}

calculate_fn reml_verify_ffi_select_target(bool primary) {
    return primary ? reml_verify_ffi_indirect_mix : other_calculation;
}

int8_t reml_verify_ffi_apply_target(calculate_fn target) {
    return target(-13, 52, 2.0f, true);
}

double reml_verify_ffi_apply_float_target(float_fn target, double value) {
    return target(value);
}

calculate_fn reml_verify_ffi_null_target(void) {
    return (calculate_fn)0;
}

void reml_verify_ffi_indirect_void(void) {
    ++void_calls;
}

int64_t reml_verify_ffi_indirect_void_calls(void) {
    return void_calls;
}

#else
static double absolute_value(double value) {
    return value < 0.0 ? -value : value;
}

int main(void) {
    calculate_fn (*volatile select_target)(bool) = reml_verify_ffi_select_target;
    calculate_fn target = select_target(true);
    calculate_fn other = select_target(false);
    void (*volatile notify)(void) = reml_verify_ffi_indirect_void;
    notify();
    if (target(-13, 52, 2.0f, true) == 42 &&
        other(-13, 52, 2.0f, true) == -62 &&
        reml_verify_ffi_apply_target(target) == 42 &&
        reml_verify_ffi_apply_float_target(absolute_value, -42.0) == 42.0 &&
        reml_verify_ffi_null_target() == (calculate_fn)0 &&
        reml_verify_ffi_indirect_void_calls() == 1) {
        return 42;
    }
    return 1;
}
#endif
