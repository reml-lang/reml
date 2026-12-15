#include "internal.h"

#include <math.h>
#include <stdlib.h>
#include <string.h>

static uint32_t maximum(uint32_t a, uint32_t b) { return a > b ? a : b; }
static uint32_t minimum(uint32_t a, uint32_t b) { return a < b ? a : b; }

static uisurface_pixels whole(const uisurface *surface)
{
    return (uisurface_pixels){0, 0, surface->metrics.pixel_width, surface->metrics.pixel_height};
}

static void invalidate(uisurface *surface, uisurface_pixels rect)
{
    if (rect.width == 0 || rect.height == 0) return;
    uisurface_pixels *damage = &surface->damage;
    if (damage->width && damage->height) {
        const uint32_t right = maximum(damage->x + damage->width, rect.x + rect.width);
        const uint32_t bottom = maximum(damage->y + damage->height, rect.y + rect.height);
        damage->x = minimum(damage->x, rect.x);
        damage->y = minimum(damage->y, rect.y);
        damage->width = right - damage->x;
        damage->height = bottom - damage->y;
    } else {
        *damage = rect;
    }
    if (surface->backend) surface->backend->invalidate(surface->backend_context, rect);
}

uisurface *uisurface_create(void)
{
    uisurface *surface = calloc(1, sizeof(*surface));
    if (surface) surface->metrics.scale = 1;
    return surface;
}

void uisurface_detach(uisurface *surface)
{
    if (!surface || !surface->backend) return;
    const uisurface_backend *backend = surface->backend;
    void *context = surface->backend_context;
    surface->backend = NULL;
    surface->backend_context = NULL;
    backend->detach(context);
}

void uisurface_destroy(uisurface *surface)
{
    if (!surface) return;
    uisurface_detach(surface);
    free(surface->data);
    free(surface);
}

uisurface_result uisurface_resize(uisurface *surface, double width, double height, double scale)
{
    if (!surface || !isfinite(width) || !isfinite(height) || !isfinite(scale) ||
        width < 0 || height < 0 || scale <= 0) return UISURFACE_INVALID_ARGUMENT;

    const uisurface_metrics old = surface->metrics;
    if (width == old.width && height == old.height && scale == old.scale) return UISURFACE_OK;
    const double columns = ceil(width * scale), rows = ceil(height * scale);
    if (columns > UINT32_MAX || rows > UINT32_MAX || old.generation == UINT64_MAX)
        return UISURFACE_OVERFLOW;
    const size_t column_count = (size_t)columns;
    if (column_count > SIZE_MAX / 4) return UISURFACE_OVERFLOW;
    const size_t stride = column_count * 4;
    if (stride && rows > SIZE_MAX / stride) return UISURFACE_OVERFLOW;
    const size_t size = stride * (size_t)rows;
    uint8_t *data = size ? calloc(1, size) : NULL;
    if (size && !data) return UISURFACE_OUT_OF_MEMORY;

    free(surface->data);
    surface->data = data;
    surface->stride = stride;
    surface->size = size;
    surface->valid = false;
    surface->damage = (uisurface_pixels){0};
    surface->metrics = (uisurface_metrics){width, height, scale, (uint32_t)columns, (uint32_t)rows,
                                            old.generation + 1};
    invalidate(surface, whole(surface));
    return UISURFACE_OK;
}

uisurface_metrics uisurface_get_metrics(const uisurface *surface)
{
    return surface ? surface->metrics : (uisurface_metrics){0};
}

uisurface_result uisurface_project(const uisurface *surface, uisurface_rect rect, uisurface_pixels *out)
{
    if (!surface || !out || !isfinite(rect.x) || !isfinite(rect.y) ||
        !isfinite(rect.width) || !isfinite(rect.height) || rect.width < 0 || rect.height < 0)
        return UISURFACE_INVALID_ARGUMENT;
    const uisurface_metrics m = surface->metrics;
    const double left = fmax(0, rect.x), top = fmax(0, rect.y);
    const double right = fmin(m.width, rect.x + rect.width), bottom = fmin(m.height, rect.y + rect.height);
    if (right <= left || bottom <= top) {
        *out = (uisurface_pixels){0};
        return UISURFACE_OK;
    }
    const uint32_t x = (uint32_t)floor(left * m.scale), y = (uint32_t)floor(top * m.scale);
    *out = (uisurface_pixels){x, y, (uint32_t)ceil(right * m.scale) - x, (uint32_t)ceil(bottom * m.scale) - y};
    return UISURFACE_OK;
}

uisurface_result uisurface_update(uisurface *surface, uint64_t generation, const uisurface_rect *logical,
                                  const void *rgba, size_t stride, size_t size)
{
    if (!surface) return UISURFACE_INVALID_ARGUMENT;
    if (generation != surface->metrics.generation) return UISURFACE_STALE;
    uisurface_pixels area = whole(surface);
    if (logical) {
        const uisurface_result result = uisurface_project(surface, *logical, &area);
        if (result != UISURFACE_OK) return result;
    }
    if (area.width == 0 || area.height == 0) return UISURFACE_OK;
    const size_t row_bytes = (size_t)area.width * 4;
    const size_t remaining = area.height - 1;
    if (!rgba || stride < row_bytes) return UISURFACE_INVALID_ARGUMENT;
    if (remaining && stride > (SIZE_MAX - row_bytes) / remaining) return UISURFACE_OVERFLOW;
    if (size < remaining * stride + row_bytes) return UISURFACE_INVALID_ARGUMENT;

    const uint8_t *source = rgba;
    for (uint32_t row = 0; row < area.height; ++row) {
        uint8_t *target = surface->data + ((size_t)area.y + row) * surface->stride + (size_t)area.x * 4;
        memcpy(target, source + (size_t)row * stride, row_bytes);
    }
    surface->valid = true;
    invalidate(surface, area);
    return UISURFACE_OK;
}

bool uisurface_get_image(const uisurface *surface, uisurface_image *out)
{
    if (!surface || !out || !surface->valid) return false;
    *out = (uisurface_image){surface->data, surface->stride, surface->size};
    return true;
}

void uisurface_repaint(uisurface *surface)
{
    if (surface) invalidate(surface, whole(surface));
}

bool uisurface_take_damage(uisurface *surface, uisurface_pixels *out)
{
    if (!surface || !out || !surface->damage.width || !surface->damage.height) return false;
    *out = surface->damage;
    surface->damage = (uisurface_pixels){0};
    return true;
}
