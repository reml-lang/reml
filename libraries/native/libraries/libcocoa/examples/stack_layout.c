#include <libcocoa/interface.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref stack;
    libcocoa_ref heading;
    libcocoa_ref gap;
    libcocoa_ref center;
    libcocoa_ref heading_last;
    libcocoa_ref insert_pickup;
    libcocoa_ref pickup_row;
    libcocoa_ref order_label;
    libcocoa_ref read_order;
    libcocoa_ref padding;
    libcocoa_ref equal_heights;
    libcocoa_ref align_text;
    libcocoa_ref status_row;
    bool pickup_visible;
} Example;

static void change_gap(void *context)
{
    Example *example = context;
    double points = libcocoa_checkbox_checked(example->gap) ? 26 : LIBCOCOA_STACK_DEFAULT_SPACING;
    libcocoa_stack_set_spacing_after(example->stack, example->heading, points);
}

static void change_alignment(void *context)
{
    Example *example = context;
    libcocoa_stack_set_alignment(example->stack, libcocoa_checkbox_checked(example->center)
        ? LIBCOCOA_STACK_ALIGN_CENTER : LIBCOCOA_STACK_ALIGN_START);
}

static void move_heading(void *context)
{
    Example *example = context;
    size_t last = example->pickup_visible ? 3 : 2;
    size_t index = libcocoa_checkbox_checked(example->heading_last) ? last : 0;
    libcocoa_stack_move_view(example->stack, example->heading, index);
}

static void toggle_pickup(void *context)
{
    Example *example = context;
    bool showing = libcocoa_checkbox_checked(example->insert_pickup);
    bool changed = showing
        ? libcocoa_stack_insert_view(example->stack, example->pickup_row, 1)
        : libcocoa_stack_remove_view(example->stack, example->pickup_row);
    if (changed) {
        example->pickup_visible = showing;
    } else {
        libcocoa_checkbox_set_checked(example->insert_pickup, example->pickup_visible);
    }
}

static void show_order(void *context)
{
    Example *example = context;
    libcocoa_ref rows = libcocoa_stack_copy_arranged_views(example->stack);
    size_t count = libcocoa_array_count(rows);
    char summary[80];
    if (count) {
        bool heading_first = libcocoa_array_at(rows, 0) == example->heading;
        snprintf(summary, sizeof(summary), "%zu rows · %s first", count, heading_first ? "heading" : "details");
    } else {
        snprintf(summary, sizeof(summary), "No rows");
    }
    libcocoa_control_text(example->order_label, summary);
    libcocoa_release(rows);
}

static void change_padding(void *context)
{
    Example *example = context;
    double padding = libcocoa_checkbox_checked(example->padding) ? 16 : 0;
    libcocoa_stack_set_padding(example->stack, padding, padding, padding, padding);
}

static void change_distribution(void *context)
{
    Example *example = context;
    libcocoa_stack_set_distribution(example->stack, libcocoa_checkbox_checked(example->equal_heights)
        ? LIBCOCOA_STACK_DISTRIBUTE_EQUAL_SIZE : LIBCOCOA_STACK_DISTRIBUTE_FILL);
}

static void change_baseline(void *context)
{
    Example *example = context;
    libcocoa_stack_set_alignment(example->status_row, libcocoa_checkbox_checked(example->align_text)
        ? LIBCOCOA_STACK_ALIGN_FIRST_BASELINE : LIBCOCOA_STACK_ALIGN_CENTER);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 435, 320, "Stack Layout");
    example->heading = libcocoa_control_label("Shipment Details");
    libcocoa_ref detail = libcocoa_control_label("Packing items for the afternoon pickup.");
    libcocoa_ref footer = libcocoa_control_label("Tracking updates appear here.");
    example->gap = libcocoa_control_checkbox("Space After Heading", false, change_gap, example);
    example->center = libcocoa_control_checkbox("Center Rows", false, change_alignment, example);
    example->heading_last = libcocoa_control_checkbox("Heading Last", false, move_heading, example);
    example->insert_pickup = libcocoa_control_checkbox("Show Pickup Window", false, toggle_pickup, example);
    example->pickup_row = libcocoa_control_label("Pickup window: 2–4 PM");
    example->read_order = libcocoa_control_button("Read Row Order", show_order, example);
    example->order_label = libcocoa_control_label("");
    example->padding = libcocoa_control_checkbox("Pad Rows", false, change_padding, example);
    example->equal_heights = libcocoa_control_checkbox("Equal Heights", false, change_distribution, example);
    example->align_text = libcocoa_control_checkbox("Align Text Baselines", false, change_baseline, example);
    libcocoa_ref caption = libcocoa_control_label("Current order");
    if (!example->window || !example->heading || !detail || !footer || !example->gap || !example->center ||
        !example->heading_last || !example->insert_pickup || !example->pickup_row ||
        !example->read_order || !example->order_label || !example->padding ||
        !example->equal_heights || !example->align_text || !caption) {
        fputs("Could not create the stack layout window.\n", stderr);
        exit(EXIT_FAILURE);
    }

    const libcocoa_ref content[] = {example->heading, detail, footer};
    libcocoa_label_set_font_size(detail, 20);
    for (size_t i = 0; i < 3; ++i) {
        libcocoa_view_set_hugging_priority(content[i], LIBCOCOA_LAYOUT_VERTICAL, 250);
    }
    libcocoa_view_set_hugging_priority(example->pickup_row, LIBCOCOA_LAYOUT_VERTICAL, 250);
    example->stack = libcocoa_stack_create(true, 8, content, 3);
    libcocoa_stack_set_distribution(example->stack, LIBCOCOA_STACK_DISTRIBUTE_FILL);
    const libcocoa_ref choices[] = {example->gap, example->center, example->heading_last};
    libcocoa_ref options = libcocoa_stack_create(false, 8, choices, 3);
    const libcocoa_ref actions[] = {example->insert_pickup, example->read_order};
    libcocoa_ref buttons = libcocoa_stack_create(false, 8, actions, 2);
    const libcocoa_ref layout_choices[] = {example->padding, example->equal_heights, example->align_text};
    libcocoa_ref layout_options = libcocoa_stack_create(false, 8, layout_choices, 3);
    libcocoa_label_set_font_size(example->order_label, 22);
    const libcocoa_ref status[] = {caption, example->order_label};
    example->status_row = libcocoa_stack_create(false, 8, status, 2);
    libcocoa_release(caption);
    const libcocoa_ref rows[] = {options, buttons, layout_options, example->status_row};
    libcocoa_ref body = libcocoa_stack_create(true, 8, rows, 4);
    show_order(example);
    libcocoa_window_layout(example->window, body, NULL, 16, 0);
    libcocoa_view_attach_inset(example->stack, libcocoa_window_content(example->window), 154, 16, 16, 16);
    libcocoa_window_minimum(example->window, 390, 320);
    libcocoa_release(body);
    libcocoa_release(options);
    libcocoa_release(buttons);
    libcocoa_release(layout_options);
    libcocoa_release(detail);
    libcocoa_release(footer);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->stack);
    libcocoa_release(example->heading);
    libcocoa_release(example->gap);
    libcocoa_release(example->center);
    libcocoa_release(example->heading_last);
    libcocoa_release(example->insert_pickup);
    libcocoa_release(example->pickup_row);
    libcocoa_release(example->order_label);
    libcocoa_release(example->read_order);
    libcocoa_release(example->padding);
    libcocoa_release(example->equal_heights);
    libcocoa_release(example->align_text);
    libcocoa_release(example->status_row);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Stack Layout", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
