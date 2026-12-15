#include <libcocoa/appkit/control.h>
#include <libcocoa/interface.h>
#include <libcocoa/text_editor.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref scroll;
    libcocoa_ref editor;
    libcocoa_ref replacement;
} Example;

static void undo(void *context)
{
    Example *example = context;
    libcocoa_text_editor_undo(example->editor);
}

static void redo(void *context)
{
    Example *example = context;
    libcocoa_text_editor_redo(example->editor);
}

static void find_text(void *context)
{
    Example *example = context;
    libcocoa_text_editor_show_find_bar(example->editor);
}

static void replace_selection(void *context)
{
    Example *example = context;
    if (libcocoa_window_focus_view(example->window, example->editor)) {
        libcocoa_ref value = (libcocoa_ref)NSControl_stringValue((id)example->replacement);
        libcocoa_text_editor_replace_selection(example->editor, libcocoa_string_utf8(value));
    }
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 610, 240, "Edit History");
    example->scroll = libcocoa_text_editor_create(&example->editor);
    libcocoa_ref undo_button = libcocoa_control_button("Undo", undo, example);
    libcocoa_ref redo_button = libcocoa_control_button("Redo", redo, example);
    libcocoa_ref find_button = libcocoa_control_button("Find", find_text, example);
    example->replacement = libcocoa_control_entry("Replacement Text", 140);
    libcocoa_ref replace_button = libcocoa_control_button("Replace Selection", replace_selection, example);
    if (!example->window || !example->scroll || !undo_button || !redo_button || !find_button ||
        !example->replacement || !replace_button) {
        fputs("Could not create the text editor.\n", stderr);
        exit(EXIT_FAILURE);
    }
    const libcocoa_ref buttons[] = {undo_button, redo_button, find_button, example->replacement, replace_button};
    libcocoa_ref toolbar = libcocoa_stack_create(false, 8, buttons, 5);
    libcocoa_window_layout(example->window, toolbar, example->scroll, 12, 8);
    libcocoa_release(toolbar);
    libcocoa_release(undo_button);
    libcocoa_release(redo_button);
    libcocoa_release(find_button);
    libcocoa_release(replace_button);
    libcocoa_window_minimum(example->window, 540, 140);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
    libcocoa_window_focus_view(example->window, example->editor);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->scroll);
    libcocoa_release(example->replacement);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Edit History", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
