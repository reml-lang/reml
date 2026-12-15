#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>

int64_t reml_verify_ffi_read_pair(int16_t, const int32_t *, const int16_t *, bool,
                                  const bool *, const double *, const uint8_t *);
int64_t reml_verify_ffi_pointer_must_not_run(const int32_t *, const int32_t *);
void reml_verify_ffi_print_borrow(const int32_t *);

#ifndef REML_VERIFY_FFI_ORACLE
int64_t reml_verify_ffi_read_pair(int16_t offset, const int32_t *left, const int16_t *right,
                                  bool enabled, const bool *ready, const double *factor,
                                  const uint8_t *marker) {
    return enabled && *ready && *factor == 1.25 && *marker == 240
        ? (int64_t)*left + *right + offset : 0;
}

int64_t reml_verify_ffi_pointer_must_not_run(const int32_t *left, const int32_t *right) {
    (void)left;
    (void)right;
    puts("C に到達");
    return 99;
}

void reml_verify_ffi_print_borrow(const int32_t *value) {
    printf("借用 %d\n", (int)*value);
}
#else
int main(void) {
    int32_t left = 7;
    const int32_t *address = &left;
    left = 34;
    int16_t right = 10;
    const bool ready = true;
    const double factor = 1.25;
    const uint8_t marker = 240;
    return (int)reml_verify_ffi_read_pair(-2, address, &right, true, &ready, &factor, &marker);
}
#endif
