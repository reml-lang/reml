#include <stdint.h>

struct Reading {
    uint8_t kind;
    uint32_t value;
};

static uint32_t reading_calls;
static uint8_t kind_calls;

uint8_t next_reading_kind(void) {
    return ++kind_calls;
}

uint32_t reading_value(const struct Reading *reading) {
    ++reading_calls;
    return reading->kind == 1 ? reading->value : 0;
}

uint32_t reading_count(void) {
    return reading_calls;
}
