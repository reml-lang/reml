#ifndef REML_VERIFY_C_STRUCTS_H
#define REML_VERIFY_C_STRUCTS_H

#include <stdint.h>

struct Reading {
    uint8_t z;
    uint32_t value;
    uint8_t a;
};

struct Packet {
    uint16_t tag;
    struct Reading samples[2];
};

int64_t reml_verify_struct_read(const struct Reading *reading, const struct Packet *packet);

#endif
