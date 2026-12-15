#include <libcocoa/interface.h>
#include <libcocoa/table_view.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref table;
    libcocoa_ref roomy;
    libcocoa_ref stripes;
    libcocoa_ref separators;
    libcocoa_ref gaps;
    libcocoa_ref highlight;
    libcocoa_ref selected;
    libcocoa_ref inset;
    libcocoa_ref tint_paper;
    libcocoa_ref required;
    libcocoa_ref tint_lines;
} Example;

static void updateHeight(void *context)
{
    Example *example = context;
    libcocoa_table_set_row_height(example->table, libcocoa_checkbox_checked(example->roomy) ? 34 : 20);
}

static void updateStripes(void *context)
{
    Example *example = context;
    libcocoa_table_set_alternating_rows(example->table, libcocoa_checkbox_checked(example->stripes));
}

static void updateSeparators(void *context)
{
    Example *example = context;
    bool shown = libcocoa_checkbox_checked(example->separators);
    libcocoa_table_set_row_separators(example->table,
        shown ? LIBCOCOA_TABLE_SOLID_SEPARATORS : LIBCOCOA_TABLE_NO_SEPARATORS);
}

static void updateSpacing(void *context)
{
    Example *example = context;
    libcocoa_table_set_row_spacing(example->table, libcocoa_checkbox_checked(example->gaps) ? 6 : 0);
}

static void updateHighlight(void *context)
{
    Example *example = context;
    libcocoa_table_set_selection_highlight(example->table, libcocoa_checkbox_checked(example->highlight));
}

static void selectionChanged(void *context, ptrdiff_t row)
{
    Example *example = context;
    libcocoa_ref name = row < 0 ? NULL : libcocoa_table_copy_row_text(example->table, (size_t)row);
    const char *text = name ? libcocoa_string_utf8(name) : NULL;
    char summary[60];
    if (text) snprintf(summary, sizeof(summary), "Selected: %s", text);
    libcocoa_control_text(example->selected, text ? summary : "No selection");
    libcocoa_release(name);
}

static void updateStyle(void *context)
{
    Example *example = context;
    libcocoa_table_set_style(example->table, libcocoa_checkbox_checked(example->inset)
        ? LIBCOCOA_TABLE_STYLE_INSET : LIBCOCOA_TABLE_STYLE_FULL_WIDTH);
}

static void change_tint_lines(void *context)
{
    Example *example = context;
    const libcocoa_rgba color = {0.65, 0.31, 0.24, 1};
    libcocoa_table_set_grid_color(example->table, libcocoa_checkbox_checked(example->tint_lines) ? &color : NULL);
}

static void change_required(void *context)
{
    Example *example = context;
    bool required = libcocoa_checkbox_checked(example->required);
    libcocoa_table_set_empty_selection_allowed(example->table, !required);
}

static void change_tint_paper(void *context)
{
    Example *example = context;
    const libcocoa_rgba color = {0.93, 0.88, 0.69, 1};
    libcocoa_table_set_background_color(example->table, libcocoa_checkbox_checked(example->tint_paper) ? &color : NULL);
}

static void start(void *context)
{
    Example *example = context;
    const char *const rows[] = {"Mercury", "Venus", "Earth", "Mars", "Jupiter", "Saturn", "Uranus", "Neptune"};
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 540, 300, "Planet List");
    example->table = libcocoa_table_create(rows, sizeof(rows) / sizeof(rows[0]));
    example->roomy = libcocoa_control_checkbox("Roomy Rows", false, updateHeight, example);
    example->stripes = libcocoa_control_checkbox("Alternate Row Colors", true, updateStripes, example);
    example->separators = libcocoa_control_checkbox("Row Separators", false, updateSeparators, example);
    example->gaps = libcocoa_control_checkbox("Row Gaps", false, updateSpacing, example);
    example->highlight = libcocoa_control_checkbox("Highlight Selection", true, updateHighlight, example);
    example->tint_lines = libcocoa_control_checkbox("Tint Separators", false, change_tint_lines, example);
    example->required = libcocoa_control_checkbox("Require Selection", false, change_required, example);
    example->tint_paper = libcocoa_control_checkbox("Tint Rows", false, change_tint_paper, example);
    example->inset = libcocoa_control_checkbox("Inset Rows", false, updateStyle, example);
    example->selected = libcocoa_control_label("No selection");
    if (!example->tint_lines || !example->required || !example->tint_paper || !example->window || !example->table || !example->roomy || !example->stripes || !example->separators ||
        !example->gaps || !libcocoa_table_set_row_spacing(example->table, 0) ||
        !example->highlight || !example->selected ||
        !example->inset ||
        !libcocoa_table_set_selection_callback(example->table, selectionChanged, example) ||
        !libcocoa_table_set_column_title(example->table, "Planet") ||
        !libcocoa_table_set_row_height(example->table, 20) ||
        !libcocoa_table_set_alternating_rows(example->table, true)) {
        fputs("Could not create the planet list.\n", stderr);
        exit(EXIT_FAILURE);
    }
    if (!libcocoa_table_set_style(example->table, LIBCOCOA_TABLE_STYLE_FULL_WIDTH)) {
        libcocoa_control_set_enabled(example->inset, false);
    }
    const libcocoa_ref controls[] = {example->roomy, example->stripes, example->separators, example->gaps};
    libcocoa_ref toolbar = libcocoa_stack_create(false, 8, controls, sizeof(controls) / sizeof(controls[0]));
    const libcocoa_ref selection[] = {example->highlight, example->inset, example->selected};
    libcocoa_ref selection_bar = libcocoa_stack_create(false, 8, selection, 3);
    const libcocoa_ref extra_items[] = {example->tint_lines, example->required, example->tint_paper};
    libcocoa_ref extras = libcocoa_stack_create(false, 8, extra_items, sizeof(extra_items) / sizeof(extra_items[0]));
    const libcocoa_ref rows_of_controls[] = {toolbar, selection_bar, extras};
    libcocoa_ref header = libcocoa_stack_create(true, 8, rows_of_controls, 3);
    libcocoa_release(extras);
    libcocoa_window_layout(example->window, header, example->table, 12, 8);
    libcocoa_release(header);
    libcocoa_release(selection_bar);
    libcocoa_release(toolbar);
    libcocoa_window_minimum(example->window, 520, 200);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_table_set_selection_callback(example->table, NULL, NULL);
    libcocoa_release(example->roomy);
    libcocoa_release(example->stripes);
    libcocoa_release(example->separators);
    libcocoa_release(example->gaps);
    libcocoa_release(example->highlight);
    libcocoa_release(example->inset);
    libcocoa_release(example->tint_paper);
    libcocoa_release(example->required);
    libcocoa_release(example->tint_lines);
    libcocoa_release(example->selected);
    libcocoa_release(example->window);
    libcocoa_release(example->table);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Planet List", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
