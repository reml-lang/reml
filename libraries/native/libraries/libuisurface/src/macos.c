#include <uisurface/macos.h>
#include <libcocoa/raster_view.h>
#include "internal.h"

#include <stdlib.h>

typedef struct {
    uisurface *surface;
    libcocoa_ref view;
    uisurface_macos_options options;
    uisurface_macos_stats stats;
    bool geometry_known, drawable;
} mac_surface;

static libcocoa_drawing_rect bounds(uisurface_pixels rect, double scale)
{
    return (libcocoa_drawing_rect){rect.x / scale, rect.y / scale, rect.width / scale, rect.height / scale};
}

static void invalidate(void *opaque, uisurface_pixels pixels)
{
    mac_surface *mac = opaque;
    libcocoa_raster_view_invalidate(mac->view, bounds(pixels, mac->surface->metrics.scale));
}

static void detach(void *opaque)
{
    mac_surface *mac = opaque;
    libcocoa_raster_view_detach(mac->view);
    libcocoa_release(mac->view);
    free(mac);
}

static const uisurface_backend backend = {invalidate, detach};

static void geometry(void *opaque, double width, double height, double scale)
{
    mac_surface *mac = opaque;
    const uisurface_metrics previous = mac->surface->metrics;
    if (mac->geometry_known && mac->drawable && previous.width == width &&
        previous.height == height && previous.scale == scale) return;
    mac->geometry_known = true;
    const uisurface_result result = uisurface_resize(mac->surface, width, height, scale);
    mac->drawable = result == UISURFACE_OK;
    if (mac->options.redraw) mac->options.redraw(mac->options.context, mac->surface, result);
}

static void draw(void *opaque, libcocoa_drawing_ref drawing, libcocoa_drawing_rect dirty)
{
    mac_surface *mac = opaque;
    uisurface_image image;
    uisurface_pixels pixels;
    const uisurface_rect logical = {dirty.x, dirty.y, dirty.width, dirty.height};
    if (!mac->drawable || !uisurface_get_image(mac->surface, &image) ||
        uisurface_project(mac->surface, logical, &pixels) != UISURFACE_OK ||
        pixels.width == 0 || pixels.height == 0) return;

    const uint8_t *bytes = image.rgba + pixels.y * image.stride + (size_t)pixels.x * 4;
    if (libcocoa_drawing_rgba8(drawing, bounds(pixels, mac->surface->metrics.scale),
                               bytes, image.stride, pixels.width, pixels.height)) {
        if (mac->stats.presentations < UINT64_MAX) ++mac->stats.presentations;
        mac->stats.last_presented = pixels;
    }
}

uisurface_result uisurface_macos_attach(uisurface *surface, void *parent, const uisurface_macos_options *options)
{
    if (!surface || !parent || !libcocoa_is_main_thread()) return UISURFACE_INVALID_ARGUMENT;
    if (surface->backend) return UISURFACE_BUSY;
    mac_surface *mac = calloc(1, sizeof(*mac));
    if (!mac) return UISURFACE_OUT_OF_MEMORY;
    if (options) mac->options = *options;
    mac->surface = surface;
    static const libcocoa_raster_callbacks callbacks = {geometry, draw};
    mac->view = libcocoa_raster_view_create(mac->options.background_rgb, &callbacks, mac);
    if (!mac->view) {
        free(mac);
        return UISURFACE_OUT_OF_MEMORY;
    }
    surface->backend = &backend;
    surface->backend_context = mac;
    if (libcocoa_raster_view_attach(mac->view, parent)) return UISURFACE_OK;
    uisurface_detach(surface);
    return UISURFACE_INVALID_ARGUMENT;
}

bool uisurface_macos_get_stats(const uisurface *surface, uisurface_macos_stats *out)
{
    if (!surface || !out || surface->backend != &backend) return false;
    const mac_surface *mac = surface->backend_context;
    *out = mac->stats;
    return true;
}
