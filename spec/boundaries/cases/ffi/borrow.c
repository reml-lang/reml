#include "borrow.h"

#include <stddef.h>
#include <stdio.h>

_Static_assert(sizeof(struct Reading) == 12, "Reading size");
_Static_assert(_Alignof(struct Reading) == 4, "Reading alignment");
_Static_assert(offsetof(struct Reading, z) == 0, "Reading.z");
_Static_assert(offsetof(struct Reading, value) == 4, "Reading.value");
_Static_assert(offsetof(struct Reading, a) == 8, "Reading.a");
_Static_assert(sizeof(struct Packet) == 28, "Packet size");
_Static_assert(_Alignof(struct Packet) == 4, "Packet alignment");
_Static_assert(offsetof(struct Packet, tag) == 0, "Packet.tag");
_Static_assert(offsetof(struct Packet, samples[0]) == 4, "Packet.samples[0]");
_Static_assert(offsetof(struct Packet, samples[1]) == 16, "Packet.samples[1]");

int64_t reml_verify_struct_read(const struct Reading *reading, const struct Packet *packet) {
    if (reading->z != 9 || reading->value != 1 || reading->a != 2 ||
        packet->tag != 3 ||
        packet->samples[0].z != 9 || packet->samples[0].value != 1 || packet->samples[0].a != 2 ||
        packet->samples[1].z != 9 || packet->samples[1].a != 2) {
        return 17;
    }
    return packet->samples[1].value;
}


int64_t reml_verify_struct_observe(const struct Reading *reading) {
    (void)reading;
    puts("C に到達");
    return 97;
}
