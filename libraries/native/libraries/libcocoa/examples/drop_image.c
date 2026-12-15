#include <libcocoa/file_drop.h>
#include <libcocoa/image_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref area;
    libcocoa_ref preview;
} Example;

static bool preview_drop(void *context, libcocoa_ref urls)
{
    Example *example = context;
    const size_t count = libcocoa_array_count(urls);
    for (size_t index = 0; index < count; ++index) {
        if (libcocoa_image_view_set_file(example->preview, libcocoa_array_at(urls, index))) {
            return true;
        }
    }
    return false;
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 420, 300, "Drop Image");
    example->area = libcocoa_file_drop_view_create();
    example->preview = libcocoa_image_view_create();
    libcocoa_ref label = libcocoa_control_label("Drop an image file");
    if (!example->window || !example->area || !example->preview || !label ||
        !libcocoa_file_drop_view_set_callback(example->area, preview_drop, example)) {
        fputs("Could not create the file drop window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_view_attach_fill(example->preview, example->area);
    libcocoa_window_layout(example->window, label, example->area, 12, 8);
    libcocoa_release(label);
    libcocoa_window_minimum(example->window, 200, 120);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_file_drop_view_set_callback(example->area, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->area);
    libcocoa_release(example->preview);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Drop Image", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
