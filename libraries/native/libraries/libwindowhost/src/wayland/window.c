#define _POSIX_C_SOURCE 200809L
#include "platform.h"
#include "xdg-shell.h"
#include <windowhost/wayland.h>
#include <errno.h>
#include <limits.h>
#include <math.h>
#include <poll.h>
#include <pthread.h>
#include <stdlib.h>
#include <string.h>
#include <sys/eventfd.h>
#include <unistd.h>
#include <wayland-client.h>

typedef struct display_output {
    struct wl_output *output;
    uint32_t name;
    int scale;
    struct display_output *next;
} display_output;

typedef struct way_window {
    wh_window *model;
    struct wl_surface *surface;
    struct xdg_surface *role;
    struct xdg_toplevel *top;
    wh_metrics metrics;
    int32_t pending_width, pending_height;
    bool shown, ready, focused;
    bool fullscreen, pending_fullscreen;
    double restore_width, restore_height;
    struct way_window *next;
    struct entered *outputs;
} way_window;

typedef struct entered {
    display_output *output;
    struct entered *next;
} entered;

static struct {
    pthread_t thread;
    struct wl_display *display;
    struct wl_registry *registry;
    struct wl_compositor *compositor;
    struct wl_shm *shm;
    struct xdg_wm_base *shell;
    int wake;
    bool dispatching;
    way_window *windows;
    display_output *outputs;
} host = {.wake = -1};

static void resize(way_window *w, double width, double height)
{
    int scale = 1;
    for (entered *p = w->outputs; p; p = p->next)
        if (p->output->scale > scale) scale = p->output->scale;
    if (width*scale > INT_MAX || height*scale > INT_MAX) return;
    if (w->metrics.scale != scale) wl_surface_set_buffer_scale(w->surface, scale);
    w->metrics = (wh_metrics){width, height, (uint32_t)ceil(width*scale), (uint32_t)ceil(height*scale), scale};
    wh_native_metrics_changed(w->model);
}

static void leave(void *data, struct wl_surface *surface, struct wl_output *output)
{
    (void)surface;
    way_window *w = data;
    for (entered **p = &w->outputs; *p; p = &(*p)->next) {
        if ((*p)->output->output != output) continue;
        entered *old = *p;
        *p = old->next;
        free(old);
        resize(w, w->metrics.width, w->metrics.height);
        return;
    }
}
static void enter(void *data, struct wl_surface *surface, struct wl_output *output)
{
    (void)surface;
    way_window *w = data;
    for (display_output *d = host.outputs; d; d = d->next) {
        if (d->output != output) continue;
        entered *item = malloc(sizeof(*item));
        if (!item) return;
        *item = (entered){d,w->outputs};
        w->outputs = item;
        resize(w,w->metrics.width,w->metrics.height);
        return;
    }
}
static const struct wl_surface_listener surfaces = {.enter = enter, .leave = leave};

static void configure(void *data, struct xdg_surface *role, uint32_t serial)
{
    way_window *w = data;
    xdg_surface_ack_configure(role,serial);
    if (!w->shown) return;
    w->ready = true;
    if (!w->fullscreen && w->pending_fullscreen) {
        w->restore_width = w->metrics.width;
        w->restore_height = w->metrics.height;
    }
    /* 解除時にコンポジターが寸法を指定しない場合は元の窓の寸法を使う。 */
    bool restore = w->fullscreen && !w->pending_fullscreen;
    w->fullscreen = w->pending_fullscreen;
    double width = restore ? w->restore_width : w->metrics.width;
    double height = restore ? w->restore_height : w->metrics.height;
    resize(w,w->pending_width > 0 ? w->pending_width : width,
             w->pending_height > 0 ? w->pending_height : height);
    w->pending_width = w->pending_height = 0;
    wh_native_focus_changed(w->model,w->focused);
}
static const struct xdg_surface_listener roles = {.configure = configure};

static void size_changed(void *data, struct xdg_toplevel *top, int32_t width, int32_t height, struct wl_array *states)
{
    (void)top;
    way_window *w = data;
    w->pending_width = width;
    w->pending_height = height;
    w->focused = false;
    w->pending_fullscreen = false;
    uint32_t *state;
    wl_array_for_each(state,states) {
        if (*state == XDG_TOPLEVEL_STATE_ACTIVATED) w->focused = true;
        if (*state == XDG_TOPLEVEL_STATE_FULLSCREEN) w->pending_fullscreen = true;
    }
}
static void close_requested(void *data, struct xdg_toplevel *top)
{
    (void)top;
    wh_window_request_close(((way_window *)data)->model,NULL);
}
static const struct xdg_toplevel_listener tops = {.configure = size_changed, .close = close_requested};
static void ping(void *data, struct xdg_wm_base *shell, uint32_t serial)
{
    (void)data;
    xdg_wm_base_pong(shell,serial);
}
static const struct xdg_wm_base_listener shell_listener = {.ping = ping};

static void geometry(void *d, struct wl_output *o, int x, int y, int w, int h, int subpixel,
                     const char *make, const char *model, int transform)
{
    (void)d; (void)o; (void)x; (void)y; (void)w; (void)h; (void)subpixel; (void)make; (void)model; (void)transform;
}
static void mode(void *d, struct wl_output *o, uint32_t flags, int w, int h, int refresh)
{
    (void)d; (void)o; (void)flags; (void)w; (void)h; (void)refresh;
}
static void scale_changed(void *data, struct wl_output *output, int32_t scale)
{
    (void)output;
    if (scale > 0) ((display_output *)data)->scale = scale;
}
static void done(void *data, struct wl_output *output)
{
    (void)data; (void)output;
    for (way_window *w = host.windows; w; w = w->next)
        if (w->surface) resize(w,w->metrics.width,w->metrics.height);
}
static const struct wl_output_listener output_listener = {
    .geometry = geometry, .mode = mode, .scale = scale_changed, .done = done
};

static void found(void *data, struct wl_registry *r, uint32_t name, const char *type, uint32_t version)
{
    (void)data;
    if (!strcmp(type,"wl_compositor") && version >= 4 && !host.compositor)
        host.compositor = wl_registry_bind(r,name,&wl_compositor_interface,4);
    else if (!strcmp(type,"wl_shm") && !host.shm)
        host.shm = wl_registry_bind(r,name,&wl_shm_interface,1);
    else if (!strcmp(type,"xdg_wm_base") && !host.shell) {
        host.shell = wl_registry_bind(r,name,&xdg_wm_base_interface,1);
        if (host.shell) xdg_wm_base_add_listener(host.shell,&shell_listener,NULL);
    } else if (!strcmp(type,"wl_output") && version >= 2) {
        display_output *d = calloc(1,sizeof(*d));
        if (!d) return;
        d->output = wl_registry_bind(r,name,&wl_output_interface,2);
        if (!d->output) { free(d); return; }
        d->name = name;
        d->scale = 1;
        d->next = host.outputs;
        host.outputs = d;
        wl_output_add_listener(d->output,&output_listener,d);
    }
}
static void removed(void *data, struct wl_registry *r, uint32_t name)
{
    (void)data; (void)r;
    for (display_output **p = &host.outputs; *p; p = &(*p)->next) {
        display_output *d = *p;
        if (d->name != name) continue;
        for (way_window *w = host.windows; w; w = w->next) leave(w,w->surface,d->output);
        *p = d->next;
        wl_output_destroy(d->output);
        free(d);
        return;
    }
}
static const struct wl_registry_listener registry_listener = {.global = found, .global_remove = removed};

bool wh_platform_is_ui_thread(void) { return !host.display || pthread_equal(host.thread,pthread_self()); }
bool wh_platform_ready(void) { return host.display != NULL; }
struct wl_display *wh_wayland_display(void) { return wh_platform_is_ui_thread() ? host.display : NULL; }
struct wl_shm *wh_wayland_shm(void) { return wh_platform_is_ui_thread() ? host.shm : NULL; }
struct wl_surface *wh_wayland_surface(const wh_window *window)
{
    const way_window *w = wh_live_native(window);
    return w ? w->surface : NULL;
}
bool wh_wayland_configured(const wh_window *window)
{
    const way_window *w = wh_live_native(window);
    return w && w->ready;
}

wh_result wh_wayland_set_fullscreen(wh_window *window, bool enabled)
{
    void *native;
    wh_result status = wh_native_for_mutation(window,&native);
    if (status != WH_OK) return status;
    way_window *w = native;
    if (!w->shown || !w->ready) return WH_INVALID_STATE;
    if (enabled) xdg_toplevel_set_fullscreen(w->top,NULL);
    else xdg_toplevel_unset_fullscreen(w->top);
    return WH_OK;
}

bool wh_wayland_fullscreen(const wh_window *window)
{
    const way_window *w = wh_live_native(window);
    return w && w->ready && w->fullscreen;
}

wh_result wh_wayland_initialize(void)
{
    if (host.display) return wh_platform_is_ui_thread() ? WH_OK : WH_WRONG_THREAD;
    host.thread = pthread_self();
    host.display = wl_display_connect(NULL);
    if (!host.display) return WH_PLATFORM_ERROR;
    host.wake = eventfd(0,EFD_NONBLOCK | EFD_CLOEXEC);
    host.registry = wl_display_get_registry(host.display);
    if (host.wake < 0 || !host.registry ||
        wl_registry_add_listener(host.registry,&registry_listener,NULL) < 0 ||
        wl_display_roundtrip(host.display) < 0 || !host.compositor || !host.shm || !host.shell) {
        wh_wayland_shutdown();
        return WH_PLATFORM_ERROR;
    }
    return WH_OK;
}

wh_result wh_wayland_shutdown(void)
{
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (host.windows || host.dispatching) return WH_BUSY;
    while (host.outputs) removed(NULL,host.registry,host.outputs->name);
    if (host.shell) xdg_wm_base_destroy(host.shell);
    if (host.shm) wl_shm_destroy(host.shm);
    if (host.compositor) wl_compositor_destroy(host.compositor);
    if (host.registry) wl_registry_destroy(host.registry);
    if (host.display) wl_display_disconnect(host.display);
    if (host.wake >= 0) close(host.wake);
    memset(&host,0,sizeof(host));
    host.wake = -1;
    return WH_OK;
}

wh_result wh_wayland_wake(void)
{
    if (host.wake < 0) return WH_INVALID_STATE;
    uint64_t one = 1;
    ssize_t result;
    do result = write(host.wake,&one,sizeof(one)); while (result < 0 && errno == EINTR);
    return result == sizeof(one) || (result < 0 && errno == EAGAIN) ? WH_OK : WH_PLATFORM_ERROR;
}

static wh_result wait_once(int ms, struct pollfd *fds, wh_wayland_watch *extra, size_t count)
{
    struct wl_display *d = host.display;
    if (wl_display_prepare_read(d) != 0)
        return wl_display_dispatch_pending(d) < 0 ? WH_PLATFORM_ERROR : WH_OK;
    fds[0] = (struct pollfd){wl_display_get_fd(d),POLLIN,0};
    fds[1] = (struct pollfd){host.wake,POLLIN,0};
    for (size_t i=0;i<count;i++) fds[i+2] = (struct pollfd){extra[i].fd,POLLIN,0};
    if (wl_display_flush(d) < 0) {
        if (errno != EAGAIN) { wl_display_cancel_read(d); return WH_PLATFORM_ERROR; }
        fds[0].events |= POLLOUT;
    }
    int n = poll(fds,count+2,ms);
    if (n < 0) {
        int error = errno;
        wl_display_cancel_read(d);
        return error == EINTR ? WH_OK : WH_PLATFORM_ERROR;
    }
    if (fds[0].revents & POLLIN) {
        if (wl_display_read_events(d) < 0) return WH_PLATFORM_ERROR;
    } else wl_display_cancel_read(d);
    if ((fds[0].revents | fds[1].revents) & (POLLERR | POLLHUP | POLLNVAL)) return WH_PLATFORM_ERROR;
    for (size_t i=0;i<count;i++) {
        if (fds[i+2].revents & (POLLERR | POLLHUP | POLLNVAL)) return WH_PLATFORM_ERROR;
        extra[i].readable = (fds[i+2].revents & POLLIN) != 0;
    }
    if (fds[1].revents & POLLIN) {
        uint64_t value;
        ssize_t result;
        do result = read(host.wake,&value,sizeof(value)); while (result < 0 && errno == EINTR);
        if (result != sizeof(value)) return WH_PLATFORM_ERROR;
    }
    return wl_display_dispatch_pending(d) < 0 ? WH_PLATFORM_ERROR : WH_OK;
}
wh_result wh_wayland_dispatch(int ms)
{
    return wh_wayland_dispatch_watching(ms,NULL,0);
}
wh_result wh_wayland_dispatch_watching(int ms, wh_wayland_watch *extra, size_t count)
{
    if (ms < -1 || (count && !extra) || count > SIZE_MAX/sizeof(struct pollfd)-2)
        return WH_INVALID_ARGUMENT;
    if (!host.display) return WH_INVALID_STATE;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (host.dispatching) return WH_BUSY;
    for (size_t i=0;i<count;i++) {
        if (extra[i].fd < 0) return WH_INVALID_ARGUMENT;
        extra[i].readable = false;
    }
    struct pollfd local[10];
    struct pollfd *fds = count <= 8 ? local : malloc((count+2)*sizeof(*fds));
    if (!fds) return WH_OUT_OF_MEMORY;
    host.dispatching = true;
    wh_result result = wait_once(ms,fds,extra,count);
    host.dispatching = false;
    if (fds != local) free(fds);
    return result;
}

void wh_platform_close(void *native)
{
    way_window *w = native;
    while (w->outputs) {
        entered *item = w->outputs;
        w->outputs = item->next;
        free(item);
    }
    if (w->top) xdg_toplevel_destroy(w->top);
    if (w->role) xdg_surface_destroy(w->role);
    if (w->surface) wl_surface_destroy(w->surface);
    w->top = NULL;
    w->role = NULL;
    w->surface = NULL;
    w->ready = false;
}
void wh_platform_destroy(void *native)
{
    way_window *w = native;
    way_window **p = &host.windows;
    while (*p != w) p = &(*p)->next;
    *p = w->next;
    free(w);
}
void *wh_platform_create(wh_window *model, const wh_window_options *options, void *platform_options)
{
    (void)platform_options;
    if (!host.display) return NULL;
    way_window *w = calloc(1,sizeof(*w));
    if (!w) return NULL;
    w->model = model;
    w->surface = wl_compositor_create_surface(host.compositor);
    if (w->surface) w->role = xdg_wm_base_get_xdg_surface(host.shell,w->surface);
    if (w->role) w->top = xdg_surface_get_toplevel(w->role);
    if (!w->top || wl_surface_add_listener(w->surface,&surfaces,w) ||
        xdg_surface_add_listener(w->role,&roles,w) || xdg_toplevel_add_listener(w->top,&tops,w)) {
        wh_platform_close(w);
        free(w);
        return NULL;
    }
    xdg_toplevel_set_title(w->top,options->title);
    if (options->owner) {
        way_window *parent = wh_live_native(options->owner);
        if (parent) xdg_toplevel_set_parent(w->top,parent->top);
    }
    w->metrics = (wh_metrics){options->width,options->height,
        (uint32_t)ceil(options->width),(uint32_t)ceil(options->height),1};
    w->next = host.windows;
    host.windows = w;
    return w;
}
void wh_platform_set_shown(void *native, void *owner, bool shown)
{
    way_window *w = native;
    w->shown = shown;
    if (!shown) {
        w->ready = false;
        wl_surface_attach(w->surface,NULL,0,0);
    } else if (owner) xdg_toplevel_set_parent(w->top,((way_window *)owner)->top);
    wl_surface_commit(w->surface);
}
/* Wayland のフォーカスはコンポジターの configure でのみ確定する。 */
void wh_platform_request_focus(void *native) { (void)native; }
void wh_platform_set_content_size(void *native, double width, double height)
{
    resize(native,width,height);
}
wh_metrics wh_platform_metrics(void *native) { return ((way_window *)native)->metrics; }
