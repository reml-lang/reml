#include <libcocoa/file_info.h>
#include <libcocoa/interface.h>
#include <libcocoa/windows.h>

#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    const char *path;
    libcocoa_ref window;
    libcocoa_ref url;
    libcocoa_ref label;
} Example;

static void show_info(Example *example, const char *detail)
{
    if (example->label) {
        libcocoa_control_text(example->label, detail);
    } else {
        libcocoa_window_set_subtitle(example->window, detail);
    }
}

static void refresh(void *context)
{
    Example *example = context;
    libcocoa_file_info info;
    if (!libcocoa_file_read_info(example->url, &info)) {
        show_info(example, "File unavailable");
    } else if (info.kind == LIBCOCOA_FILE_REGULAR) {
        char detail[64];
        snprintf(detail, sizeof(detail), "File · %" PRIu64 " bytes", info.size_bytes);
        show_info(example, detail);
    } else {
        show_info(example, info.kind == LIBCOCOA_FILE_DIRECTORY ? "Folder" : "Other file type");
    }
}

static void start(void *context)
{
    Example *example = context;
    libcocoa_ref path = libcocoa_string_from_utf8(example->path);
    example->url = path ? libcocoa_retain(libcocoa_url_from_path(path)) : NULL;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 320, 110, "File Details");
    libcocoa_ref button = libcocoa_control_button("Refresh", refresh, example);
    if (!example->url || !button ||
        !libcocoa_window_set_represented_file(example->window, example->url)) {
        fputs("Could not create the file details window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    if (!libcocoa_window_set_subtitle(example->window, NULL)) {
        example->label = libcocoa_control_label("");
        if (!example->label) {
            fputs("Could not create the file details label.\n", stderr);
            exit(EXIT_FAILURE);
        }
    }
    refresh(example);
    libcocoa_window_layout(example->window, button, example->label, 12, 8);
    libcocoa_release(button);
    libcocoa_window_minimum(example->window, 180, 90);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->url);
    libcocoa_release(example->label);
}

int main(int argc, char **argv)
{
    if (argc != 2 || !argv[1][0]) {
        fputs("Usage: file_details PATH\n", stderr);
        return EXIT_FAILURE;
    }
    Example example = {.path = argv[1]};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit File Details", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
