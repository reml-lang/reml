#include <uisurface/macos.h>
#include <libcocoa/interface.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    uisurface *surface;
    libcocoa_ref window, host, label, timer;
    bool alternate;
} demo;

static void fill(uisurface *surface, const uisurface_rect *rect, bool alternate)
{
    const uisurface_metrics m = uisurface_get_metrics(surface);
    uisurface_pixels area = {0, 0, m.pixel_width, m.pixel_height};
    if (rect && uisurface_project(surface, *rect, &area) != UISURFACE_OK) return;
    if (!area.width || !area.height) return;
    const size_t stride = (size_t)area.width * 4;
    uint8_t *data = malloc(stride * area.height);
    if (!data) return;
    for (uint32_t y = 0; y < area.height; ++y) for (uint32_t x = 0; x < area.width; ++x) {
        uint8_t *pixel = data + y * stride + x * 4;
        const bool top = (y + area.y) < m.pixel_height / 2;
        pixel[0] = rect ? (alternate ? 220 : 75) : (top ? 38 : 73);
        pixel[1] = rect ? (alternate ? 104 : 175) : (top ? 91 : 56);
        pixel[2] = rect ? (alternate ? 55 : 145) : (top ? 146 : 108);
        pixel[3] = 255;
    }
    uisurface_update(surface, m.generation, rect, data, stride, stride * area.height);
    free(data);
}

static void geometry(void *context, uisurface *surface, uisurface_result result)
{
    (void)context;
    if (result == UISURFACE_OK) fill(surface, NULL, false);
}

static void patch(void *context)
{
    demo *app = context;
    app->alternate = !app->alternate;
    const uisurface_rect area = {24, 28, 56, 36};
    fill(app->surface, &area, app->alternate);
}

static void repaint(void *context) { uisurface_repaint(((demo *)context)->surface); }

static void stats(void *context)
{
    demo *app = context;
    const uisurface_metrics m = uisurface_get_metrics(app->surface);
    uisurface_macos_stats presented;
    if (!uisurface_macos_get_stats(app->surface, &presented)) return;
    char value[160];
    snprintf(value, sizeof(value), "%u × %u px  %.2gx  Paints %llu  Last %u × %u",
             m.pixel_width, m.pixel_height, m.scale, (unsigned long long)presented.presentations,
             presented.last_presented.width, presented.last_presented.height);
    libcocoa_control_text(app->label, value);
}

static void start(void *context)
{
    demo *app = context;
    app->surface = uisurface_create();
    app->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 600, 360, "UI Surface");
    app->host = libcocoa_view_create(0, 0, 1, 1);
    app->label = libcocoa_control_label("");
    const libcocoa_ref buttons[] = {libcocoa_control_button("Patch", patch, app),
                                   libcocoa_control_button("Repaint", repaint, app), app->label};
    libcocoa_ref toolbar = libcocoa_stack_create(false, 8, buttons, 3);
    libcocoa_window_layout(app->window, toolbar, app->host, 12, 8);
    libcocoa_release(toolbar);
    libcocoa_release(buttons[0]);
    libcocoa_release(buttons[1]);
    const uisurface_macos_options options = {0x17202a, geometry, app};
    if (uisurface_macos_attach(app->surface, app->host, &options) != UISURFACE_OK) exit(EXIT_FAILURE);
    libcocoa_window_minimum(app->window, 420, 230);
    libcocoa_window_center(app->window);
    libcocoa_window_focus(app->window);
    app->timer = libcocoa_timer_start(0.2, stats, app);
}

static void stop(void *context)
{
    demo *app = context;
    libcocoa_timer_stop(app->timer);
    uisurface_destroy(app->surface);
    libcocoa_release(app->label);
    libcocoa_release(app->host);
    libcocoa_release(app->window);
}

int main(void)
{
    demo app = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit UI Surface", .quit_after_last_window = true,
        .start = start, .shutdown = stop, .context = &app,
    };
    libcocoa_application_run(&callbacks);
}
