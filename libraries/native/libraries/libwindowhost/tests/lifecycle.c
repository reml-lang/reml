#include "platform.h"

#include <stdio.h>
#include <stdlib.h>

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

typedef struct {
    wh_metrics metrics;
    bool shown, closed, requested_focus;
} fake_window;

static bool ui_thread = true;
static unsigned close_order;

bool wh_platform_is_ui_thread(void) { return ui_thread; }
bool wh_platform_ready(void) { return true; }

void *wh_platform_create(wh_window *window, const wh_window_options *options, void *platform_options)
{
    (void)platform_options;
    (void)window;
    fake_window *native = calloc(1, sizeof(*native));
    CHECK(native);
    native->metrics.scale = 1;
    wh_platform_set_content_size(native, options->width, options->height);
    return native;
}

void wh_platform_destroy(void *native) { free(native); }
void wh_platform_close(void *native) { ((fake_window *)native)->closed = true; }

void wh_platform_set_shown(void *native, void *parent, bool shown)
{
    if (shown && parent) CHECK(((fake_window *)parent)->shown);
    ((fake_window *)native)->shown = shown;
}

void wh_platform_request_focus(void *native) { ((fake_window *)native)->requested_focus = true; }

void wh_platform_set_content_size(void *native, double width, double height)
{
    wh_metrics *metrics = &((fake_window *)native)->metrics;
    metrics->width = width;
    metrics->height = height;
    metrics->pixel_width = (uint32_t)(width * metrics->scale);
    metrics->pixel_height = (uint32_t)(height * metrics->scale);
}

wh_metrics wh_platform_metrics(void *native) { return ((fake_window *)native)->metrics; }

typedef struct {
    unsigned requests, metric_changes, closed_at;
    bool accept_immediately;
} record;

static void on_event(wh_window *window, const wh_event *event, void *userdata)
{
    record *log = userdata;
    if (event->kind == WH_CLOSE_REQUESTED) {
        ++log->requests;
        CHECK(event->state.pending_close != 0);
        wh_state snapshot;
        uint64_t duplicate = 0;
        CHECK(wh_window_get_state(window, &snapshot) == WH_OK);
        CHECK(wh_window_request_close(window, &duplicate) == WH_OK);
        CHECK(snapshot.pending_close == event->state.pending_close && duplicate == snapshot.pending_close);
        CHECK(wh_window_destroy(window) == WH_BUSY);
        CHECK(wh_window_set_shown(window, false) == WH_BUSY);
        if (log->accept_immediately)
            CHECK(wh_window_resolve_close(window, event->state.pending_close, WH_CLOSE_ACCEPT) == WH_OK);
    } else if (event->kind == WH_METRICS_CHANGED) {
        ++log->metric_changes;
    } else if (event->kind == WH_CLOSED) {
        CHECK(event->state.closed && event->state.pending_close == 0);
        CHECK(!wh_live_native(window));
        CHECK(wh_window_destroy(window) == WH_BUSY);
        CHECK(log->closed_at == 0);
        log->closed_at = ++close_order;
    }
}

static wh_state state(wh_window *window)
{
    wh_state snapshot;
    CHECK(wh_window_get_state(window, &snapshot) == WH_OK);
    return snapshot;
}

int main(void)
{
    wh_context *context = NULL;
    ui_thread = false;
    CHECK(wh_context_create(&context) == WH_WRONG_THREAD && !context);
    ui_thread = true;
    CHECK(wh_context_create(&context) == WH_OK);

    record main_log = {0}, child_log = {0}, second_log = {.accept_immediately = true};
    wh_window_options options = {"Main", 420, 280, NULL, on_event, &main_log};
    wh_window *main_window, *child, *second;
    CHECK(wh_window_create(context, &options, &main_window) == WH_OK);
    options = (wh_window_options){"Panel", 240, 160, main_window, on_event, &child_log};
    CHECK(wh_window_create(context, &options, &child) == WH_OK);
    options.userdata = &second_log;
    CHECK(wh_window_create(context, &options, &second) == WH_OK);
    CHECK(wh_context_destroy(context) == WH_BUSY);

    CHECK(!state(main_window).shown && !state(child).shown);
    CHECK(wh_window_set_shown(child, true) == WH_OK && !state(child).shown);
    CHECK(wh_window_set_shown(main_window, true) == WH_OK && state(child).shown);
    CHECK(wh_window_set_shown(main_window, false) == WH_OK && !state(child).shown);
    CHECK(wh_window_set_shown(main_window, true) == WH_OK && state(child).shown);
    wh_native_minimized_changed(main_window, true);
    CHECK(state(main_window).minimized && !state(child).shown);
    wh_native_minimized_changed(main_window, false);
    CHECK(state(child).shown && !state(second).shown);

    fake_window *native = wh_live_native(main_window);
    CHECK(wh_window_request_focus(main_window) == WH_OK);
    CHECK(native->requested_focus && !state(main_window).focused);
    wh_native_focus_changed(main_window, true);
    CHECK(state(main_window).focused);
    CHECK(wh_window_set_content_size(main_window, 500, 320) == WH_OK);
    CHECK(main_log.metric_changes == 1);
    native->metrics.scale = 2;
    wh_platform_set_content_size(native, 500, 320);
    wh_native_metrics_changed(main_window);
    wh_native_metrics_changed(main_window);
    wh_metrics metrics;
    CHECK(wh_window_get_metrics(main_window, &metrics) == WH_OK);
    CHECK(main_log.metric_changes == 2 && metrics.width == 500 && metrics.height == 320);
    CHECK(metrics.scale == 2 && metrics.pixel_width == 1000 && metrics.pixel_height == 640);

    uint64_t first = 0, retry = 0;
    CHECK(wh_window_request_close(main_window, &first) == WH_OK && first != 0);
    CHECK(wh_window_request_close(main_window, &retry) == WH_OK && retry == first);
    CHECK(main_log.requests == 1 && state(child).shown && !native->closed);
    CHECK(wh_window_resolve_close(main_window, first + 1, WH_CLOSE_ACCEPT) == WH_STALE_CLOSE_REQUEST);
    CHECK(wh_window_resolve_close(main_window, first, WH_CLOSE_CANCEL) == WH_OK);
    CHECK(!state(main_window).pending_close && state(main_window).focused && state(child).shown);
    CHECK(wh_window_request_close(second, NULL) == WH_OK && state(second).closed);

    uint64_t child_request = 0;
    CHECK(wh_window_request_close(child, &child_request) == WH_OK && child_request != 0);
    CHECK(wh_window_request_close(main_window, &retry) == WH_OK && retry != first);
    CHECK(wh_window_resolve_close(main_window, first, WH_CLOSE_ACCEPT) == WH_STALE_CLOSE_REQUEST);
    CHECK(wh_window_resolve_close(main_window, retry, WH_CLOSE_ACCEPT) == WH_OK);
    CHECK(state(main_window).closed && native->closed && state(child).closed);
    CHECK(wh_window_resolve_close(child, child_request, WH_CLOSE_ACCEPT) == WH_STALE_CLOSE_REQUEST);
    CHECK(second_log.closed_at < child_log.closed_at && child_log.closed_at < main_log.closed_at);
    CHECK(wh_window_get_metrics(main_window, &metrics) == WH_INVALID_STATE);
    CHECK(wh_window_destroy(main_window) == WH_OK);
    CHECK(wh_context_destroy(context) == WH_BUSY);
    CHECK(wh_window_destroy(second) == WH_OK && wh_window_destroy(child) == WH_OK);
    CHECK(wh_context_destroy(context) == WH_OK);
    return 0;
}
