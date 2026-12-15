#include <libcocoa/interface.h>
#include <libcocoa/split_view.h>
#include <libcocoa/table_view.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <math.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref split;
    libcocoa_ref table;
    libcocoa_ref editor;
    libcocoa_ref wide;
    libcocoa_ref position;
    libcocoa_ref stack_panes;
    libcocoa_ref english;
    libcocoa_ref keep_list_size;
    libcocoa_ref hide_list;
} Example;

static const char *const rows[] = {"りんご", "梨", "Orange"};
static const char *const details[] = {
    "Apples are harvested in autumn.",
    "Pears can be crisp or soft.",
    "Oranges are a citrus fruit.",
};

static void show_details(void *context, ptrdiff_t row)
{
    Example *example = context;
    const char *text = row < 0 ? "Select a row to see its details." : details[row];
    libcocoa_text_log_write(example->editor, text, false);
}

static void show_position(void *context)
{
    Example *example = context;
    double fraction = libcocoa_split_view_divider_fraction(example->split);
    char text[64];
    if (isfinite(fraction)) {
        snprintf(text, sizeof(text), "Divider at %.0f%%", fraction * 100);
    } else {
        snprintf(text, sizeof(text), "Divider unavailable");
    }
    libcocoa_control_text(example->position, text);
}

static void center_divider(void *context)
{
    Example *example = context;
    libcocoa_split_view_set_divider_fraction(example->split, 0.5);
    show_position(context);
}

static void change_divider_style(void *context)
{
    Example *example = context;
    libcocoa_split_view_set_divider_style(example->split, libcocoa_checkbox_checked(example->wide)
        ? LIBCOCOA_SPLIT_DIVIDER_THICK : LIBCOCOA_SPLIT_DIVIDER_THIN);
    show_position(context);
}

static void change_orientation(void *context)
{
    Example *example = context;
    libcocoa_split_view_set_side_by_side(example->split, !libcocoa_checkbox_checked(example->stack_panes));
    show_position(context);
}

static void rename_items(void *context)
{
    Example *example = context;
    bool english = libcocoa_checkbox_checked(example->english);
    libcocoa_table_set_row_text(example->table, 0, english ? "Apple" : rows[0]);
    libcocoa_table_set_row_text(example->table, 1, english ? "Pear" : rows[1]);
}

static void update_holding_priority(void *context)
{
    Example *example = context;
    bool keep = libcocoa_checkbox_checked(example->keep_list_size);
    libcocoa_split_view_set_holding_priority(example->split, 0, keep ? 420 : 250);
}

static void report_list_state(void *context)
{
    Example *example = context;
    bool collapsed;
    if (libcocoa_split_view_get_pane_collapsed(example->split, 0, &collapsed)) {
        libcocoa_control_text(example->position, collapsed ? "List collapsed" : "List visible");
    }
}

static void change_list_visibility(void *context)
{
    Example *example = context;
    libcocoa_view_set_hidden(example->table, libcocoa_checkbox_checked(example->hide_list));
    report_list_state(example);
}

static void set_known_divider(void *context)
{
    Example *example = context;
    if (libcocoa_split_view_set_divider_position(example->split, 96)) {
        libcocoa_control_text(example->position, "Requested divider at 96 pt");
    } else {
        libcocoa_control_text(example->position, "96 pt unavailable");
    }
}

static void show_divider_range(void *context)
{
    Example *example = context;
    libcocoa_split_divider_range range;
    if (libcocoa_split_view_get_divider_range(example->split, &range)) {
        char text[96];
        snprintf(text, sizeof(text), "Divider travel %.0f to %.0f pt", range.minimum, range.maximum);
        libcocoa_control_text(example->position, text);
    } else {
        libcocoa_control_text(example->position, "Divider range unavailable");
    }
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 540, 260, "Split Details");
    example->table = libcocoa_table_create(rows, sizeof(rows) / sizeof(rows[0]));
    libcocoa_ref log = libcocoa_text_log("Item Details", 14, 10, &example->editor);
    example->split = libcocoa_split_view_create(example->table, log, true);
    example->wide = libcocoa_control_checkbox("Wide Divider", false, change_divider_style, example);
    example->stack_panes = libcocoa_control_checkbox("Stack Panes", false, change_orientation, example);
    example->english = libcocoa_control_checkbox("English Names", false, rename_items, example);
    example->keep_list_size = libcocoa_control_checkbox("Keep List Size", false, update_holding_priority, example);
    example->position = libcocoa_control_label("");
    example->hide_list = libcocoa_control_checkbox("Hide List", false, change_list_visibility, example);
    libcocoa_release(log);
    if (!example->window || !example->split || !example->wide || !example->position ||
        !example->stack_panes || !example->english || !example->keep_list_size || !example->hide_list) {
        fputs("Could not create the split window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_table_set_selection_callback(example->table, show_details, example);
    show_details(example, -1);
    libcocoa_ref button = libcocoa_control_button("Center Divider", center_divider, example);
    libcocoa_ref read = libcocoa_control_button("Read Divider", show_position, example);
    const libcocoa_ref controls[] = {button, read, example->position};
    libcocoa_ref toolbar = libcocoa_stack_create(false, 8, controls, 3);
    const libcocoa_ref toggles[] = {example->wide, example->stack_panes, example->english, example->keep_list_size};
    libcocoa_ref options = libcocoa_stack_create(false, 8, toggles, 4);
    libcocoa_ref state = libcocoa_control_button("Read Pane Status", report_list_state, example);
    libcocoa_ref exact = libcocoa_control_button("Set Divider to 96 pt", set_known_divider, example);
    libcocoa_ref range = libcocoa_control_button("Read Divider Range", show_divider_range, example);
    const libcocoa_ref pane_controls[] = {example->hide_list, state, exact, range};
    libcocoa_ref panes = libcocoa_stack_create(false, 8, pane_controls, 4);
    libcocoa_release(range);
    libcocoa_release(exact);
    const libcocoa_ref rows[] = {toolbar, options, panes};
    libcocoa_ref header = libcocoa_stack_create(true, 8, rows, 3);
    libcocoa_release(state);
    libcocoa_release(panes);
    libcocoa_window_layout(example->window, header, example->split, 12, 8);
    libcocoa_release(header);
    libcocoa_release(options);
    libcocoa_release(toolbar);
    libcocoa_release(button);
    libcocoa_release(read);
    libcocoa_window_center(example->window);
    libcocoa_window_set_frame_autosave_name(example->window, "SplitDetailsWindow");
    libcocoa_window_focus(example->window);
    libcocoa_split_view_set_autosave_name(example->split, "SplitDetails");
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_table_set_selection_callback(example->table, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->split);
    libcocoa_release(example->table);
    libcocoa_release(example->wide);
    libcocoa_release(example->stack_panes);
    libcocoa_release(example->english);
    libcocoa_release(example->keep_list_size);
    libcocoa_release(example->hide_list);
    libcocoa_release(example->position);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Split Details", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
