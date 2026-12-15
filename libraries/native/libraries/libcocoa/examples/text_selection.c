#include <libcocoa/interface.h>
#include <libcocoa/text_editor.h>
#include <libcocoa/windows.h>

#include <CoreFoundation/CoreFoundation.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref scroll;
    libcocoa_ref editor;
    libcocoa_ref status;
} Example;

static void inspect(void *context)
{
    Example *example = context;
    libcocoa_text_range range;
    if (libcocoa_text_editor_selection(example->editor, &range)) {
        char text[96];
        snprintf(text, sizeof(text), "Position %zu · Length %zu (UTF-16)", range.location, range.length);
        libcocoa_control_text(example->status, text);
    }
}

static void move_to_start(void *context)
{
    Example *example = context;
    if (libcocoa_text_editor_select(example->editor, (libcocoa_text_range){0, 0})) {
        libcocoa_window_focus_view(example->window, example->editor);
        inspect(example);
    }
}

static void reveal_end(void *context)
{
    Example *example = context;
    libcocoa_ref text = libcocoa_text_editor_copy_text(example->editor);
    if (text) {
        size_t end = (size_t)CFStringGetLength((CFStringRef)text);
        libcocoa_text_editor_reveal_range(example->editor, (libcocoa_text_range){end, 0});
        libcocoa_release(text);
    }
}

static void preview_selection(void *context)
{
    Example *example = context;
    libcocoa_ref selected = libcocoa_text_editor_copy_selected_text(example->editor);
    const char *contents = libcocoa_string_utf8(selected);
    libcocoa_control_text(example->status, contents && *contents ? contents : "No selected text");
    libcocoa_release(selected);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 560, 240, "Text Selection");
    example->scroll = libcocoa_text_editor_create(&example->editor);
    example->status = libcocoa_control_label("");
    libcocoa_ref start_button = libcocoa_control_button("Start of Text", move_to_start, example);
    libcocoa_ref end_button = libcocoa_control_button("Show End", reveal_end, example);
    libcocoa_ref preview = libcocoa_control_button("Preview Selection", preview_selection, example);
    if (!preview || !end_button || !example->window || !example->scroll || !example->status || !start_button ||
        !libcocoa_text_editor_set_selection_callback(example->editor, inspect, example)) {
        fputs("Could not create the text selection window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    const libcocoa_ref controls[] = {start_button, end_button, preview, example->status};
    libcocoa_ref toolbar = libcocoa_stack_create(false, 8, controls, 4);
    libcocoa_window_layout(example->window, toolbar, example->scroll, 12, 8);
    libcocoa_release(toolbar);
    libcocoa_release(start_button);
    libcocoa_release(end_button);
    libcocoa_release(preview);
    libcocoa_window_minimum(example->window, 510, 140);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
    libcocoa_window_focus_view(example->window, example->editor);
    inspect(example);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_text_editor_set_selection_callback(example->editor, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->scroll);
    libcocoa_release(example->status);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Text Selection", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
