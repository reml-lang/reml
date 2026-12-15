#ifndef UISURFACE_UISURFACE_H
#define UISURFACE_UISURFACE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct uisurface uisurface;

typedef enum {
    UISURFACE_OK,
    UISURFACE_INVALID_ARGUMENT,
    UISURFACE_OVERFLOW,
    UISURFACE_OUT_OF_MEMORY,
    UISURFACE_STALE,
    UISURFACE_BUSY
} uisurface_result;

typedef struct { double x, y, width, height; } uisurface_rect;
typedef struct { uint32_t x, y, width, height; } uisurface_pixels;
typedef struct {
    double width, height, scale;
    uint32_t pixel_width, pixel_height;
    uint64_t generation;
} uisurface_metrics;

typedef struct {
    const uint8_t *rgba;
    size_t stride;
    size_t size;
} uisurface_image;

/* Serialize every call for a surface. Native surfaces are UI-thread confined.
 * New surfaces have zero extent until configured. Destroy disconnects the host. */
uisurface *uisurface_create(void);
void uisurface_destroy(uisurface *surface);
uisurface_result uisurface_resize(uisurface *surface, double width, double height, double scale);
uisurface_metrics uisurface_get_metrics(const uisurface *surface);
uisurface_result uisurface_project(const uisurface *surface, uisurface_rect logical, uisurface_pixels *out);

/* Top-down sRGB premultiplied RGBA8. Pixels start at the top left of the
 * clipped rectangle returned by project. NULL logical means the entire image.
 * Rows may have padding. The final row only needs its pixel bytes. An empty
 * projected area is a no-op. A changed generation rejects prior renders.
 * Input must not overlap the borrowed image owned by the surface. */
uisurface_result uisurface_update(uisurface *surface, uint64_t generation, const uisurface_rect *logical,
                                  const void *rgba, size_t stride, size_t size);

/* The first update after resize exposes the updated pixels over transparent
 * black. Returned bytes are borrowed until resize, update, or destroy. */
bool uisurface_get_image(const uisurface *surface, uisurface_image *out);
void uisurface_repaint(uisurface *surface);
/* Returns and clears the bounding rectangle of accumulated invalidations. */
bool uisurface_take_damage(uisurface *surface, uisurface_pixels *out);
void uisurface_detach(uisurface *surface);

#ifdef __cplusplus
}
#endif
#endif
