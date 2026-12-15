#ifndef LIBCOCOA_RASTER_VIEW_H
#define LIBCOCOA_RASTER_VIEW_H

#include "drawing.h"
#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    void (*geometry)(void *context, double width, double height, double scale);
    void (*draw)(void *context, libcocoa_drawing_ref drawing, libcocoa_drawing_rect dirty);
} libcocoa_raster_callbacks;

/* Main-thread, top-left logical points. Owned, input-transparent opaque view.
 * The parent retains an attached view. Detach stops callbacks and removes the
 * view permanently. Create a fresh view for the next attachment. */
libcocoa_ref libcocoa_raster_view_create(uint32_t background_rgb, const libcocoa_raster_callbacks *callbacks,
                                        void *context);
bool libcocoa_raster_view_attach(libcocoa_ref view, libcocoa_ref parent);
void libcocoa_raster_view_detach(libcocoa_ref view);
void libcocoa_raster_view_invalidate(libcocoa_ref view, libcocoa_drawing_rect dirty);

#ifdef __cplusplus
}
#endif
#endif
