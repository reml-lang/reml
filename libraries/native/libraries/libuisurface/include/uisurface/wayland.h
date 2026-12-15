#ifndef UISURFACE_WAYLAND_H
#define UISURFACE_WAYLAND_H

#include <uisurface/uisurface.h>

#ifdef __cplusplus
extern "C" {
#endif

struct wl_shm;
struct wl_surface;

/* Borrows a Shm object and a surface supporting buffer-coordinate damage.
 * All calls and wl_buffer release events use the same event-loop thread.
 * The host owns the role, configure acknowledgement, scale/viewport, and
 * frame scheduling. Detach before destroying the Wayland proxies. */
uisurface_result uisurface_wayland_attach(uisurface *surface, struct wl_shm *shm, struct wl_surface *window);

/* Commits pending damage from the retained image. A busy result means the
 * host should retry after dispatching Wayland events. No image is a stale
 * result. An idle call with a valid image does not submit a frame. */
uisurface_result uisurface_wayland_present(uisurface *surface);

#ifdef __cplusplus
}
#endif
#endif
