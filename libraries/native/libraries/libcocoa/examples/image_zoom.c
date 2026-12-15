#include <libcocoa/image_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/scroll_view.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    const char *path;
    libcocoa_ref window;
    libcocoa_ref scroll;
    libcocoa_ref aspect;
    libcocoa_ref limit;
    libcocoa_ref diagonal;
    libcocoa_ref pinch;
    libcocoa_ref steps;
} Example;

static void zoom_in(void *context)
{
    Example *example = context;
    double current = libcocoa_scroll_view_magnification(example->scroll);
    libcocoa_scroll_view_set_magnification(example->scroll, fmin(current * 2, 4));
}

static void zoom_near_left(void *context)
{
    Example *example = context;
    libcocoa_scroll_rect visible;
    if (libcocoa_scroll_view_get_visible_rect(example->scroll, &visible)) {
        double current = libcocoa_scroll_view_magnification(example->scroll);
        libcocoa_scroll_view_set_magnification_at(example->scroll, fmin(current * 2, 4),
            visible.x + visible.width / 3, visible.y + visible.height / 2);
    }
}

static void fit_center(void *context)
{
    Example *example = context;
    /* Middle half of the 480 by 320 point document. */
    libcocoa_scroll_view_magnify_to_fit(example->scroll, 120, 80, 240, 160);
}

static void reset_zoom(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_set_magnification(example->scroll, 1);
}

static void change_aspect(void *context)
{
    Example *example = context;
    bool locked = libcocoa_checkbox_checked(example->aspect);
    libcocoa_window_set_content_aspect_ratio(example->window, locked ? 4 : 0, locked ? 3 : 0);
}

static void change_limit(void *context)
{
    Example *example = context;
    bool bounded = libcocoa_checkbox_checked(example->limit);
    libcocoa_window_set_content_maximum(example->window, bounded ? 640 : 0, bounded ? 480 : 0);
}

static void change_steps(void *context)
{
    Example *example = context;
    double step = libcocoa_checkbox_checked(example->steps) ? 16 : 1;
    libcocoa_window_set_content_resize_increments(example->window, step, step);
}

static void enlarge_window(void *context)
{
    Example *example = context;
    libcocoa_window_size_within_limits(example->window, 800, 560);
}

static void change_pinch(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_set_magnification_gestures(example->scroll, libcocoa_checkbox_checked(example->pinch));
}

static void change_diagonal(void *context)
{
    Example *example = context;
    libcocoa_scroll_view_set_predominant_axis(example->scroll, !libcocoa_checkbox_checked(example->diagonal));
}

static void start(void *context)
{
    Example *example = context;
    libcocoa_ref path = libcocoa_string_from_utf8(example->path);
    libcocoa_ref file = path ? libcocoa_url_from_path(path) : NULL;
    libcocoa_ref image = libcocoa_image_view_create();
    if (!file || !libcocoa_image_view_set_file(image, file)) {
        fputs("Could not load the image.\n", stderr);
        libcocoa_release(image);
        exit(EXIT_FAILURE);
    }
    libcocoa_ref document = libcocoa_view_create(0, 0, 480, 320);
    if (document) {
        libcocoa_view_attach_fill(image, document);
        example->scroll = libcocoa_scroll_view_create(document, true, true);
    }
    libcocoa_release(document);
    libcocoa_release(image);

    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 510, 370, "Image Zoom");
    libcocoa_ref zoom = libcocoa_control_button("Zoom In", zoom_in, example);
    libcocoa_ref reset = libcocoa_control_button("Reset Zoom", reset_zoom, example);
    libcocoa_ref fit = libcocoa_control_button("Fit Center", fit_center, example);
    libcocoa_ref anchor = libcocoa_control_button("Zoom Near Left", zoom_near_left, example);
    example->aspect = libcocoa_control_checkbox("Lock 4:3 Window", false, change_aspect, example);
    example->pinch = libcocoa_control_checkbox("Pinch to Zoom", true, change_pinch, example);
    example->diagonal = libcocoa_control_checkbox("Free Pan", false, change_diagonal, example);
    example->limit = libcocoa_control_checkbox("Limit Window Size", false, change_limit, example);
    example->steps = libcocoa_control_checkbox("16 pt Resize Steps", false, change_steps, example);
    libcocoa_ref enlarge = libcocoa_control_button("Enlarge Window", enlarge_window, example);
    if (!example->pinch || !example->diagonal || !example->window || !fit || !zoom || !reset || !anchor || !example->aspect || !example->limit || !example->steps || !enlarge ||
        !libcocoa_scroll_view_enable_magnification(example->scroll, 0.5, 4)) {
        fputs("Could not create the zoom window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    const libcocoa_ref controls[] = {zoom, anchor, fit, reset, enlarge};
    libcocoa_ref toolbar = libcocoa_stack_create(false, 8, controls, 5);
    const libcocoa_ref toggles[] = {example->aspect, example->limit, example->steps};
    libcocoa_ref options = libcocoa_stack_create(false, 8, toggles, 3);
    const libcocoa_ref zoom_options[] = {example->pinch, example->diagonal};
    libcocoa_ref gesture_options = libcocoa_stack_create(false, 8, zoom_options, 2);
    const libcocoa_ref rows[] = {toolbar, options, gesture_options};
    libcocoa_ref header = libcocoa_stack_create(true, 8, rows, 3);
    libcocoa_window_layout(example->window, header, example->scroll, 12, 8);
    libcocoa_release(header);
    libcocoa_release(gesture_options);
    libcocoa_release(options);
    libcocoa_release(toolbar);
    libcocoa_release(zoom);
    libcocoa_release(anchor);
    libcocoa_release(fit);
    libcocoa_release(reset);
    libcocoa_release(enlarge);
    libcocoa_window_minimum(example->window, 450, 185);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->scroll);
    libcocoa_release(example->aspect);
    libcocoa_release(example->limit);
    libcocoa_release(example->diagonal);
    libcocoa_release(example->pinch);
    libcocoa_release(example->steps);
}

int main(int argc, char **argv)
{
    if (argc != 2 || !argv[1][0]) {
        fputs("Usage: image_zoom IMAGE_PATH\n", stderr);
        return EXIT_FAILURE;
    }
    Example example = {.path = argv[1]};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Image Zoom", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
