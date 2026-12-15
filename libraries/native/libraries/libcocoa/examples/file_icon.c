#include <libcocoa/image_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>
#include <libcocoa/workspace.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    const char *path;
    libcocoa_ref window;
} Example;

static void start(void *context)
{
    Example *example = context;
    libcocoa_ref path = libcocoa_string_from_utf8(example->path);
    libcocoa_ref url = path ? libcocoa_url_from_path(path) : NULL;
    libcocoa_ref icon = libcocoa_workspace_file_icon(url);
    libcocoa_ref view = libcocoa_image_view_create();
    if (!icon || !libcocoa_image_view_set_image(view, icon)) {
        fprintf(stderr, "Could not load the file icon: %s\n", example->path);
        libcocoa_release(view);
        exit(EXIT_FAILURE);
    }
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 180, 140, "File Icon");
    if (!libcocoa_window_set_represented_file(example->window, url) ||
        !libcocoa_view_attach_inset(view, libcocoa_window_content(example->window), 16, 16, 16, 16)) {
        fputs("Could not create the file icon window.\n", stderr);
        libcocoa_release(view);
        exit(EXIT_FAILURE);
    }
    libcocoa_release(view);
    libcocoa_window_minimum(example->window, 100, 100);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
}

int main(int argc, char **argv)
{
    if (argc != 2 || !argv[1][0]) {
        fputs("Usage: file_icon PATH\n", stderr);
        return EXIT_FAILURE;
    }
    Example example = {.path = argv[1]};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit File Icon", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
