#include <stdio.h>
#include <stdlib.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>
#include <windowhost/macos.h>

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

typedef struct {
    wh_window *requested_window;
    uint64_t close_request;
    wh_window *closed[2];
    unsigned closed_count;
} Observations;

static void on_event(wh_window *window, const wh_event *event, void *userdata)
{
    Observations *observations = userdata;
    if (event->kind == WH_CLOSE_REQUESTED) {
        observations->requested_window = window;
        observations->close_request = event->state.pending_close;
    } else if (event->kind == WH_CLOSED) {
        CHECK(observations->closed_count < 2);
        CHECK(event->state.closed && event->state.pending_close == 0);
        CHECK(wh_macos_window(window) == NULL && wh_macos_content_view(window) == NULL);
        observations->closed[observations->closed_count++] = window;
    }
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(libcocoa_application_initialize());
    Observations events = {0};
    wh_context *context;
    wh_window *main_window, *panel;
    CHECK(wh_context_create(&context) == WH_OK);
    const wh_window_options main_options = {"C package consumer", 360, 240, NULL, on_event, &events};
    CHECK(wh_window_create(context, &main_options, &main_window) == WH_OK);
    const wh_window_options panel_options = {"Owned panel", 240, 160, main_window, on_event, &events};
    CHECK(wh_window_create(context, &panel_options, &panel) == WH_OK);

    libcocoa_ref host_view = libcocoa_view_create(10, 10, 100, 40);
    libcocoa_ref native_main = wh_macos_window(main_window);
    libcocoa_ref native_panel = wh_macos_window(panel);
    libcocoa_ref content = wh_macos_content_view(panel);
    CHECK(host_view && native_main && native_panel && content && content == libcocoa_window_content(native_panel));
    libcocoa_view_attach(host_view, content);
    CHECK(libcocoa_view_parent(host_view) == content);

    /* Exercise window ordering without covering other applications. */
    libcocoa_window_set_opacity(native_main, 0);
    libcocoa_window_set_opacity(native_panel, 0);
    CHECK(wh_window_set_shown(panel, true) == WH_OK);
    CHECK(wh_window_set_shown(main_window, true) == WH_OK);
    CHECK(libcocoa_window_visible(native_main) && libcocoa_window_visible(native_panel));
    CHECK(libcocoa_window_parent(native_panel) == native_main);

    libcocoa_window_request_close(native_main);
    wh_state state;
    CHECK(wh_window_get_state(main_window, &state) == WH_OK);
    CHECK(events.requested_window == main_window);
    CHECK(events.close_request != 0 && state.pending_close == events.close_request);
    CHECK(events.closed_count == 0 && libcocoa_view_parent(host_view) == content);
    libcocoa_view_detach(host_view);
    CHECK(libcocoa_view_parent(host_view) == NULL);

    CHECK(wh_window_resolve_close(main_window, events.close_request, WH_CLOSE_ACCEPT) == WH_OK);
    CHECK(events.closed_count == 2 && events.closed[0] == panel && events.closed[1] == main_window);
    CHECK(libcocoa_view_parent(host_view) == NULL);
    CHECK(wh_window_destroy(panel) == WH_OK);
    CHECK(wh_window_destroy(main_window) == WH_OK);
    CHECK(wh_context_destroy(context) == WH_OK);
    libcocoa_release(host_view);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
