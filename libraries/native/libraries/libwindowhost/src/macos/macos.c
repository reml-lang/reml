#include "platform.h"

#include <libcocoa/panels.h>
#include <libcocoa/windows.h>
#include <math.h>
#include <stdlib.h>
#include <windowhost/macos.h>

typedef struct {
    libcocoa_ref parent;
    libcocoa_ref child;
} mac_options;

typedef struct {
    wh_window *model;
    libcocoa_ref window;
    libcocoa_ref parent;
    libcocoa_ref delegate;
    libcocoa_ref observers;
    libcocoa_ref parent_observers;
    bool attached;
    bool closing_from_appkit;
} mac_window;

static libcocoa_ref window_for(const mac_window *native)
{
    return native ? native->window : NULL;
}

static bool request_close(void *context)
{
    mac_window *native = context;
    wh_window_request_close(native->model, NULL);
    return false;
}

static void window_event(void *context, libcocoa_window_event event)
{
    mac_window *native = context;
    switch (event) {
        case LIBCOCOA_WINDOW_METRICS:
            wh_native_metrics_changed(native->model);
            break;
        case LIBCOCOA_WINDOW_FOCUS_GAINED:
        case LIBCOCOA_WINDOW_FOCUS_LOST:
            wh_native_focus_changed(native->model, event == LIBCOCOA_WINDOW_FOCUS_GAINED);
            break;
        case LIBCOCOA_WINDOW_MINIMIZED:
        case LIBCOCOA_WINDOW_RESTORED:
            if (!native->attached) {
                wh_native_minimized_changed(native->model, event == LIBCOCOA_WINDOW_MINIMIZED);
            }
            break;
        case LIBCOCOA_WINDOW_WILL_CLOSE:
            if (native->attached) {
                native->closing_from_appkit = true;
                wh_native_closed(native->model);
            }
            break;
    }
}

static void parent_event(void *context, libcocoa_window_event event)
{
    mac_window *native = context;
    switch (event) {
        case LIBCOCOA_WINDOW_MINIMIZED:
        case LIBCOCOA_WINDOW_RESTORED:
            wh_native_parent_minimized_changed(native->model, event == LIBCOCOA_WINDOW_MINIMIZED);
            break;
        case LIBCOCOA_WINDOW_WILL_CLOSE:
            wh_native_closed(native->model);
            break;
        default:
            break;
    }
}

bool wh_platform_is_ui_thread(void) { return libcocoa_is_main_thread(); }
bool wh_platform_ready(void) { return libcocoa_application_ready(); }

static libcocoa_window_kind window_kind(const wh_window_options *options, libcocoa_ref parent)
{
    if (parent) return LIBCOCOA_WINDOW_BORDERLESS_PALETTE;
    return options->owner ? LIBCOCOA_WINDOW_PALETTE : LIBCOCOA_WINDOW_STANDARD;
}

void *wh_platform_create(wh_window *model, const wh_window_options *options, void *platform_options)
{
    const mac_options *mac = platform_options;
    libcocoa_ref parent = mac ? mac->parent : NULL;
    libcocoa_ref child = mac ? mac->child : NULL;
    mac_window *native = calloc(1, sizeof(*native));
    if (!native) return NULL;

    libcocoa_ref pool = libcocoa_pool_create();
    native->model = model;
    native->attached = child != NULL;
    if (child) {
        if (libcocoa_string_from_utf8(options->title)) {
            native->window = libcocoa_retain(child);
        }
    } else {
        native->window = libcocoa_window_create(window_kind(options, parent), options->width,
                                                 options->height, options->title);
    }
    if (native->window && !child) {
        native->delegate = libcocoa_window_delegate(native->window, request_close, window_event, native);
    }
    if (!native->window || (!child && !native->delegate)) {
        wh_platform_destroy(native);
        libcocoa_pool_drain(pool);
        return NULL;
    }
    if (child) {
        native->observers = libcocoa_window_observe(native->window, window_event, native);
    }
    if (parent) {
        native->parent = libcocoa_weak_create(parent);
        native->parent_observers = libcocoa_window_observe(parent, parent_event, native);
    }
    libcocoa_pool_drain(pool);
    return native;
}

void wh_platform_destroy(void *context)
{
    mac_window *native = context;
    libcocoa_release(native->parent);
    libcocoa_release(native->window);
    free(native);
}

void wh_platform_close(void *context)
{
    mac_window *native = context;
    libcocoa_window_unobserve(native->observers);
    libcocoa_window_unobserve(native->parent_observers);
    native->model = NULL;
    if (native->delegate) {
        libcocoa_window_clear_delegate(native->window, native->delegate);
    }
    libcocoa_window_detach(native->window);
    if (!native->closing_from_appkit) libcocoa_window_close(native->window);
}

void wh_platform_set_shown(void *context, void *owner, bool shown)
{
    mac_window *native = context;
    libcocoa_ref parent = owner ? libcocoa_retain(window_for(owner)) : libcocoa_weak_lock(native->parent);
    libcocoa_window_present(native->window, parent, shown);
    libcocoa_release(parent);
}

void wh_platform_request_focus(void *native) { libcocoa_window_focus(window_for(native)); }

void wh_platform_set_content_size(void *native, double width, double height)
{
    libcocoa_window_size(window_for(native), width, height);
}

static uint32_t pixel_extent(double value)
{
    const double rounded = ceil(value);
    if (rounded <= 0) return 0;
    return rounded >= UINT32_MAX ? UINT32_MAX : (uint32_t)rounded;
}

wh_metrics wh_platform_metrics(void *native)
{
    const libcocoa_window_metrics metrics = libcocoa_window_get_metrics(window_for(native));
    return (wh_metrics){metrics.width, metrics.height, pixel_extent(metrics.pixel_width),
                        pixel_extent(metrics.pixel_height), metrics.scale};
}

wh_macos_window_ref wh_macos_window(const wh_window *window) { return window_for(wh_live_native(window)); }

wh_macos_view_ref wh_macos_content_view(const wh_window *window)
{
    return libcocoa_window_content(wh_macos_window(window));
}

wh_result wh_macos_palette_create(wh_context *context, wh_macos_window_ref parent,
                                  const wh_window_options *options, wh_window **out)
{
    if (!parent || !options || options->owner) {
        if (out) *out = NULL;
        return WH_INVALID_ARGUMENT;
    }
    mac_options mac = {.parent = parent};
    const wh_result result = wh_window_create_platform(context, options, &mac, out);
    if (result == WH_OK) wh_native_parent_minimized_changed(*out, libcocoa_window_minimized(parent));
    return result;
}

wh_result wh_macos_attach_child(wh_context *context, wh_macos_window_ref parent, wh_macos_window_ref child,
                                const wh_window_options *options, wh_window **out)
{
    if (out) *out = NULL;
    if (!libcocoa_is_main_thread()) return WH_WRONG_THREAD;
    if (!parent || !child || parent == child || !libcocoa_window_attachable(child) ||
        !options || options->owner)
        return WH_INVALID_ARGUMENT;
    mac_options mac = {.parent = parent, .child = child};
    const wh_result result = wh_window_create_platform(context, options, &mac, out);
    if (result == WH_OK) wh_native_parent_minimized_changed(*out, libcocoa_window_minimized(parent));
    return result;
}

wh_result wh_macos_set_content_origin(wh_window *window, double x, double y)
{
    if (!isfinite(x) || !isfinite(y)) return WH_INVALID_ARGUMENT;
    void *native = NULL;
    const wh_result result = wh_native_for_mutation(window, &native);
    if (result != WH_OK) return result;
    libcocoa_window_content_origin(window_for(native), x, y);
    return WH_OK;
}
