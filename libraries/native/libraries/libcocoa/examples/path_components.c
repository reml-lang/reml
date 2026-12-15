#include <libcocoa/interface.h>
#include <libcocoa/path_control.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    const char *path;
    libcocoa_ref window;
    libcocoa_ref control;
    libcocoa_ref label;
    libcocoa_ref file;
    libcocoa_ref show_path;
    libcocoa_ref popup_path;
} Example;

static void show_component(void *context)
{
    Example *example = context;
    libcocoa_ref file = libcocoa_path_control_clicked_file(example->control);
    const char *path = libcocoa_string_utf8(libcocoa_url_path(file));
    if (path) {
        libcocoa_control_text(example->label, path);
    }
}

static void change_path(void *context)
{
    Example *example = context;
    bool shown = libcocoa_checkbox_checked(example->show_path);
    libcocoa_path_control_set_file(example->control, shown ? example->file : NULL);
    libcocoa_control_text(example->label, shown ? "Select a path component" : "");
}

static void change_style(void *context)
{
    Example *example = context;
    libcocoa_path_control_set_style(example->control, libcocoa_checkbox_checked(example->popup_path) ?
        LIBCOCOA_PATH_STYLE_POPUP : LIBCOCOA_PATH_STYLE_COMPONENTS);
}

static void start(void *context)
{
    Example *example = context;
    libcocoa_ref path = libcocoa_string_from_utf8(example->path);
    libcocoa_ref file = path ? libcocoa_url_from_path(path) : NULL;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 620, 120, "Path Components");
    example->control = libcocoa_path_control_create(file);
    example->label = libcocoa_control_label("Select a path component");
    example->file = libcocoa_retain(file);
    example->show_path = libcocoa_control_checkbox("Show Path", true, change_path, example);
    example->popup_path = libcocoa_control_checkbox("Path Menu", false, change_style, example);
    if (!file || !example->window || !example->label || !example->show_path ||
        !example->popup_path ||
        !libcocoa_path_control_set_placeholder(example->control, "No path selected") ||
        !libcocoa_path_control_set_callback(example->control, show_component, example)) {
        fputs("Could not create the path controls.\n", stderr);
        exit(EXIT_FAILURE);
    }
    const libcocoa_ref controls[] = {example->show_path, example->popup_path, example->label};
    libcocoa_ref header = libcocoa_stack_create(false, 8, controls, 3);
    libcocoa_window_layout(example->window, header, example->control, 12, 8);
    libcocoa_release(header);
    libcocoa_window_minimum(example->window, 390, 100);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_path_control_set_callback(example->control, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->control);
    libcocoa_release(example->label);
    libcocoa_release(example->file);
    libcocoa_release(example->show_path);
    libcocoa_release(example->popup_path);
}

int main(int argc, char **argv)
{
    if (argc != 2 || !argv[1][0]) {
        fputs("Usage: path_components PATH\n", stderr);
        return EXIT_FAILURE;
    }
    Example example = {.path = argv[1]};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Path Components", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
