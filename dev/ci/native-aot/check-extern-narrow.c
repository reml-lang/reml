#include <stdbool.h>
#include <stdint.h>

int8_t reml_verify_ffi_i8(int8_t);
uint8_t reml_verify_ffi_u8(uint8_t);
int16_t reml_verify_ffi_i16(int16_t);
uint16_t reml_verify_ffi_u16(uint16_t);
bool reml_verify_ffi_bool(bool);
void reml_verify_ffi_reset(void);
void reml_verify_ffi_note(int8_t, uint8_t, int16_t, uint16_t, bool,
                          int8_t, uint8_t, int16_t, uint16_t, bool, int8_t);
uint8_t reml_verify_ffi_count(void);

#ifndef REML_VERIFY_FFI_ORACLE
static uint8_t count;

int8_t reml_verify_ffi_i8(int8_t x) { return x == -125 ? -42 : 1; }
uint8_t reml_verify_ffi_u8(uint8_t x) { return x == 240 ? 250 : 2; }
int16_t reml_verify_ffi_i16(int16_t x) { return x == -32000 ? -1042 : 3; }
uint16_t reml_verify_ffi_u16(uint16_t x) { return x == 64000 ? 65042 : 4; }
bool reml_verify_ffi_bool(bool x) { return !x; }
void reml_verify_ffi_reset(void) { count = 0; }
uint8_t reml_verify_ffi_count(void) { return count; }

void reml_verify_ffi_note(int8_t a, uint8_t b, int16_t c, uint16_t d, bool e,
                          int8_t f, uint8_t g, int16_t h, uint16_t i, bool j, int8_t k) {
    if (a == -125 && b == 240 && c == -32000 && d == 64000 && e
        && f == -19 && g == 219 && h == -31003 && i == 65042 && !j && k == -100) {
        ++count;
    } else {
        count = 99;
    }
}
#else
int main(void) {
    if (reml_verify_ffi_i8(-125) != -42) return 1;
    if (reml_verify_ffi_u8(240) != 250) return 2;
    if (reml_verify_ffi_i16(-32000) != -1042) return 3;
    if (reml_verify_ffi_u16(64000) != 65042) return 4;
    if (!reml_verify_ffi_bool(false) || reml_verify_ffi_bool(true)) return 5;
    reml_verify_ffi_reset();
    reml_verify_ffi_note(-125, 240, -32000, 64000, true, -19, 219, -31003, 65042, false, -100);
    return reml_verify_ffi_count() == 1 ? 42 : 6;
}
#endif
