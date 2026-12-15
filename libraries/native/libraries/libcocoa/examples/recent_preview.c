#include <libcocoa/image_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/popup_button.h>
#include <libcocoa/recent_documents.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    const char *path;
    libcocoa_ref window;
    libcocoa_ref view;
    libcocoa_ref history;
    libcocoa_ref choices;
} Example;

static bool show_file(Example *example, libcocoa_ref url)
{
    if (!url || !libcocoa_image_view_set_file(example->view, url)) {
        fputs("Could not load the image.\n", stderr);
        return false;
    }
    libcocoa_window_set_represented_file(example->window, url);
    libcocoa_recent_documents_note_file(url);
    return true;
}

static void reopen(void *context)
{
    Example *example = context;
    ptrdiff_t selected = libcocoa_popup_button_selected_index(example->choices);
    if (selected >= 0) {
        show_file(example, libcocoa_array_at(example->history, (size_t)selected));
    }
}

static libcocoa_ref create_toolbar(Example *example)
{
    size_t count = libcocoa_array_count(example->history);
    if (!count) {
        return libcocoa_control_label("No recent images");
    }
    const char **titles = calloc(count, sizeof(*titles));
    if (!titles) {
        return NULL;
    }
    for (size_t index = 0; index < count; ++index) {
        libcocoa_ref url = libcocoa_array_at(example->history, index);
        const char *name = libcocoa_string_utf8(libcocoa_url_path(url));
        titles[index] = name ? name : "(Unavailable)";
    }
    example->choices = libcocoa_popup_button_create(titles, count);
    free(titles);
    libcocoa_ref button = libcocoa_control_button("Reopen", reopen, example);
    libcocoa_ref toolbar = NULL;
    if (example->choices && button) {
        const libcocoa_ref items[] = {example->choices, button};
        toolbar = libcocoa_stack_create(false, 8, items, 2);
    }
    libcocoa_release(button);
    return toolbar;
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 560, 320, "Recent Images");
    example->view = libcocoa_image_view_create();
    if (!example->window || !example->view) {
        fputs("Could not create the image window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    if (example->path) {
        libcocoa_ref path = libcocoa_string_from_utf8(example->path);
        if (!show_file(example, path ? libcocoa_url_from_path(path) : NULL)) {
            exit(EXIT_FAILURE);
        }
    }
    example->history = libcocoa_recent_documents_copy();
    libcocoa_ref toolbar = create_toolbar(example);
    if (!toolbar) {
        fputs("Could not display recent images.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_window_layout(example->window, toolbar, example->view, 12, 8);
    libcocoa_release(toolbar);
    libcocoa_window_minimum(example->window, 280, 140);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->view);
    libcocoa_release(example->choices);
    libcocoa_release(example->history);
}

int main(int argc, char **argv)
{
    if (argc > 2 || (argc == 2 && !argv[1][0])) {
        fputs("Usage: recent_preview [IMAGE_PATH]\n", stderr);
        return EXIT_FAILURE;
    }
    Example example = {.path = argc == 2 ? argv[1] : NULL};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Recent Images", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
