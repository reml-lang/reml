#include "platform.h"

#include <limits.h>
#include <math.h>
#include <stddef.h>
#include <stdlib.h>

struct wh_context {
    size_t windows;
    unsigned dispatch_depth;
    wh_window *close_callback_window;
};

struct wh_window {
    wh_context *context;
    wh_window *owner, *first_child, *next_sibling;
    void *native;
    wh_event_handler handler;
    void *userdata;
    wh_state state;
    wh_metrics metrics;
    uint64_t last_close;
    bool closing, requested_shown, native_parent_minimized;
};

static bool live(const wh_window *window)
{
    return window && window->native && !window->closing && !window->state.closed;
}

static bool valid_size(double width, double height)
{
    return isfinite(width) && isfinite(height) && width > 0 && height > 0
        && width <= INT_MAX && height <= INT_MAX;
}

static void emit(wh_window *window, wh_event_kind kind)
{
    if (!window->handler) return;
    const wh_event event = {.kind = kind, .state = window->state, .metrics = window->metrics};
    wh_context *context = window->context;
    wh_window *previous = context->close_callback_window;
    context->close_callback_window = kind == WH_CLOSE_REQUESTED ? window : NULL;
    ++context->dispatch_depth;
    window->handler(window, &event, window->userdata);
    --context->dispatch_depth;
    context->close_callback_window = previous;
}

wh_result wh_context_create(wh_context **out)
{
    if (!out) return WH_INVALID_ARGUMENT;
    *out = NULL;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (!wh_platform_ready()) return WH_PLATFORM_ERROR;
    *out = calloc(1, sizeof(**out));
    return *out ? WH_OK : WH_OUT_OF_MEMORY;
}

wh_result wh_context_destroy(wh_context *context)
{
    if (!context) return WH_INVALID_ARGUMENT;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (context->windows || context->dispatch_depth) return WH_BUSY;
    free(context);
    return WH_OK;
}

wh_result wh_window_create(wh_context *context, const wh_window_options *options, wh_window **out)
{
    return wh_window_create_platform(context, options, NULL, out);
}

wh_result wh_window_create_platform(wh_context *context, const wh_window_options *options,
                                    void *platform_options, wh_window **out)
{
    if (!out) return WH_INVALID_ARGUMENT;
    *out = NULL;
    if (!context || !options || !options->title || !valid_size(options->width, options->height))
        return WH_INVALID_ARGUMENT;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (context->dispatch_depth) return WH_BUSY;
    if (options->owner && (!live(options->owner) || options->owner->context != context)) return WH_INVALID_STATE;

    wh_window *window = calloc(1, sizeof(*window));
    if (!window) return WH_OUT_OF_MEMORY;
    window->context = context;
    window->owner = options->owner;
    window->handler = options->handler;
    window->userdata = options->userdata;
    window->native = wh_platform_create(window, options, platform_options);
    if (!window->native) {
        free(window);
        return WH_PLATFORM_ERROR;
    }
    window->metrics = wh_platform_metrics(window->native);
    if (window->owner) {
        window->next_sibling = window->owner->first_child;
        window->owner->first_child = window;
    }
    ++context->windows;
    *out = window;
    return WH_OK;
}

static void detach(wh_window *window)
{
    if (!window->owner) return;
    wh_window **link = &window->owner->first_child;
    while (*link != window) link = &(*link)->next_sibling;
    *link = window->next_sibling;
    window->owner = NULL;
    window->next_sibling = NULL;
}

static void finish_close(wh_window *window)
{
    if (!live(window)) return;
    window->closing = true;
    window->state.pending_close = 0;
    detach(window);
    while (window->first_child) finish_close(window->first_child);
    wh_platform_close(window->native);
    window->state = (wh_state){.closed = true};
    window->closing = false;
    emit(window, WH_CLOSED);
}

wh_result wh_window_destroy(wh_window *window)
{
    if (!window) return WH_INVALID_ARGUMENT;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (window->context->dispatch_depth || window->closing) return WH_BUSY;
    finish_close(window);
    wh_platform_destroy(window->native);
    --window->context->windows;
    free(window);
    return WH_OK;
}

static void apply_visibility(wh_window *window)
{
    if (!live(window)) return;
    wh_window *owner = window->owner;
    const bool shown = window->requested_shown && !window->native_parent_minimized && (!owner || (live(owner)
        && owner->state.shown && !owner->state.minimized));
    if (shown != window->state.shown) {
        window->state.shown = shown;
        wh_platform_set_shown(window->native, owner ? owner->native : NULL, shown);
        emit(window, WH_STATE_CHANGED);
    }
    for (wh_window *child = window->first_child; child; child = child->next_sibling)
        apply_visibility(child);
}

wh_result wh_window_set_shown(wh_window *window, bool shown)
{
    if (!window) return WH_INVALID_ARGUMENT;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (window->context->dispatch_depth) return WH_BUSY;
    if (!live(window)) return WH_INVALID_STATE;
    window->requested_shown = shown;
    apply_visibility(window);
    return WH_OK;
}

wh_result wh_window_request_focus(wh_window *window)
{
    if (!window) return WH_INVALID_ARGUMENT;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (window->context->dispatch_depth) return WH_BUSY;
    if (!live(window) || !window->state.shown || window->state.minimized) return WH_INVALID_STATE;
    wh_platform_request_focus(window->native);
    return WH_OK;
}

wh_result wh_window_set_content_size(wh_window *window, double width, double height)
{
    if (!window || !valid_size(width, height)) return WH_INVALID_ARGUMENT;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (window->context->dispatch_depth) return WH_BUSY;
    if (!live(window)) return WH_INVALID_STATE;
    wh_platform_set_content_size(window->native, width, height);
    wh_native_metrics_changed(window);
    return WH_OK;
}

wh_result wh_window_get_state(const wh_window *window, wh_state *out)
{
    if (!window || !out) return WH_INVALID_ARGUMENT;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    *out = window->state;
    return WH_OK;
}

wh_result wh_window_get_metrics(const wh_window *window, wh_metrics *out)
{
    if (!window || !out) return WH_INVALID_ARGUMENT;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (!live(window)) return WH_INVALID_STATE;
    *out = window->metrics;
    return WH_OK;
}

wh_result wh_window_request_close(wh_window *window, uint64_t *out_request)
{
    if (out_request) *out_request = 0;
    if (!window) return WH_INVALID_ARGUMENT;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (!live(window)) return WH_INVALID_STATE;
    if (window->state.pending_close) {
        if (out_request) *out_request = window->state.pending_close;
        return WH_OK;
    }
    if (window->context->dispatch_depth) return WH_BUSY;
    if (window->last_close == UINT64_MAX) return WH_INVALID_STATE;
    const uint64_t request = ++window->last_close;
    window->state.pending_close = request;
    if (out_request) *out_request = request;
    if (window->handler) emit(window, WH_CLOSE_REQUESTED);
    else finish_close(window);
    return WH_OK;
}

wh_result wh_window_resolve_close(wh_window *window, uint64_t request, wh_close_decision decision)
{
    if (!window || !request || (decision != WH_CLOSE_CANCEL && decision != WH_CLOSE_ACCEPT)) return WH_INVALID_ARGUMENT;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (!live(window) || request != window->state.pending_close) return WH_STALE_CLOSE_REQUEST;
    if (window->context->dispatch_depth && window->context->close_callback_window != window) return WH_BUSY;
    window->state.pending_close = 0;
    if (decision == WH_CLOSE_ACCEPT) finish_close(window);
    else emit(window, WH_STATE_CHANGED);
    return WH_OK;
}

void *wh_live_native(const wh_window *window)
{
    return wh_platform_is_ui_thread() && live(window) ? window->native : NULL;
}

wh_result wh_native_for_mutation(wh_window *window, void **out)
{
    if (!window) return WH_INVALID_ARGUMENT;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (window->context->dispatch_depth) return WH_BUSY;
    if (!live(window)) return WH_INVALID_STATE;
    *out = window->native;
    return WH_OK;
}

void wh_native_metrics_changed(wh_window *window)
{
    if (!live(window)) return;
    const wh_metrics before = window->metrics;
    const wh_metrics after = wh_platform_metrics(window->native);
    if (before.width == after.width && before.height == after.height && before.scale == after.scale
        && before.pixel_width == after.pixel_width && before.pixel_height == after.pixel_height) return;
    window->metrics = after;
    emit(window, WH_METRICS_CHANGED);
}

void wh_native_focus_changed(wh_window *window, bool focused)
{
    if (!live(window) || window->state.focused == focused) return;
    window->state.focused = focused;
    emit(window, WH_STATE_CHANGED);
}

void wh_native_minimized_changed(wh_window *window, bool minimized)
{
    if (!live(window) || window->state.minimized == minimized) return;
    window->state.minimized = minimized;
    apply_visibility(window);
    if (live(window)) emit(window, WH_STATE_CHANGED);
}

void wh_native_parent_minimized_changed(wh_window *window, bool minimized)
{
    if (!live(window) || window->native_parent_minimized == minimized) return;
    window->native_parent_minimized = minimized;
    apply_visibility(window);
}

void wh_native_closed(wh_window *window)
{
    finish_close(window);
}
