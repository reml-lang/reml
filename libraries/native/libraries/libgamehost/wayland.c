#include "gamehost.h"
#include <wayland-client.h>
#include <stdlib.h>

struct gh_frame {
    struct wl_callback *callback;
    gh_notify notify;
    void *data;
};

void gh_wayland_cancel(gh_frame *frame)
{
    if (!frame) return;
    wl_callback_destroy(frame->callback);
    free(frame);
}

static void done(void *data, struct wl_callback *callback, uint32_t time)
{
    (void)callback;
    (void)time;
    gh_frame *frame = data;
    gh_notify notify = frame->notify;
    void *user = frame->data;
    gh_wayland_cancel(frame);
    notify(user);
}

gh_frame *gh_wayland_request(struct wl_surface *surface, gh_notify notify, void *data)
{
    static const struct wl_callback_listener listener = { .done = done };
    if (!surface || !notify) return NULL;
    gh_frame *frame = calloc(1, sizeof(*frame));
    if (!frame) return NULL;
    frame->notify = notify;
    frame->data = data;
    frame->callback = wl_surface_frame(surface);
    if (!frame->callback) {
        free(frame);
        return NULL;
    }
    if (wl_callback_add_listener(frame->callback, &listener, frame) != 0) {
        gh_wayland_cancel(frame);
        return NULL;
    }
    return frame;
}
