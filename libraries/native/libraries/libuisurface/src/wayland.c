#define _GNU_SOURCE
#include <uisurface/wayland.h>
#include "internal.h"

#include <limits.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <unistd.h>
#include <wayland-client.h>

typedef struct {
    struct wl_buffer *buffer;
    uint8_t *data;
    size_t stride, size;
    uint64_t generation;
    uisurface_pixels stale;
    bool busy;
} wayland_buffer;

typedef struct {
    const uisurface *surface;
    struct wl_shm *shm;
    struct wl_surface *window;
    wayland_buffer buffers[2];
    uisurface_pixels pending;
    uint64_t generation;
} wayland_surface;

static uint32_t minimum(uint32_t a, uint32_t b) { return a < b ? a : b; }
static uint32_t maximum(uint32_t a, uint32_t b) { return a > b ? a : b; }

static uisurface_pixels unite(uisurface_pixels a, uisurface_pixels b)
{
    if (!a.width || !a.height) return b;
    const uint32_t left = minimum(a.x, b.x), top = minimum(a.y, b.y);
    const uint32_t right = maximum(a.x + a.width, b.x + b.width);
    const uint32_t bottom = maximum(a.y + a.height, b.y + b.height);
    return (uisurface_pixels){left, top, right - left, bottom - top};
}

static void invalidate(void *opaque, uisurface_pixels pixels)
{
    wayland_surface *wayland = opaque;
    if (wayland->generation != wayland->surface->metrics.generation) {
        wayland->generation = wayland->surface->metrics.generation;
        wayland->pending = (uisurface_pixels){0};
    }
    wayland->pending = unite(wayland->pending, pixels);
    for (size_t i = 0; i < sizeof(wayland->buffers) / sizeof(*wayland->buffers); ++i)
        wayland->buffers[i].stale = unite(wayland->buffers[i].stale, pixels);
}

static void release(void *opaque, struct wl_buffer *buffer)
{
    (void)buffer;
    wayland_buffer *slot = opaque;
    slot->busy = false;
}

static void discard(wayland_buffer *slot)
{
    if (slot->buffer) wl_buffer_destroy(slot->buffer);
    if (slot->data) munmap(slot->data, slot->size);
    *slot = (wayland_buffer){0};
}

static void detach(void *opaque)
{
    wayland_surface *wayland = opaque;
    for (size_t i = 0; i < sizeof(wayland->buffers) / sizeof(*wayland->buffers); ++i)
        discard(&wayland->buffers[i]);
    free(wayland);
}

static const uisurface_backend backend = {invalidate, detach};

static uisurface_result prepare(wayland_buffer *slot, struct wl_shm *shm, uisurface_metrics metrics)
{
    if (slot->buffer && slot->generation == metrics.generation) return UISURFACE_OK;
    if (metrics.pixel_width > INT32_MAX / 4 || !metrics.pixel_width || !metrics.pixel_height)
        return UISURFACE_OVERFLOW;
    const int32_t stride = (int32_t)(metrics.pixel_width * 4);
    if (metrics.pixel_height > (uint32_t)(INT32_MAX / stride)) return UISURFACE_OVERFLOW;
    const int32_t size = stride * (int32_t)metrics.pixel_height;
    discard(slot);

    const int fd = memfd_create("uisurface-frame", MFD_CLOEXEC);
    if (fd < 0) return UISURFACE_OUT_OF_MEMORY;
    if (ftruncate(fd, size) != 0) {
        close(fd);
        return UISURFACE_OUT_OF_MEMORY;
    }
    uint8_t *data = mmap(NULL, (size_t)size, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    if (data == MAP_FAILED) {
        close(fd);
        return UISURFACE_OUT_OF_MEMORY;
    }
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, size);
    close(fd);
    struct wl_buffer *buffer = NULL;
    if (pool) {
        buffer = wl_shm_pool_create_buffer(pool, 0, (int32_t)metrics.pixel_width, (int32_t)metrics.pixel_height,
                                          stride, WL_SHM_FORMAT_ARGB8888);
        wl_shm_pool_destroy(pool);
    }
    if (!buffer) {
        munmap(data, (size_t)size);
        return UISURFACE_OUT_OF_MEMORY;
    }
    *slot = (wayland_buffer){.buffer = buffer, .data = data, .stride = (size_t)stride, .size = (size_t)size,
        .generation = metrics.generation, .stale = {0, 0, metrics.pixel_width, metrics.pixel_height}};
    static const struct wl_buffer_listener listener = {release};
    if (wl_buffer_add_listener(buffer, &listener, slot) != 0) {
        discard(slot);
        return UISURFACE_INVALID_ARGUMENT;
    }
    return UISURFACE_OK;
}

static void copy_pixels(wayland_buffer *slot, const uisurface_image *image)
{
    const uisurface_pixels area = slot->stale;
    for (uint32_t y = area.y; y < area.y + area.height; ++y) {
        const uint8_t *src = image->rgba + (size_t)y * image->stride + (size_t)area.x * 4;
        uint8_t *dst = slot->data + (size_t)y * slot->stride + (size_t)area.x * 4;
        for (uint32_t x = 0; x < area.width; ++x, src += 4, dst += 4) {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = src[3];
        }
    }
    slot->stale = (uisurface_pixels){0};
}

uisurface_result uisurface_wayland_attach(uisurface *surface, struct wl_shm *shm, struct wl_surface *window)
{
    if (!surface || !shm || !window || wl_surface_get_version(window) < WL_SURFACE_DAMAGE_BUFFER_SINCE_VERSION)
        return UISURFACE_INVALID_ARGUMENT;
    if (surface->backend) return UISURFACE_BUSY;
    wayland_surface *wayland = calloc(1, sizeof(*wayland));
    if (!wayland) return UISURFACE_OUT_OF_MEMORY;
    wayland->surface = surface;
    wayland->shm = shm;
    wayland->window = window;
    wayland->generation = surface->metrics.generation;
    wayland->pending = (uisurface_pixels){0, 0, surface->metrics.pixel_width, surface->metrics.pixel_height};
    surface->backend = &backend;
    surface->backend_context = wayland;
    return UISURFACE_OK;
}

uisurface_result uisurface_wayland_present(uisurface *surface)
{
    if (!surface || surface->backend != &backend) return UISURFACE_INVALID_ARGUMENT;
    uisurface_image image;
    if (!uisurface_get_image(surface, &image)) return UISURFACE_STALE;
    wayland_surface *wayland = surface->backend_context;
    const uisurface_pixels pending = wayland->pending;
    if (!pending.width || !pending.height) return UISURFACE_OK;
    wayland_buffer *slot = NULL;
    for (size_t i = 0; i < sizeof(wayland->buffers) / sizeof(*wayland->buffers); ++i) {
        wayland_buffer *candidate = &wayland->buffers[i];
        if (candidate->busy) continue;
        slot = candidate;
        if (slot->buffer && slot->generation == surface->metrics.generation) break;
    }
    if (!slot) return UISURFACE_BUSY;
    const uisurface_result result = prepare(slot, wayland->shm, surface->metrics);
    if (result != UISURFACE_OK) return result;
    copy_pixels(slot, &image);
    slot->busy = true;
    wl_surface_attach(wayland->window, slot->buffer, 0, 0);
    wl_surface_damage_buffer(wayland->window, (int32_t)pending.x, (int32_t)pending.y,
                             (int32_t)pending.width, (int32_t)pending.height);
    wl_surface_commit(wayland->window);
    wayland->pending = (uisurface_pixels){0};
    return UISURFACE_OK;
}
