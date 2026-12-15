#include <libcocoa/interface.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref status;
} Example;

static void toggle_zoom(void *context)
{
    Example *example = context;
    bool zoomed = !libcocoa_window_zoomed(example->window);
    if (libcocoa_window_set_zoomed(example->window, zoomed)) {
        libcocoa_control_text(example->status, zoomed ? "Standard size" : "User size");
    }
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 320, 160, "Window Zoom");
    example->status = libcocoa_control_label("User size");
    libcocoa_ref button = libcocoa_control_button("Toggle Zoom", toggle_zoom, example);
    if (!example->window || !example->status || !button) {
        fputs("Could not create the zoom controls.\n", stderr);
        exit(EXIT_FAILURE);
    }
    const libcocoa_ref controls[] = {button, example->status};
    libcocoa_ref row = libcocoa_stack_create(false, 8, controls, 2);
    libcocoa_window_layout(example->window, row, NULL, 12, 8);
    libcocoa_release(row);
    libcocoa_release(button);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->status);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Window Zoom", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
