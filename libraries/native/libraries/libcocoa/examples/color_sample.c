#include <libcocoa/color_well.h>
#include <libcocoa/interface.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref well;
    libcocoa_ref label;
    libcocoa_ref alpha;
} Example;

static void read_color(void *context)
{
    Example *example = context;
    libcocoa_rgba components;
    if (!libcocoa_color_well_get_rgba(example->well, &components)) {
        libcocoa_control_text(example->label, "Color unavailable in sRGB");
        return;
    }
    char text[96];
    snprintf(text, sizeof(text), "sRGB: %.2f, %.2f, %.2f, %.2f",
        components.red, components.green, components.blue, components.alpha);
    libcocoa_control_text(example->label, text);
}

static void change_alpha(void *context)
{
    Example *example = context;
    libcocoa_color_well_set_supports_alpha(example->well, libcocoa_checkbox_checked(example->alpha));
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 370, 120, "Color Sample");
    example->well = libcocoa_color_well_create((libcocoa_rgba){0.15, 0.4, 0.8, 1});
    example->label = libcocoa_control_label("");
    example->alpha = libcocoa_control_checkbox("Allow Opacity", true, change_alpha, example);
    if (!example->window || !example->well || !example->label ||
        !example->alpha ||
        !libcocoa_color_well_set_callback(example->well, read_color, example)) {
        fputs("Could not create the color window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    if (!libcocoa_color_well_set_supports_alpha(example->well, true)) {
        libcocoa_checkbox_set_checked(example->alpha, false);
        libcocoa_control_set_enabled(example->alpha, false);
    }
    read_color(example);
    const libcocoa_ref controls[] = {example->well, example->alpha};
    libcocoa_ref row = libcocoa_stack_create(false, 8, controls, 2);
    libcocoa_window_layout(example->window, row, example->label, 12, 8);
    libcocoa_release(row);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_color_well_set_callback(example->well, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->well);
    libcocoa_release(example->label);
    libcocoa_release(example->alpha);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Color Sample", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
