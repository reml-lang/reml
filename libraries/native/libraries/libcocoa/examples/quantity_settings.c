#include <libcocoa/interface.h>
#include <libcocoa/preferences.h>
#include <libcocoa/stepper.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    const char *domain;
    int saved_quantity;
    libcocoa_ref window;
    libcocoa_ref stepper;
    libcocoa_ref label;
} Example;

static const char quantity_key[] = "quantity";

static int load_quantity(const char *domain)
{
    libcocoa_ref stored = libcocoa_preferences_copy_string(domain, quantity_key);
    const char *text = libcocoa_string_utf8(stored);
    char *end = NULL;
    long value = text ? strtol(text, &end, 10) : 0;
    bool valid = end && !*end && value >= 1 && value <= 5;
    libcocoa_release(stored);
    return valid ? (int)value : 2;
}

static void update(void *context)
{
    Example *example = context;
    int quantity = (int)libcocoa_stepper_value(example->stepper);
    char text[48];
    snprintf(text, sizeof(text), "Quantity: %d", quantity);
    libcocoa_control_text(example->label, text);
    libcocoa_window_set_document_edited(example->window, quantity != example->saved_quantity);
}

static void save(void *context)
{
    Example *example = context;
    int quantity = (int)libcocoa_stepper_value(example->stepper);
    char text[16];
    snprintf(text, sizeof(text), "%d", quantity);
    if (libcocoa_preferences_set_string(example->domain, quantity_key, text)) {
        example->saved_quantity = quantity;
        update(example);
    } else {
        fputs("Could not save the quantity setting.\n", stderr);
    }
}

static void start(void *context)
{
    Example *example = context;
    example->saved_quantity = load_quantity(example->domain);
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 280, 100, "Quantity Settings");
    example->stepper = libcocoa_stepper_create(1, 5, example->saved_quantity, 1);
    example->label = libcocoa_control_label("");
    libcocoa_ref button = libcocoa_control_button("Save", save, example);
    if (!example->window || !example->label || !button ||
        !libcocoa_stepper_set_callback(example->stepper, update, example)) {
        fputs("Could not create the settings window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    update(example);
    const libcocoa_ref controls[] = {example->label, example->stepper, button};
    libcocoa_ref row = libcocoa_stack_create(false, 10, controls, 3);
    libcocoa_window_layout(example->window, row, NULL, 12, 8);
    libcocoa_release(row);
    libcocoa_release(button);
    libcocoa_window_minimum(example->window, 230, 80);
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
}

int main(int argc, char **argv)
{
    if (argc > 2 || (argc == 2 && !argv[1][0])) {
        fputs("Usage: quantity_settings [PREFERENCES_DOMAIN]\n", stderr);
        return EXIT_FAILURE;
    }
    Example example = {.domain = argc == 2 ? argv[1] : "org.libcocoa.example.quantity"};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Quantity Settings", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
