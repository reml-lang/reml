#include <stddef.h>
#include <stdint.h>

int64_t native_sum(int64_t left, int64_t right) {
    return left + right;
}

/* The generic native entry wrapper references these runtime ABI hooks. */
void reml_effect_stack_set_stack_base(void *base) {
    (void)base;
}

void *reml_box_i64(int64_t value) {
    (void)value;
    return NULL;
}
