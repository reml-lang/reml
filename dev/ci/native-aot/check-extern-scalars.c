#include <stdint.h>

int32_t reml_verify_ffi_i32(int32_t);
uint32_t reml_verify_ffi_u32(uint32_t);
int64_t reml_verify_ffi_i64(int64_t);
uint64_t reml_verify_ffi_u64(uint64_t);
float reml_verify_ffi_f32(float);
double reml_verify_ffi_f64(double);
int64_t reml_verify_ffi_stack(
    int32_t, double, int64_t, double, int32_t, double,
    int64_t, double, int32_t, double, int64_t, double,
    int32_t, double, int64_t, double, int32_t, float, int64_t, double
);

#ifndef REML_VERIFY_FFI_ORACLE
int32_t reml_verify_ffi_i32(int32_t x) { return x - 1; }
uint32_t reml_verify_ffi_u32(uint32_t x) { return x + 42; }
int64_t reml_verify_ffi_i64(int64_t x) { return x - 42; }
uint64_t reml_verify_ffi_u64(uint64_t x) { return x + 42; }
float reml_verify_ffi_f32(float x) { return x - 0.5f; }
double reml_verify_ffi_f64(double x) { return x + 0.25; }

int64_t reml_verify_ffi_stack(
    int32_t a, double p, int64_t b, double q, int32_t c, double r,
    int64_t d, double s, int32_t e, double t, int64_t f, double u,
    int32_t g, double v, int64_t h, double w, int32_t i, float x,
    int64_t j, double y
) {
    return a == -1 && b == -2 && c == -3 && d == -4 && e == -5
        && f == -6 && g == -7 && h == -8 && i == -9 && j == -10
        && p == 1.25 && q == 2.25 && r == 3.25 && s == 4.25 && t == 5.25
        && u == 6.25 && v == 7.25 && w == 8.25 && x == 9.25f && y == 10.25
        ? 42 : 6;
}

#else
int main(void) {
    if (reml_verify_ffi_i32(-41) != -42) return 1;
    if (reml_verify_ffi_u32(UINT32_C(4026531840)) != UINT32_C(4026531882)) return 2;
    if (reml_verify_ffi_i64(INT64_C(-4294967296)) != INT64_C(-4294967338)) return 3;
    if (reml_verify_ffi_u64(UINT64_C(17293822569102704640)) != UINT64_C(17293822569102704682)) return 4;
    if (reml_verify_ffi_f32(-10.0f) != -10.5f) return 5;
    if (reml_verify_ffi_f64(16777216.0) != 16777216.25) return 6;
    return (int)reml_verify_ffi_stack(-1, 1.25, -2, 2.25, -3, 3.25, -4, 4.25, -5, 5.25,
                                    -6, 6.25, -7, 7.25, -8, 8.25, -9, 9.25f, -10, 10.25);
}
#endif
