#ifndef UISURFACE_INTERNAL_H
#define UISURFACE_INTERNAL_H

#include <uisurface/uisurface.h>

typedef struct {
    void (*invalidate)(void *context, uisurface_pixels pixels);
    void (*detach)(void *context);
} uisurface_backend;

struct uisurface {
    uisurface_metrics metrics;
    uint8_t *data;
    size_t stride, size;
    bool valid;
    uisurface_pixels damage;
    const uisurface_backend *backend;
    void *backend_context;
};

#endif
