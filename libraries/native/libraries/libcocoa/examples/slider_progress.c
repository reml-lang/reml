#include <libcocoa/appkit/view.h>
#include <libcocoa/interface.h>
#include <libcocoa/progress_indicator.h>
#include <libcocoa/slider.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref slider;
    libcocoa_ref progress;
    libcocoa_ref label;
    libcocoa_ref limit;
    libcocoa_ref tick_labels;
    libcocoa_ref vertical;
    libcocoa_ref colored;
    libcocoa_ref ticks_above;
} Example;

static void update_progress(void *context)
{
    Example *example = context;
    double value = libcocoa_slider_value(example->slider);
    libcocoa_progress_indicator_set_fraction(example->progress, value / 100);
    char text[40];
    snprintf(text, sizeof(text), "Progress: %.0f%%", value);
    libcocoa_control_text(example->label, text);
}

static void update_ticks(Example *example)
{
    double ticks[5];
    const size_t capacity = sizeof(ticks) / sizeof(ticks[0]);
    size_t count = libcocoa_slider_tick_values(example->slider, ticks, capacity);
    char text[90] = "Ticks:";
    size_t used = sizeof("Ticks:") - 1;
    for (size_t i = 0; i < count && i < capacity; ++i) {
        size_t remaining = sizeof(text) - used;
        int length = snprintf(text + used, remaining, "%s %.0f", i ? "," : "", ticks[i]);
        if (length < 0 || (size_t)length >= remaining) break;
        used += (size_t)length;
    }
    libcocoa_control_text(example->tick_labels, text);
}

static void change_range(void *context)
{
    Example *example = context;
    bool limited = libcocoa_checkbox_checked(example->limit);
    if (libcocoa_slider_set_range(example->slider, 0, limited ? 50 : 100)) {
        libcocoa_slider_set_ticks(example->slider, limited ? 3 : 5, true);
        update_ticks(example);
        update_progress(example);
    }
}

static void change_orientation(void *context)
{
    Example *example = context;
    bool vertical = libcocoa_checkbox_checked(example->vertical);
    if (!libcocoa_slider_set_vertical(example->slider, vertical)) return;
    double width = libcocoa_window_get_metrics(example->window).width - 24;
    NSView_setFrame((id)example->slider, CGRectMake(0, 34, vertical ? 34 : width, vertical ? 148 : 30));
    const NSUInteger width_sizable = 1u << 1;
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)example->slider, sel_registerName("setAutoresizingMask:"),
        vertical ? 0 : width_sizable);
}

static void change_track_color(void *context)
{
    Example *example = context;
    const libcocoa_rgba teal = {0.08, 0.55, 0.48, 1};
    libcocoa_slider_set_track_fill_color(example->slider, libcocoa_checkbox_checked(example->colored) ? &teal : NULL);
}

static void change_tick_position(void *context)
{
    Example *example = context;
    libcocoa_slider_set_tick_position(example->slider, libcocoa_checkbox_checked(example->ticks_above)
        ? LIBCOCOA_SLIDER_TICKS_ABOVE_OR_LEADING : LIBCOCOA_SLIDER_TICKS_BELOW_OR_TRAILING);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 420, 284, "Slider Progress");
    example->slider = libcocoa_slider_create(0, 100, 25);
    example->progress = libcocoa_progress_indicator_create();
    example->label = libcocoa_control_label("");
    example->tick_labels = libcocoa_control_label("");
    example->limit = libcocoa_control_checkbox("Limit to 50%", false, change_range, example);
    example->vertical = libcocoa_control_checkbox("Vertical Slider", false, change_orientation, example);
    example->colored = libcocoa_control_checkbox("Colored Track", false, change_track_color, example);
    example->ticks_above = libcocoa_control_checkbox("Ticks Above / Left", false, change_tick_position, example);
    if (!example->window || !example->slider || !example->progress || !example->label || !example->limit ||
        !example->tick_labels || !example->vertical || !example->colored || !example->ticks_above ||
        !libcocoa_slider_set_ticks(example->slider, 5, true) ||
        !libcocoa_slider_set_callback(example->slider, true, update_progress, example)) {
        fputs("Could not create the slider window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    update_progress(example);
    update_ticks(example);
    libcocoa_ref body = libcocoa_view_create(0, 0, 396, 190);
    if (!body) exit(EXIT_FAILURE);
    NSView_setFrame((id)example->progress, CGRectMake(0, 0, 396, 20));
    const NSUInteger width_sizable = 1u << 1;
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)((id)example->progress, sel_registerName("setAutoresizingMask:"),
        width_sizable);
    libcocoa_view_attach(example->progress, body);
    libcocoa_view_attach(example->slider, body);
    change_orientation(example);
    change_tick_position(example);
    const libcocoa_ref controls_header[] = {example->label, example->limit, example->vertical};
    libcocoa_ref toolbar = libcocoa_stack_create(false, 8, controls_header, 3);
    const libcocoa_ref extras[] = {example->colored, example->ticks_above};
    libcocoa_ref options = libcocoa_stack_create(false, 8, extras, 2);
    const libcocoa_ref header_items[] = {toolbar, options, example->tick_labels};
    libcocoa_ref header = libcocoa_stack_create(true, 8, header_items, 3);
    libcocoa_window_layout(example->window, header, body, 12, 8);
    libcocoa_release(header);
    libcocoa_release(options);
    libcocoa_release(toolbar);
    libcocoa_release(body);
    libcocoa_window_minimum(example->window, 400, 270);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_slider_set_callback(example->slider, false, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->slider);
    libcocoa_release(example->progress);
    libcocoa_release(example->label);
    libcocoa_release(example->limit);
    libcocoa_release(example->tick_labels);
    libcocoa_release(example->vertical);
    libcocoa_release(example->colored);
    libcocoa_release(example->ticks_above);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Slider Progress", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
