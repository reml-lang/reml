#include <libcocoa/interface.h>
#include <libcocoa/level_indicator.h>
#include <libcocoa/slider.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref slider;
    libcocoa_ref level;
    libcocoa_ref earlier;
    libcocoa_ref scale;
    libcocoa_ref custom_colors;
} Example;

static void apply(void *context)
{
    Example *example = context;
    libcocoa_capacity_indicator_set_fraction(example->level, libcocoa_slider_value(example->slider));
}

static void change_thresholds(void *context)
{
    Example *example = context;
    bool earlier = libcocoa_checkbox_checked(example->earlier);
    libcocoa_capacity_indicator_set_thresholds(example->level, earlier ? 0.55 : 0.70, earlier ? 0.75 : 0.90);
}

static void change_scale(void *context)
{
    Example *example = context;
    bool visible = libcocoa_checkbox_checked(example->scale);
    libcocoa_capacity_indicator_set_ticks(example->level, visible ? 11 : 0, visible ? 3 : 0);
}

static void change_colors(void *context)
{
    Example *example = context;
    const bool custom = libcocoa_checkbox_checked(example->custom_colors);
    const libcocoa_rgba blue = {0.12, 0.51, 0.86, 1};
    const libcocoa_rgba orange = {0.9, 0.47, 0.08, 1};
    const libcocoa_rgba purple = {0.68, 0.25, 0.64, 1};
    libcocoa_capacity_indicator_set_colors(example->level, custom ? &blue : NULL,
        custom ? &orange : NULL, custom ? &purple : NULL);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 450, 160, "Capacity");
    example->slider = libcocoa_slider_create(0, 1, 0.65);
    example->level = libcocoa_capacity_indicator_create(0.70, 0.90);
    libcocoa_ref button = libcocoa_control_button("Apply Usage", apply, example);
    example->earlier = libcocoa_control_checkbox("Earlier Warnings", false, change_thresholds, example);
    example->scale = libcocoa_control_checkbox("Show Scale", false, change_scale, example);
    example->custom_colors = libcocoa_control_checkbox("Custom Colors", false, change_colors, example);
    if (!example->window || !example->slider || !example->level || !button || !example->earlier ||
        !example->scale || !example->custom_colors) {
        fputs("Could not create the capacity window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    apply(example);
    const libcocoa_ref inputs[] = {example->slider, button};
    libcocoa_ref toolbar = libcocoa_stack_create(false, 8, inputs, 2);
    if (!libcocoa_capacity_indicator_set_colors(example->level, NULL, NULL, NULL)) {
        libcocoa_control_set_enabled(example->custom_colors, false);
    }
    const libcocoa_ref toggles[] = {example->earlier, example->scale, example->custom_colors};
    libcocoa_ref options = libcocoa_stack_create(false, 8, toggles, 3);
    const libcocoa_ref header_items[] = {toolbar, options};
    libcocoa_ref header = libcocoa_stack_create(true, 8, header_items, 2);
    libcocoa_window_layout(example->window, header, example->level, 12, 8);
    libcocoa_release(header);
    libcocoa_release(options);
    libcocoa_release(toolbar);
    libcocoa_release(button);
    libcocoa_window_minimum(example->window, 420, 135);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->level);
    libcocoa_release(example->slider);
    libcocoa_release(example->earlier);
    libcocoa_release(example->scale);
    libcocoa_release(example->custom_colors);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Capacity", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
