#include <stdarg.h>
#include <stdint.h>
#include <string.h>

int32_t validate_variadic(int32_t kind, ...) {
    if (kind == 0) { return 13; }
    va_list arguments;
    va_start(arguments, kind);
    const int narrow_signed = va_arg(arguments, int);
    const double floating = va_arg(arguments, double);
    const int narrow_unsigned = va_arg(arguments, int);
    const char *text = va_arg(arguments, const char *);
    const int boolean = va_arg(arguments, int);
    const uint64_t wide = va_arg(arguments, uint64_t);
    va_end(arguments);
    if (kind == 1 && narrow_signed == -9 && floating == 0.25 && narrow_unsigned == 65535
        && strcmp(text, "C ABI") == 0 && boolean == 1 && wide == UINT64_C(0x100000000)) {
        return 42;
    }
    return 0;
}

int32_t validate_fixed(int8_t count, float fraction, uint16_t mask, const char *text,
                       _Bool enabled, uint64_t wide) {
    return validate_variadic(1, count, fraction, mask, text, enabled, wide);
}
