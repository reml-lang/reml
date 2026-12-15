#include <libcocoa/image_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref image_view;
    libcocoa_ref filled;
    libcocoa_ref large;
    libcocoa_ref gold;
} Example;

static bool show_symbol(Example *example)
{
    bool filled = libcocoa_checkbox_checked(example->filled);
    libcocoa_ref image = libcocoa_image_create_system_symbol(filled ? "star.fill" : "star",
        filled ? "Filled star" : "Outline star");
    bool shown = image && libcocoa_image_view_set_image(example->image_view, image);
    libcocoa_release(image);
    return shown;
}

static void set_filled(void *context)
{
    show_symbol(context);
}

static void set_gold(void *context)
{
    Example *example = context;
    const libcocoa_rgba color = {0.90, 0.58, 0.12, 1};
    libcocoa_image_view_set_tint_color(example->image_view, libcocoa_checkbox_checked(example->gold) ? &color : NULL);
}

static void set_large(void *context)
{
    Example *example = context;
    libcocoa_image_view_set_symbol_size(example->image_view, libcocoa_checkbox_checked(example->large) ? 44 : 0);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 345, 180, "System Symbol");
    example->image_view = libcocoa_image_view_create();
    example->gold = libcocoa_control_checkbox("Gold Tint", false, set_gold, example);
    example->large = libcocoa_control_checkbox("Large Symbol", false, set_large, example);
    example->filled = libcocoa_control_checkbox("Filled Star", false, set_filled, example);
    if (!example->gold || !example->large || !example->window || !example->image_view || !example->filled || !show_symbol(example)) {
        fputs("Could not display the symbol. macOS 11 or later is required.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_image_view_set_scaling(example->image_view, LIBCOCOA_IMAGE_SCALE_ACTUAL_SIZE);
    const libcocoa_ref controls[] = {example->large, example->gold, example->filled};
    libcocoa_ref header = libcocoa_stack_create(false, 8, controls, sizeof(controls) / sizeof(controls[0]));
    libcocoa_window_layout(example->window, header, example->image_view, 12, 8);
    libcocoa_release(header);
    libcocoa_window_minimum(example->window, 300, 150);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->image_view);
    libcocoa_release(example->filled);
    libcocoa_release(example->large);
    libcocoa_release(example->gold);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit System Symbol", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
