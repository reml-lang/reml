#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <libcocoa/windows.h>
#include <windowhost/macos.h>

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

typedef struct {
    uint64_t request;
    unsigned close_requests, resizes, closed;
} Observations;

static void on_event(wh_window *window, const wh_event *event, void *userdata)
{
    Observations *observations = userdata;
    if (event->kind == WH_CLOSE_REQUESTED) {
        ++observations->close_requests;
        observations->request = event->state.pending_close;
    } else if (event->kind == WH_METRICS_CHANGED) {
        ++observations->resizes;
    } else if (event->kind == WH_CLOSED) {
        ++observations->closed;
        CHECK(wh_macos_window(window) == NULL);
        CHECK(wh_macos_content_view(window) == NULL);
    }
}

static void check_existing_parent(wh_context *context)
{
    libcocoa_ref parent = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 320, 240, "Host-owned parent");
    libcocoa_ref child = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 160, 110, "Host-owned child");
    CHECK(parent && child);
    libcocoa_window_set_opacity(parent, 0);
    libcocoa_window_set_opacity(child, 0);
    libcocoa_window_present(parent, NULL, true);

    Observations palette_events = {0}, child_events = {0};
    wh_window *palette = NULL, *attached = NULL;
    const wh_window_options palette_options = {"Existing parent palette", 180, 55, NULL, on_event, &palette_events};
    const wh_window_options child_options = {"Attached child", 160, 110, NULL, on_event, &child_events};
    CHECK(wh_macos_palette_create(context, NULL, &palette_options, &palette) == WH_INVALID_ARGUMENT);
    CHECK(wh_macos_palette_create(context, parent, &palette_options, &palette) == WH_OK);
    libcocoa_ref native_palette = libcocoa_retain(wh_macos_window(palette));
    CHECK(native_palette);
    libcocoa_window_set_opacity(native_palette, 0);
    CHECK(wh_macos_set_content_origin(palette, 200, 240) == WH_OK);
    CHECK(wh_window_set_shown(palette, true) == WH_OK);
    CHECK(libcocoa_window_visible(native_palette) && libcocoa_window_parent(native_palette) == parent);

    CHECK(wh_macos_attach_child(context, parent, child, &child_options, &attached) == WH_OK);
    CHECK(wh_macos_window(attached) == child && wh_macos_content_view(attached) == libcocoa_window_content(child));
    CHECK(wh_window_set_shown(attached, true) == WH_OK && libcocoa_window_parent(child) == parent);
    libcocoa_window_close(child);
    CHECK(child_events.closed == 1 && wh_macos_window(attached) == NULL);
    CHECK(!libcocoa_window_visible(child) && libcocoa_window_parent(child) == NULL);
    CHECK(wh_window_destroy(attached) == WH_OK);
    CHECK(libcocoa_window_visible(parent));

    libcocoa_window_close(parent);
    CHECK(palette_events.closed == 1 && palette_events.close_requests == 0);
    CHECK(wh_macos_window(palette) == NULL && libcocoa_window_parent(native_palette) == NULL);
    CHECK(wh_macos_set_content_origin(palette, 240, 260) == WH_INVALID_STATE);
    CHECK(wh_window_destroy(palette) == WH_OK);
    libcocoa_release(native_palette);
    libcocoa_release(child);
    libcocoa_release(parent);
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(libcocoa_application_initialize());
    wh_context *context;
    wh_window *main_window, *panel, *automatic;
    Observations main_events = {0}, panel_events = {0};
    CHECK(wh_context_create(&context) == WH_OK);
    const wh_window_options main_options = {"Host", 420, 260, NULL, on_event, &main_events};
    CHECK(wh_window_create(context, &main_options, &main_window) == WH_OK);
    const wh_window_options panel_options = {"Panel", 240, 160, main_window, on_event, &panel_events};
    const wh_window_options automatic_options = {"Automatic", 240, 160, main_window, NULL, NULL};
    CHECK(wh_window_create(context, &panel_options, &panel) == WH_OK);
    CHECK(wh_window_create(context, &automatic_options, &automatic) == WH_OK);

    libcocoa_ref native = libcocoa_retain(wh_macos_window(main_window));
    libcocoa_ref native_panel = libcocoa_retain(wh_macos_window(panel));
    CHECK(native && native_panel && wh_macos_content_view(main_window) == libcocoa_window_content(native));
    CHECK(!libcocoa_window_visible(native) && !libcocoa_window_visible(native_panel));
    libcocoa_window_set_opacity(native, 0);
    libcocoa_window_set_opacity(native_panel, 0);
    CHECK(wh_window_set_shown(panel, true) == WH_OK && libcocoa_window_parent(native_panel) == NULL);
    CHECK(wh_window_set_shown(main_window, true) == WH_OK);
    CHECK(libcocoa_window_visible(native) && libcocoa_window_visible(native_panel));
    CHECK(libcocoa_window_parent(native_panel) == native);
    CHECK(wh_window_set_shown(main_window, false) == WH_OK);
    CHECK(!libcocoa_window_visible(native) && !libcocoa_window_visible(native_panel));
    CHECK(libcocoa_window_parent(native_panel) == NULL);
    CHECK(wh_window_set_content_size(main_window, 560, 320) == WH_OK);

    wh_metrics metrics;
    CHECK(wh_window_get_metrics(main_window, &metrics) == WH_OK);
    CHECK(metrics.width == 560 && metrics.height == 320 && metrics.scale > 0);
    CHECK(metrics.pixel_width == (uint32_t)ceil(560 * metrics.scale));
    CHECK(metrics.pixel_height == (uint32_t)ceil(320 * metrics.scale));
    CHECK(main_events.resizes > 0);
    printf("Native metrics: %.0f x %.0f pt, %u x %u px, %.1fx\n",
           metrics.width, metrics.height, metrics.pixel_width, metrics.pixel_height, metrics.scale);

    libcocoa_window_request_close(wh_macos_window(automatic));
    CHECK(wh_macos_window(automatic) == NULL);
    CHECK(wh_window_destroy(automatic) == WH_OK);
    CHECK(wh_window_set_shown(main_window, true) == WH_OK && libcocoa_window_parent(native_panel) == native);
    libcocoa_window_request_close(native);
    const uint64_t first = main_events.request;
    CHECK(first != 0 && main_events.close_requests == 1);
    libcocoa_window_request_close(native);
    CHECK(main_events.close_requests == 1);
    CHECK(wh_window_resolve_close(main_window, first, WH_CLOSE_CANCEL) == WH_OK);
    CHECK(wh_macos_window(main_window) == native && wh_macos_window(panel) == native_panel);
    libcocoa_window_request_close(native);
    CHECK(main_events.close_requests == 2 && main_events.request != first);
    CHECK(wh_window_resolve_close(main_window, main_events.request, WH_CLOSE_ACCEPT) == WH_OK);
    CHECK(main_events.closed == 1 && panel_events.closed == 1);
    CHECK(!libcocoa_window_visible(native) && !libcocoa_window_visible(native_panel));
    CHECK(libcocoa_window_parent(native_panel) == NULL);
    CHECK(wh_window_destroy(panel) == WH_OK);
    CHECK(wh_window_destroy(main_window) == WH_OK);
    libcocoa_release(native_panel);
    libcocoa_release(native);

    check_existing_parent(context);
    CHECK(wh_context_destroy(context) == WH_OK);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
