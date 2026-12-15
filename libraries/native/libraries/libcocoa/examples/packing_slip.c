#include <libcocoa/grid_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref grid;
    libcocoa_ref north;
    libcocoa_ref south;
    libcocoa_ref alternate;
    libcocoa_ref align_quantity;
    libcocoa_ref add_shipping;
    libcocoa_ref shipping_first;
    libcocoa_ref add_code;
    libcocoa_ref code_last;
    libcocoa_ref center_values;
    libcocoa_ref align_text;
    bool code_visible;
    bool shipping_visible;
} Example;

static size_t value_column(const Example *example)
{
    return example->code_visible && !libcocoa_checkbox_checked(example->code_last) ? 2 : 1;
}

static void change_station(void *context)
{
    Example *example = context;
    libcocoa_ref station = libcocoa_checkbox_checked(example->alternate) ? example->south : example->north;
    libcocoa_grid_cell_set_view(example->grid, 2 + example->shipping_visible, value_column(example), station);
}

static void change_quantity_alignment(void *context)
{
    Example *example = context;
    libcocoa_grid_placement horizontal = libcocoa_checkbox_checked(example->align_quantity)
        ? LIBCOCOA_GRID_PLACEMENT_TRAILING : LIBCOCOA_GRID_PLACEMENT_INHERITED;
    libcocoa_grid_cell_set_placement(example->grid, 1 + example->shipping_visible, value_column(example),
        horizontal, LIBCOCOA_GRID_PLACEMENT_INHERITED);
}

static bool insert_shipping_row(Example *example)
{
    libcocoa_ref name = libcocoa_control_label("Shipping");
    libcocoa_ref carrier = libcocoa_control_label("Local courier");
    libcocoa_ref shipping[3] = {name};
    shipping[value_column(example)] = carrier;
    size_t row = libcocoa_checkbox_checked(example->shipping_first) ? 0 : 1;
    bool inserted = name && carrier && libcocoa_grid_insert_row(example->grid, row, shipping, 2 + example->code_visible);
    libcocoa_release(name);
    libcocoa_release(carrier);
    return inserted;
}

static void toggle_shipping_row(void *context)
{
    Example *example = context;
    bool show = libcocoa_checkbox_checked(example->add_shipping);
    size_t row = libcocoa_checkbox_checked(example->shipping_first) ? 0 : 1;
    bool changed = show ? insert_shipping_row(example) : libcocoa_grid_remove_row(example->grid, row);
    if (changed) {
        example->shipping_visible = show;
    } else {
        libcocoa_checkbox_set_checked(example->add_shipping, example->shipping_visible);
    }
}

static void move_shipping_row(void *context)
{
    Example *example = context;
    if (example->shipping_visible) {
        size_t destination = libcocoa_checkbox_checked(example->shipping_first) ? 0 : 1;
        libcocoa_grid_move_row(example->grid, 1 - destination, destination);
    }
}

static bool insert_code_column(Example *example)
{
    libcocoa_ref code = libcocoa_control_label("F-241");
    if (!code) {
        return false;
    }
    size_t item_row = example->shipping_visible && libcocoa_checkbox_checked(example->shipping_first) ? 1 : 0;
    libcocoa_ref cells[4] = {0};
    cells[item_row] = code;
    size_t column = libcocoa_checkbox_checked(example->code_last) ? 2 : 1;
    bool inserted = libcocoa_grid_insert_column(example->grid, column, cells, 3 + example->shipping_visible);
    libcocoa_release(code);
    return inserted;
}

static void toggle_code_column(void *context)
{
    Example *example = context;
    bool show = libcocoa_checkbox_checked(example->add_code);
    size_t column = libcocoa_checkbox_checked(example->code_last) ? 2 : 1;
    bool changed = show ? insert_code_column(example) : libcocoa_grid_remove_column(example->grid, column);
    if (changed) {
        example->code_visible = show;
    } else {
        libcocoa_checkbox_set_checked(example->add_code, example->code_visible);
    }
}

static void move_code_column(void *context)
{
    Example *example = context;
    if (example->code_visible) {
        size_t destination = libcocoa_checkbox_checked(example->code_last) ? 2 : 1;
        libcocoa_grid_move_column(example->grid, 3 - destination, destination);
    }
}

static libcocoa_ref create_summary(void)
{
    const libcocoa_ref cells[] = {
        libcocoa_control_label("Packing Summary"), libcocoa_control_label(""),
        libcocoa_control_label("Warehouse"), libcocoa_control_label("Afternoon pickup"),
    };
    libcocoa_ref summary = libcocoa_grid_create(2, 2, cells, 7, 16);
    if (summary) {
        bool ready = libcocoa_grid_cell_set_view(summary, 0, 1, NULL) &&
            libcocoa_grid_merge_row_cells(summary, 0, 0, 2) &&
            libcocoa_grid_cell_set_placement(summary, 0, 0, LIBCOCOA_GRID_PLACEMENT_CENTER,
                LIBCOCOA_GRID_PLACEMENT_INHERITED);
        if (!ready) {
            libcocoa_release(summary);
            summary = NULL;
        }
    }
    for (size_t i = 0; i < 4; ++i) {
        libcocoa_release(cells[i]);
    }
    return summary;
}

static void change_value_alignment(void *context)
{
    Example *example = context;
    libcocoa_grid_placement mode = libcocoa_checkbox_checked(example->center_values)
        ? LIBCOCOA_GRID_PLACEMENT_CENTER : LIBCOCOA_GRID_PLACEMENT_LEADING;
    libcocoa_grid_set_placement(example->grid, mode, LIBCOCOA_GRID_PLACEMENT_TRAILING);
}

static void change_baseline(void *context)
{
    Example *example = context;
    libcocoa_grid_baseline_alignment mode = libcocoa_checkbox_checked(example->align_text)
        ? LIBCOCOA_GRID_BASELINE_FIRST : LIBCOCOA_GRID_BASELINE_INHERITED;
    libcocoa_grid_row_set_baseline(example->grid, 1 + example->shipping_visible, mode);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 515, 345, "Packing Slip");
    example->north = libcocoa_control_label("North Dock");
    example->south = libcocoa_control_label("South Dock");
    example->alternate = libcocoa_control_checkbox("Use Alternate Station", false, change_station, example);
    example->align_quantity = libcocoa_control_checkbox("Align Quantity to End", false, change_quantity_alignment, example);
    example->add_shipping = libcocoa_control_checkbox("Show Shipping Method", false, toggle_shipping_row, example);
    example->shipping_first = libcocoa_control_checkbox("Shipping First", false, move_shipping_row, example);
    example->add_code = libcocoa_control_checkbox("Show Item Code", false, toggle_code_column, example);
    example->code_last = libcocoa_control_checkbox("Code After Item", false, move_code_column, example);
    example->center_values = libcocoa_control_checkbox("Center Values", false, change_value_alignment, example);
    example->align_text = libcocoa_control_checkbox("Align Quantity Baselines", false, change_baseline, example);
    const libcocoa_ref cells[] = {
        libcocoa_control_label("Item"), libcocoa_control_label("Replacement filter kit"),
        libcocoa_control_label("Quantity"), libcocoa_control_label("12"),
        libcocoa_control_label("Station"), example->north,
    };
    libcocoa_label_set_font_size(cells[3], 24);
    example->grid = libcocoa_grid_create(3, 2, cells, 10, 16);
    libcocoa_grid_column_set_width(example->grid, 1, 180);
    libcocoa_ref summary = create_summary();
    if (!example->window || !example->grid || !example->south || !example->alternate || !example->align_quantity ||
        !example->add_shipping || !example->shipping_first || !example->add_code || !example->code_last || !example->center_values || !example->align_text || !summary) {
        fputs("Could not create the packing slip.\n", stderr);
        exit(EXIT_FAILURE);
    }

    libcocoa_grid_column_set_placement(example->grid, 0, LIBCOCOA_GRID_PLACEMENT_LEADING);
    const libcocoa_ref choices[] = {example->alternate, example->align_quantity, example->center_values};
    libcocoa_ref options = libcocoa_stack_create(false, 8, choices, 3);
    const libcocoa_ref shipping_choices[] = {example->add_shipping, example->shipping_first, example->align_text};
    libcocoa_ref shipping_options = libcocoa_stack_create(false, 8, shipping_choices, 3);
    const libcocoa_ref code_choices[] = {example->add_code, example->code_last};
    libcocoa_ref code_options = libcocoa_stack_create(false, 8, code_choices, 2);
    const libcocoa_ref rows[] = {options, shipping_options, code_options, example->grid, summary};
    libcocoa_ref body = libcocoa_stack_create(true, 12, rows, 5);
    libcocoa_release(summary);
    libcocoa_window_layout(example->window, body, NULL, 20, 0);
    libcocoa_release(body);
    libcocoa_release(options);
    libcocoa_release(shipping_options);
    libcocoa_release(code_options);
    for (size_t i = 0; i < 5; ++i) {
        libcocoa_release(cells[i]);
    }
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_release(example->window);
    libcocoa_release(example->grid);
    libcocoa_release(example->north);
    libcocoa_release(example->south);
    libcocoa_release(example->alternate);
    libcocoa_release(example->align_quantity);
    libcocoa_release(example->add_shipping);
    libcocoa_release(example->shipping_first);
    libcocoa_release(example->add_code);
    libcocoa_release(example->code_last);
    libcocoa_release(example->center_values);
    libcocoa_release(example->align_text);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Packing Slip", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
