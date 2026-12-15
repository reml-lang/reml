#include <libcocoa/interface.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref reference;
    libcocoa_ref method;
    libcocoa_ref expand_reference;
    libcocoa_ref protect_reference;
} Example;

static void change_hugging(void *context)
{
    Example *example = context;
    bool expand = libcocoa_checkbox_checked(example->expand_reference);
    libcocoa_view_set_hugging_priority(example->reference, LIBCOCOA_LAYOUT_HORIZONTAL, expand ? 200 : 251);
    libcocoa_view_set_hugging_priority(example->method, LIBCOCOA_LAYOUT_HORIZONTAL, expand ? 251 : 200);
}

static void change_resistance(void *context)
{
    Example *example = context;
    bool protect = libcocoa_checkbox_checked(example->protect_reference);
    libcocoa_view_set_compression_resistance(example->reference, LIBCOCOA_LAYOUT_HORIZONTAL, protect ? 751 : 450);
    libcocoa_view_set_compression_resistance(example->method, LIBCOCOA_LAYOUT_HORIZONTAL, protect ? 450 : 751);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 590, 145, "Packing Layout");
    example->reference = libcocoa_control_label("Tracking reference: TRK-377934");
    example->method = libcocoa_control_label("Packing method: insulated sorting");
    example->expand_reference = libcocoa_control_checkbox("Expand Reference", false, change_hugging, example);
    example->protect_reference = libcocoa_control_checkbox("Keep Reference Visible", false, change_resistance, example);
    if (!example->window || !example->reference || !example->method || !example->expand_reference || !example->protect_reference) {
        fputs("Could not create the packing layout.\n", stderr);
        exit(EXIT_FAILURE);
    }
    const libcocoa_rgba blue = {0.47, 0.67, 0.93, 0.25};
    const libcocoa_rgba green = {0.35, 0.70, 0.55, 0.25};
    libcocoa_label_set_background_color(example->reference, &blue);
    libcocoa_label_set_background_color(example->method, &green);
    change_hugging(example);
    change_resistance(example);
    const libcocoa_ref fields[] = {example->reference, example->method};
    libcocoa_ref strip = libcocoa_stack_create(false, 10, fields, 2);
    libcocoa_stack_set_distribution(strip, LIBCOCOA_STACK_DISTRIBUTE_FILL);
    const libcocoa_ref controls[] = {example->expand_reference, example->protect_reference};
    libcocoa_ref options = libcocoa_stack_create(false, 10, controls, 2);
    libcocoa_window_layout(example->window, options, strip, 16, 10);
    libcocoa_release(options);
    libcocoa_release(strip);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->reference);
    libcocoa_release(example->method);
    libcocoa_release(example->expand_reference);
    libcocoa_release(example->protect_reference);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Packing Layout", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
