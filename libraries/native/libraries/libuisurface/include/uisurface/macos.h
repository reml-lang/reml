#ifndef UISURFACE_MACOS_H
#define UISURFACE_MACOS_H

#include "uisurface.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    uint32_t background_rgb;
    void (*redraw)(void *context, uisurface *surface, uisurface_result geometry_result);
    void *context;
} uisurface_macos_options;

typedef struct {
    uint64_t presentations;
    uisurface_pixels last_presented;
} uisurface_macos_stats;

/* parent is a borrowed NSView. All attached-surface operations run on the UI
 * thread. The child fills the parent, preserves its input, and owns no window.
 * Detach before destroying the host. redraw may supply pixels synchronously.
 * It must leave the attachment and metrics in place until it returns. */
uisurface_result uisurface_macos_attach(uisurface *surface, void *parent, const uisurface_macos_options *options);
bool uisurface_macos_get_stats(const uisurface *surface, uisurface_macos_stats *out);

#ifdef __cplusplus
}
#endif
#endif
