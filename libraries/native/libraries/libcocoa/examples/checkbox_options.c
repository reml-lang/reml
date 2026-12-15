#include <libcocoa/box.h>
#include <libcocoa/interface.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref checkbox;
    libcocoa_ref message;
    libcocoa_ref dim;
    libcocoa_ref compact;
    libcocoa_ref reset;
    libcocoa_ref print_heading;
    libcocoa_ref wide_margins;
    libcocoa_ref box;
    libcocoa_ref heading_below;
} Example;

static void update_details(void *context)
{
    Example *example = context;
    libcocoa_view_set_hidden(example->message, !libcocoa_checkbox_checked(example->checkbox));
}

static void update_opacity(void *context)
{
    Example *example = context;
    libcocoa_view_set_opacity(example->message, libcocoa_checkbox_checked(example->dim) ? 0.5 : 1);
}

static void reset_options(void *context)
{
    Example *example = context;
    libcocoa_checkbox_set_checked(example->checkbox, false);
    libcocoa_checkbox_set_checked(example->dim, false);
    update_details(example);
    update_opacity(example);
}

static void change_size(void *context)
{
    Example *example = context;
    libcocoa_control_size size = libcocoa_checkbox_checked(example->compact)
        ? LIBCOCOA_CONTROL_SIZE_SMALL : LIBCOCOA_CONTROL_SIZE_REGULAR;
    libcocoa_control_set_size(example->checkbox, size);
    libcocoa_control_set_size(example->dim, size);
    libcocoa_control_set_size(example->reset, size);
}

static void update_heading_below(void *context)
{
    Example *example = context;
    bool checked = libcocoa_checkbox_checked(example->heading_below);
    libcocoa_box_set_title_position(example->box, checked ? LIBCOCOA_BOX_TITLE_AT_BOTTOM : LIBCOCOA_BOX_TITLE_AT_TOP);
}

static void update_wide_margins(void *context)
{
    Example *example = context;
    bool checked = libcocoa_checkbox_checked(example->wide_margins);
    libcocoa_box_set_content_margins(example->box, checked ? 20 : 5, checked ? 12 : 5);
}

static void update_print_heading(void *context)
{
    Example *example = context;
    bool checked = libcocoa_checkbox_checked(example->print_heading);
    libcocoa_box_set_title(example->box, checked ? "Print Layout Options" : "Preview Options");
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 500, 264, "Checkbox Options");
    example->checkbox = libcocoa_control_checkbox("Show Details", false, update_details, example);
    example->message = libcocoa_control_label("Page layout: Portrait");
    example->dim = libcocoa_control_checkbox("Dim Details", false, update_opacity, example);
    example->reset = libcocoa_control_button("Reset Options", reset_options, example);
    example->compact = libcocoa_control_checkbox("Compact Controls", false, change_size, example);
    example->print_heading = libcocoa_control_checkbox("Print Heading", false, update_print_heading, example);
    example->wide_margins = libcocoa_control_checkbox("Wide Margins", false, update_wide_margins, example);
    example->heading_below = libcocoa_control_checkbox("Heading Below", false, update_heading_below, example);
    if (!example->window || !example->checkbox || !example->message || !example->dim ||
        !example->reset || !example->compact || !example->heading_below || !example->wide_margins || !example->print_heading) {
        fputs("Could not create the checkbox window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    const libcocoa_ref heading_options[] = {example->heading_below, example->wide_margins, example->print_heading};
    libcocoa_ref options = libcocoa_stack_create(false, 12, heading_options, 3);
    const libcocoa_ref controls[] = {example->compact, example->checkbox, example->dim, example->message, example->reset, options};
    update_details(example);
    libcocoa_ref stack = libcocoa_stack_create(true, 8, controls, 6);
    libcocoa_release(options);
    example->box = libcocoa_box_create("Preview Options", NULL);
    update_wide_margins(example);
    if (!libcocoa_view_attach_inset(stack, libcocoa_box_content(example->box), 8, 8, 8, 8) ||
        !libcocoa_view_attach_inset(example->box, libcocoa_window_content(example->window), 12, 12, 12, 12)) {
        fputs("Could not place the options group.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_window_set_default_button(example->window, example->reset);
    libcocoa_release(stack);
    libcocoa_window_minimum(example->window, 435, 245);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_checkbox_clear_callback(example->checkbox);
    libcocoa_release(example->window);
    libcocoa_release(example->box);
    libcocoa_release(example->checkbox);
    libcocoa_release(example->message);
    libcocoa_release(example->dim);
    libcocoa_release(example->compact);
    libcocoa_release(example->reset);
    libcocoa_release(example->print_heading);
    libcocoa_release(example->wide_margins);
    libcocoa_release(example->heading_below);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Checkbox Options", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
