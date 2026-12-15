#include <libcocoa/interface.h>
#include <libcocoa/stepper.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref stepper;
    libcocoa_ref label;
    libcocoa_ref wraps;
    libcocoa_ref autorepeat;
    libcocoa_ref double_step;
    libcocoa_ref limit;
} Example;

static void update_quantity(void *context)
{
    Example *example = context;
    char text[48];
    snprintf(text, sizeof(text), "Quantity: %.0f", libcocoa_stepper_value(example->stepper));
    libcocoa_control_text(example->label, text);
}

static void change_wraps(void *context)
{
    Example *example = context;
    libcocoa_stepper_set_wraps(example->stepper, libcocoa_checkbox_checked(example->wraps));
}

static void change_repeat(void *context)
{
    Example *example = context;
    libcocoa_stepper_set_autorepeat(example->stepper, libcocoa_checkbox_checked(example->autorepeat));
}

static void change_increment(void *context)
{
    Example *example = context;
    libcocoa_stepper_set_increment(example->stepper, libcocoa_checkbox_checked(example->double_step) ? 2 : 1);
}

static void change_limit(void *context)
{
    Example *example = context;
    bool limited = libcocoa_checkbox_checked(example->limit);
    if (libcocoa_stepper_set_range(example->stepper, 1, limited ? 3 : 5)) {
        update_quantity(example);
    }
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 360, 100, "Quantity");
    example->stepper = libcocoa_stepper_create(1, 5, 2, 1);
    example->label = libcocoa_control_label("");
    example->wraps = libcocoa_control_checkbox("Wrap at Limits", false, change_wraps, example);
    example->autorepeat = libcocoa_control_checkbox("Repeat While Held", false, change_repeat, example);
    example->double_step = libcocoa_control_checkbox("Step by Two", false, change_increment, example);
    example->limit = libcocoa_control_checkbox("Limit to Three", false, change_limit, example);
    if (!example->window || !example->label || !example->wraps || !example->autorepeat ||
        !example->double_step || !example->limit ||
        !libcocoa_stepper_set_callback(example->stepper, update_quantity, example) ||
        !libcocoa_stepper_set_autorepeat(example->stepper, false)) {
        fputs("Could not create the quantity controls.\n", stderr);
        exit(EXIT_FAILURE);
    }
    update_quantity(example);
    const libcocoa_ref items[] = {example->label, example->stepper, example->limit};
    libcocoa_ref row = libcocoa_stack_create(false, 10, items, 3);
    const libcocoa_ref options[] = {example->wraps, example->autorepeat, example->double_step};
    libcocoa_ref toggles = libcocoa_stack_create(false, 10, options, 3);
    const libcocoa_ref rows[] = {row, toggles};
    libcocoa_ref header = libcocoa_stack_create(true, 8, rows, 2);
    libcocoa_window_layout(example->window, header, NULL, 12, 8);
    libcocoa_release(header);
    libcocoa_release(toggles);
    libcocoa_release(row);
    libcocoa_window_minimum(example->window, 355, 80);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_stepper_set_callback(example->stepper, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->stepper);
    libcocoa_release(example->label);
    libcocoa_release(example->wraps);
    libcocoa_release(example->autorepeat);
    libcocoa_release(example->double_step);
    libcocoa_release(example->limit);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Quantity", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
