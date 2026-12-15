#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

union Number { int32_t integer; float fraction; };
struct TaggedNumber { uint32_t tag; union Number value; };
_Static_assert(sizeof(union Number) == 4 && _Alignof(union Number) == 4, "union layout");
_Static_assert(offsetof(struct TaggedNumber, value) == 4 && sizeof(struct TaggedNumber) == 8,
               "tagged union layout");

struct TaggedNumber *make_number(uint32_t tag) {
    struct TaggedNumber *number = malloc(sizeof *number);
    if (number != NULL) {
        number->tag = tag;
        if (tag == 1) { number->value.integer = -21; }
        if (tag == 2) { number->value.fraction = 10.5f; }
    }
    return number;
}

int32_t number_integer(const struct TaggedNumber *number) {
    return number->tag == 1 ? number->value.integer : INT32_MIN;
}

float number_fraction(const struct TaggedNumber *number) {
    return number->tag == 2 ? number->value.fraction : -1.0f;
}

struct BitSettings {
    unsigned int level : 3;
    signed int delta : 4;
    unsigned int : 0;
    unsigned int neighbor : 5;
};

struct BitSettings *make_settings(void) {
    struct BitSettings *settings = calloc(1, sizeof *settings);
    if (settings != NULL) { settings->neighbor = 19; }
    return settings;
}

uint32_t settings_level(const struct BitSettings *settings) { return settings->level; }
int32_t settings_delta(const struct BitSettings *settings) { return settings->delta; }
uint32_t settings_neighbor(const struct BitSettings *settings) { return settings->neighbor; }

_Bool set_settings_level(struct BitSettings *settings, uint32_t level) {
    if (level > 7) { return 0; }
    settings->level = level;
    return 1;
}

_Bool set_settings_delta(struct BitSettings *settings, int32_t delta) {
    if (delta < -8 || delta > 7) { return 0; }
    settings->delta = delta;
    return 1;
}

struct PacketHeader {
    size_t capacity;
    uint8_t length;
    uint8_t payload[];
};
struct Packet { size_t allocated; struct PacketHeader *header; };
_Static_assert(offsetof(struct PacketHeader, payload) == 9, "payload offset");
_Static_assert(sizeof(struct PacketHeader) == 16, "header size including trailing padding");

struct Packet *make_packet(uint8_t length, _Bool malformed) {
    struct Packet *packet = malloc(sizeof *packet);
    if (packet == NULL) { return NULL; }
    const size_t base = offsetof(struct PacketHeader, payload);
    packet->allocated = sizeof(struct PacketHeader) + length;
    packet->header = malloc(packet->allocated);
    if (packet->header == NULL) { free(packet); return NULL; }
    packet->header->capacity = length;
    packet->header->length = malformed ? 255 : length;
    memset((unsigned char *)packet->header + base, 42, length);
    return packet;
}

void release_packet(void *value) {
    struct Packet *packet = value;
    free(packet->header);
    free(packet);
}

size_t copy_packet(const struct Packet *packet, uint8_t *destination, size_t capacity) {
    puts("C packet entered");
    const size_t base = offsetof(struct PacketHeader, payload);
    const size_t length = packet->header->length;
    if (packet->allocated < sizeof(struct PacketHeader) || length > packet->allocated - base
        || length > packet->header->capacity || length > capacity) {
        return SIZE_MAX;
    }
    if (length != 0) { memcpy(destination, (const unsigned char *)packet->header + base, length); }
    return length;
}
