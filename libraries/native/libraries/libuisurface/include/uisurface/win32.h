#ifndef UISURFACE_WIN32_H
#define UISURFACE_WIN32_H

#include "uisurface.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    uint32_t background_rgb;
    void (*redraw)(void *context, uisurface *surface, uisurface_result geometry_result);
    void *context;
    /* Optional text or markers in device pixels. The HDC is borrowed for
       this call and clipped to the part of the window being drawn. */
    void (*draw_overlay)(void *context, void *device_context);
} uisurface_win32_options;

/* The borrowed HWND is dedicated to surface drawing and keeps its window
 * procedure for input and lifetime. Call on its owning thread. The host
 * app controls process DPI awareness. Calling detach or destroying the
 * HWND stops callbacks. The HWND can be reused after an explicit detach.
 * redraw may supply pixels synchronously. Both callbacks must return
 * before detaching the surface. */
uisurface_result uisurface_win32_attach(uisurface *surface, void *window, const uisurface_win32_options *options);

#ifdef __cplusplus
}
#endif
#endif
