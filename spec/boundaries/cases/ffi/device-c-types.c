#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef uint32_t DeviceId;
typedef uint32_t OpenFlags;

struct Device {
    DeviceId id;
    bool active;
    OpenFlags flags;
    size_t capacity;
};

_Static_assert(sizeof(bool) == 1 && _Alignof(bool) == 1, "C bool representation");
_Static_assert(sizeof(struct Device) == 24 && _Alignof(struct Device) == 8, "C struct layout");
_Static_assert(offsetof(struct Device, active) == 4, "bool offset");
_Static_assert(offsetof(struct Device, flags) == 8, "flags offset");
_Static_assert(offsetof(struct Device, capacity) == 16, "size_t offset");

uint32_t read_device_id(DeviceId id) {
    return id;
}

uint32_t read_open_flags(OpenFlags flags) {
    return flags;
}

struct Device update_device(struct Device device) {
    if (device.active && device.flags == UINT32_C(0x80000001) && device.capacity == 32) {
        device.id += 1;
    }
    device.flags |= 2;
    device.active = false;
    return device;
}

enum DeviceMode {
    DEVICE_DISABLED = -1,
    DEVICE_AUTOMATIC = 2
};

_Static_assert(__builtin_types_compatible_p(enum DeviceMode, int), "signed C enum");

enum DeviceMode round_trip_mode(enum DeviceMode mode) {
    return mode;
}

int64_t raw_device_mode(enum DeviceMode mode) {
    return mode;
}
