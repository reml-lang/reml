#include <libcocoa/entry.h>
#include <libcocoa/grid_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref grid;
    libcocoa_ref roomy;
    libcocoa_ref center_email;
    libcocoa_ref tall_email;
    libcocoa_ref wide_labels;
    libcocoa_ref column_padding;
    libcocoa_ref hide_labels;
} Example;

static void update_hide_labels(void *context)
{
    Example *example = context;
    libcocoa_grid_column_set_hidden(example->grid, 0, libcocoa_checkbox_checked(example->hide_labels));
}

static void update_column_padding(void *context)
{
    Example *example = context;
    bool padded = libcocoa_checkbox_checked(example->column_padding);
    libcocoa_grid_column_set_padding(example->grid, 1, padded ? 18 : 0, padded ? 6 : 0);
}

static void update_wide_labels(void *context)
{
    Example *example = context;
    libcocoa_grid_column_set_width(example->grid, 0, libcocoa_checkbox_checked(example->wide_labels) ? 139 : 0);
}

static void update_tall_email(void *context)
{
    Example *example = context;
    libcocoa_grid_row_set_height(example->grid, 1, libcocoa_checkbox_checked(example->tall_email) ? 55 : 0);
}

static void update_center_email(void *context)
{
    Example *example = context;
    libcocoa_grid_row_set_placement(example->grid, 1, libcocoa_checkbox_checked(example->center_email)
        ? LIBCOCOA_GRID_PLACEMENT_CENTER : LIBCOCOA_GRID_PLACEMENT_INHERITED);
}

static void update_roomy(void *context)
{
    Example *example = context;
    bool roomy = libcocoa_checkbox_checked(example->roomy);
    libcocoa_grid_set_spacing(example->grid, roomy ? 20 : 8, roomy ? 26 : 12);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 500, 265, "Contact Form Layout");
    const libcocoa_ref cells[] = {
        libcocoa_control_label("Name"), libcocoa_control_entry("Name", 165),
        libcocoa_control_label("Email address"), libcocoa_control_entry("Email address", 165),
    };
    example->grid = libcocoa_grid_create(2, 2, cells, 8, 12);
    libcocoa_entry_set_text(cells[1], "Aki");
    libcocoa_entry_set_text(cells[3], "a@b.example");
    libcocoa_view_set_accessibility_label(cells[1], "Name");
    libcocoa_view_set_accessibility_label(cells[3], "Email address");
    example->hide_labels = libcocoa_control_checkbox("Hide Labels", false, update_hide_labels, example);
    example->column_padding = libcocoa_control_checkbox("Space Around Fields", false, update_column_padding, example);
    example->wide_labels = libcocoa_control_checkbox("Wide Label Column", false, update_wide_labels, example);
    example->tall_email = libcocoa_control_checkbox("Tall Email Row", false, update_tall_email, example);
    example->center_email = libcocoa_control_checkbox("Center Email Vertically", false, update_center_email, example);
    example->roomy = libcocoa_control_checkbox("Roomy Layout", false, update_roomy, example);
    const libcocoa_ref controls[] = {
        example->roomy,
        example->center_email,
        example->tall_email,
        example->wide_labels,
        example->column_padding,
        example->hide_labels,
    };
    libcocoa_ref options = libcocoa_stack_create(true, 6, controls, sizeof(controls) / sizeof(controls[0]));
    const libcocoa_ref content[] = {example->grid, options};
    libcocoa_ref body = libcocoa_stack_create(false, 20, content, 2);
    if (!example->window || !body) {
        fputs("Could not create the form. macOS 10.12 or later is required.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_window_layout(example->window, body, NULL, 12, 0);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
    libcocoa_release(body);
    libcocoa_release(options);
    for (size_t index = 0; index < sizeof(cells) / sizeof(cells[0]); ++index) {
        libcocoa_release(cells[index]);
    }
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->grid);
    libcocoa_release(example->roomy);
    libcocoa_release(example->center_email);
    libcocoa_release(example->tall_email);
    libcocoa_release(example->wide_labels);
    libcocoa_release(example->column_padding);
    libcocoa_release(example->hide_labels);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Contact Form Layout", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
