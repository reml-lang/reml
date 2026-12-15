#include <libcocoa/interface.h>
#include <libcocoa/secure_entry.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref field;
    libcocoa_ref feedback;
    libcocoa_ref backup;
} Example;

static void check_entry(void *context)
{
    Example *example = context;
    const char *value = libcocoa_string_utf8(libcocoa_secure_entry_value(example->field));
    bool entered = value && *value;
    if (entered) {
        libcocoa_secure_entry_clear(example->field);
    }
    const char *prompt = libcocoa_checkbox_checked(example->backup) ? "Enter a backup code" : "Enter an access code";
    libcocoa_control_text(example->feedback, entered ? "Entry received and cleared" : prompt);
}

static void change_prompt(void *context)
{
    Example *example = context;
    libcocoa_secure_entry_set_placeholder(example->field,
        libcocoa_checkbox_checked(example->backup) ? "Backup Code" : "Access Code");
    libcocoa_control_text(example->feedback, "");
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 465, 110, "Masked Entry");
    example->field = libcocoa_secure_entry_create("Access Code", 170);
    example->feedback = libcocoa_control_label("");
    libcocoa_ref check = libcocoa_control_button("Check Entry", check_entry, example);
    example->backup = libcocoa_control_checkbox("Use Backup Code", false, change_prompt, example);
    if (!example->window || !example->field || !example->feedback || !check || !example->backup) {
        fputs("Could not create the entry window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    const libcocoa_ref controls[] = {example->field, check, example->backup};
    libcocoa_ref row = libcocoa_stack_create(false, 10, controls, 3);
    libcocoa_window_layout(example->window, row, example->feedback, 12, 8);
    libcocoa_release(row);
    libcocoa_release(check);
    libcocoa_window_minimum(example->window, 450, 90);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
    libcocoa_window_focus_view(example->window, example->field);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_secure_entry_clear(example->field);
    libcocoa_release(example->window);
    libcocoa_release(example->field);
    libcocoa_release(example->feedback);
    libcocoa_release(example->backup);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Masked Entry", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
