#include <libcocoa/interface.h>
#include <libcocoa/windows.h>
#include <stdio.h>
#include <stdlib.h>
#include <windowhost/macos.h>

typedef struct {
    wh_context *context;
    wh_window *main_window, *panel;
    libcocoa_ref input, main_metrics, panel_metrics, focus, status, restore;
    uint64_t pending_close;
    bool ready;
} demo_state;

static void set_metrics(libcocoa_ref label, wh_metrics metrics)
{
    char text[96];
    snprintf(text, sizeof(text), "%.0f × %.0f pt   %u × %u px   %.2f×",
             metrics.width, metrics.height, metrics.pixel_width, metrics.pixel_height, metrics.scale);
    libcocoa_control_text(label, text);
}

static void show_panel(void *context)
{
    demo_state *demo = context;
    wh_window_set_shown(demo->panel, true);
}

static void hide_panel(void *context)
{
    demo_state *demo = context;
    wh_window_set_shown(demo->panel, false);
}

static void focus_panel(void *context)
{
    demo_state *demo = context;
    show_panel(demo);
    wh_window_request_focus(demo->panel);
}

static void focus_main(void *context)
{
    demo_state *demo = context;
    wh_window_request_focus(demo->main_window);
}

static void close_main(void *context)
{
    demo_state *demo = context;
    wh_window_request_close(demo->main_window, NULL);
}

static void resize_main(void *context)
{
    demo_state *demo = context;
    wh_metrics metrics;
    if (wh_window_get_metrics(demo->main_window, &metrics) != WH_OK) return;
    if (metrics.width < 580) wh_window_set_content_size(demo->main_window, 650, 415);
    else wh_window_set_content_size(demo->main_window, 500, 340);
}

static void resolve_close(void *context, bool confirmed)
{
    demo_state *demo = context;
    const uint64_t request = demo->pending_close;
    demo->pending_close = 0;
    libcocoa_ref restore = libcocoa_weak_lock(demo->restore);
    libcocoa_release(demo->restore);
    demo->restore = NULL;
    if (confirmed) {
        wh_window_resolve_close(demo->main_window, request, WH_CLOSE_ACCEPT);
    } else if (wh_window_resolve_close(demo->main_window, request, WH_CLOSE_CANCEL) == WH_OK) {
        if (restore) libcocoa_window_focus_view(wh_macos_window(demo->main_window), restore);
        libcocoa_control_text(demo->status, "Close canceled");
    }
    libcocoa_release(restore);
}

static void confirm_close(void *context)
{
    demo_state *demo = context;
    libcocoa_ref main = wh_macos_window(demo->main_window);
    wh_state state;
    if (!main || wh_window_get_state(demo->main_window, &state) != WH_OK ||
        state.pending_close != demo->pending_close) return;
    demo->restore = libcocoa_weak_create(libcocoa_window_responder(main, demo->input));
    libcocoa_window_confirm(main, "Close the main window?", "The owned panel will also close.",
                            "Keep Open", "Close", resolve_close, demo);
}

static void handle_event(wh_window *window, const wh_event *event, void *context)
{
    demo_state *demo = context;
    if (!demo->ready) return;
    switch (event->kind) {
    case WH_METRICS_CHANGED:
        set_metrics(window == demo->main_window ? demo->main_metrics : demo->panel_metrics, event->metrics);
        break;
    case WH_STATE_CHANGED: {
        wh_state main = {0}, panel = {0};
        wh_window_get_state(demo->main_window, &main);
        wh_window_get_state(demo->panel, &panel);
        libcocoa_control_text(demo->focus, main.focused ? "Key window · main" :
                              panel.focused ? "Key window · panel" : "Key window · none");
        break;
    }
    case WH_CLOSE_REQUESTED:
        if (window == demo->main_window) {
            demo->pending_close = event->state.pending_close;
            libcocoa_control_text(demo->status, "Close requested");
            libcocoa_enqueue_main(confirm_close, demo);
        } else {
            wh_window_resolve_close(window, event->state.pending_close, WH_CLOSE_CANCEL);
            libcocoa_enqueue_main(hide_panel, demo);
        }
        break;
    case WH_CLOSED:
        if (window == demo->main_window) libcocoa_enqueue_main(libcocoa_application_terminate, NULL);
        break;
    }
}

static void set_content(libcocoa_ref window, const libcocoa_ref *views, size_t count)
{
    libcocoa_ref stack = libcocoa_stack_create(true, 10, views, count);
    libcocoa_window_layout(window, stack, NULL, 20, 0);
    libcocoa_release(stack);
    for (size_t i = 0; i < count; ++i) libcocoa_release(views[i]);
}

static void start(void *context)
{
    demo_state *demo = context;
    const wh_window_options main_options = {
        "Window Host Demo", 500, 340, NULL, handle_event, demo
    };
    if (wh_context_create(&demo->context) != WH_OK ||
        wh_window_create(demo->context, &main_options, &demo->main_window) != WH_OK) {
        fputs("Failed to create the main window\n", stderr);
        libcocoa_application_terminate(NULL);
        return;
    }
    const wh_window_options panel_options = {
        "Owned Panel", 280, 150, demo->main_window, handle_event, demo
    };
    if (wh_window_create(demo->context, &panel_options, &demo->panel) != WH_OK) {
        fputs("Failed to create the owned panel\n", stderr);
        libcocoa_application_terminate(NULL);
        return;
    }

    demo->input = libcocoa_control_entry("Type here, then cancel a close request", 335);
    demo->main_metrics = libcocoa_control_label("");
    demo->panel_metrics = libcocoa_control_label("");
    demo->focus = libcocoa_control_label("Key window · none");
    demo->status = libcocoa_control_label("");
    libcocoa_ref main = wh_macos_window(demo->main_window);
    libcocoa_ref panel = wh_macos_window(demo->panel);
    libcocoa_window_minimum(main, 410, 310);
    libcocoa_window_minimum(panel, 255, 120);
    const libcocoa_ref main_views[] = {
        demo->input, demo->main_metrics, demo->focus,
        libcocoa_control_button("Show panel", show_panel, demo),
        libcocoa_control_button("Hide panel", hide_panel, demo),
        libcocoa_control_button("Focus panel", focus_panel, demo),
        libcocoa_control_button("Resize main window", resize_main, demo),
        libcocoa_control_button("Request close", close_main, demo), demo->status
    };
    const libcocoa_ref panel_views[] = {
        demo->panel_metrics, libcocoa_control_button("Focus main window", focus_main, demo)
    };
    set_content(main, main_views, sizeof(main_views) / sizeof(main_views[0]));
    set_content(panel, panel_views, sizeof(panel_views) / sizeof(panel_views[0]));
    libcocoa_window_center(main);
    libcocoa_window_place(panel, main, -30, -38);
    libcocoa_window_focus_view(main, demo->input);
    wh_metrics metrics;
    if (wh_window_get_metrics(demo->main_window, &metrics) == WH_OK) set_metrics(demo->main_metrics, metrics);
    if (wh_window_get_metrics(demo->panel, &metrics) == WH_OK) set_metrics(demo->panel_metrics, metrics);
    demo->ready = true;
    wh_window_set_shown(demo->main_window, true);
    wh_window_set_shown(demo->panel, true);
    focus_main(demo);
}

static void shutdown(void *context)
{
    demo_state *demo = context;
    demo->ready = false;
    libcocoa_release(demo->restore);
    if (demo->panel) wh_window_destroy(demo->panel);
    if (demo->main_window) wh_window_destroy(demo->main_window);
    if (demo->context) wh_context_destroy(demo->context);
}

int main(void)
{
    demo_state demo = {0};
    libcocoa_application_run(&(libcocoa_application_callbacks){
        .quit_title = "Quit Window Host Demo", .start = start, .quit = close_main,
        .shutdown = shutdown, .context = &demo
    });
    return EXIT_SUCCESS;
}
