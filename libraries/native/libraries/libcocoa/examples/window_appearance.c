#include <libcocoa/interface.h>
#include <libcocoa/segmented_control.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref choices;
    libcocoa_ref shadow;
    libcocoa_ref tint;
    libcocoa_ref hide_title;
    libcocoa_ref full_size;
    libcocoa_ref clear_titlebar;
    libcocoa_ref separator;
    libcocoa_ref pin;
    libcocoa_ref drag_background;
} Example;

static void change(void *context)
{
    Example *example = context;
    const libcocoa_window_appearance modes[] = {
        LIBCOCOA_APPEARANCE_SYSTEM, LIBCOCOA_APPEARANCE_LIGHT, LIBCOCOA_APPEARANCE_DARK,
    };
    long index = libcocoa_segmented_control_selection(example->choices);
    const char *const titles[] = {"Window Appearance", "Window Appearance — Light", "Window Appearance — Dark"};
    if (index < 0 || (size_t)index >= sizeof(modes) / sizeof(modes[0])) return;
    if (libcocoa_window_set_appearance(example->window, modes[index])) {
        libcocoa_window_set_title(example->window, titles[index]);
    } else {
        fputs("The selected appearance is unavailable.\n", stderr);
    }
}

static void change_shadow(void *context)
{
    Example *example = context;
    libcocoa_window_set_shadow(example->window, libcocoa_checkbox_checked(example->shadow));
}

static void change_tint(void *context)
{
    Example *example = context;
    libcocoa_rgba color = {0.34, 0.60, 0.65, 1};
    libcocoa_window_set_background_color(example->window,
        libcocoa_checkbox_checked(example->tint) ? &color : NULL);
}

static void change_title_visibility(void *context)
{
    Example *example = context;
    libcocoa_window_set_title_visible(example->window, !libcocoa_checkbox_checked(example->hide_title));
}

static void change_drag_background(void *context)
{
    Example *example = context;
    libcocoa_window_set_movable_by_background(example->window, libcocoa_checkbox_checked(example->drag_background));
}

static void change_pin(void *context)
{
    Example *example = context;
    libcocoa_window_set_movable(example->window, !libcocoa_checkbox_checked(example->pin));
}

static void move_right(void *context)
{
    Example *example = context;
    libcocoa_window_offset(example->window, 16, 0);
}

static void change_separator(void *context)
{
    Example *example = context;
    libcocoa_window_set_titlebar_separator(example->window, libcocoa_checkbox_checked(example->separator)
        ? LIBCOCOA_TITLEBAR_SEPARATOR_LINE : LIBCOCOA_TITLEBAR_SEPARATOR_AUTOMATIC);
}

static void change_clear_titlebar(void *context)
{
    Example *example = context;
    libcocoa_window_set_titlebar_transparent(example->window, libcocoa_checkbox_checked(example->clear_titlebar));
}

static void change_full_size(void *context)
{
    Example *example = context;
    libcocoa_window_set_full_size_content(example->window, libcocoa_checkbox_checked(example->full_size));
}

static void start(void *context)
{
    Example *example = context;
    const char *labels[] = {"System", "Light", "Dark"};
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 340, 320, "Window Appearance");
    example->choices = libcocoa_segmented_control_create(labels, 3);
    example->shadow = libcocoa_control_checkbox("Window Shadow", true, change_shadow, example);
    example->tint = libcocoa_control_checkbox("Tint Background", false, change_tint, example);
    example->hide_title = libcocoa_control_checkbox("Hide Title", false, change_title_visibility, example);
    example->drag_background = libcocoa_control_checkbox("Drag Background", false, change_drag_background, example);
    example->pin = libcocoa_control_checkbox("Pin Window", false, change_pin, example);
    libcocoa_ref shift = libcocoa_control_button("Move Right", move_right, example);
    example->separator = libcocoa_control_checkbox("Title Bar Line", false, change_separator, example);
    example->clear_titlebar = libcocoa_control_checkbox("Transparent Title Bar", false, change_clear_titlebar, example);
    example->full_size = libcocoa_control_checkbox("Extend Content", false, change_full_size, example);
    const libcocoa_ref controls[] = {example->full_size, example->clear_titlebar, example->separator, shift, example->pin, example->drag_background, example->choices, example->shadow, example->tint, example->hide_title};
    libcocoa_ref header = libcocoa_stack_create(true, 8, controls,
        sizeof(controls) / sizeof(controls[0]));
    if (!example->drag_background || !shift || !example->pin || !example->separator || !example->clear_titlebar || !example->full_size || !example->window || !example->shadow || !example->tint || !example->hide_title || !header ||
        !libcocoa_segmented_control_set_callback(example->choices, change, example)) {
        fputs("Could not create the appearance window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_ref background = libcocoa_view_create(0, 0, 0, 0);
    libcocoa_window_layout(example->window, header, background, 32, 8);
    libcocoa_release(background);
    libcocoa_release(header);
    libcocoa_release(shift);
    libcocoa_window_minimum(example->window, 280, 305);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_segmented_control_set_callback(example->choices, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->choices);
    libcocoa_release(example->shadow);
    libcocoa_release(example->tint);
    libcocoa_release(example->hide_title);
    libcocoa_release(example->full_size);
    libcocoa_release(example->clear_titlebar);
    libcocoa_release(example->separator);
    libcocoa_release(example->pin);
    libcocoa_release(example->drag_background);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Window Appearance", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
