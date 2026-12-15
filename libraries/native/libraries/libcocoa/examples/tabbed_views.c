#include <libcocoa/interface.h>
#include <libcocoa/tab_view.h>
#include <libcocoa/table_view.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

typedef struct {
    libcocoa_ref window;
    libcocoa_ref tabs;
    libcocoa_ref status;
    libcocoa_ref long_labels;
    libcocoa_ref bottom;
    libcocoa_ref add_preview;
    libcocoa_ref close_preview;
    libcocoa_ref compact;
    libcocoa_ref truncate;
} Example;

static void show_tab(void *context, size_t index)
{
    Example *example = context;
    const char *const labels[] = {"Items selected", "Notes selected", "Preview selected"};
    if (index < sizeof(labels) / sizeof(labels[0])) libcocoa_control_text(example->status, labels[index]);
}

static void rename_tabs(void *context)
{
    Example *example = context;
    bool descriptive = libcocoa_checkbox_checked(example->long_labels);
    libcocoa_tab_view_set_title(example->tabs, 0, descriptive ? "Fruit Inventory and Availability" : "Items");
    libcocoa_tab_view_set_title(example->tabs, 1, descriptive ? "Preparation and Storage Notes" : "Notes");
}

static void move_tabs(void *context)
{
    Example *example = context;
    libcocoa_tab_view_set_position(example->tabs, libcocoa_checkbox_checked(example->bottom) ?
        LIBCOCOA_TAB_POSITION_BOTTOM : LIBCOCOA_TAB_POSITION_TOP);
}

static void add_preview(void *context)
{
    Example *example = context;
    libcocoa_ref content = libcocoa_control_label("Review the fruit list in the Items tab.");
    if (libcocoa_tab_view_append(example->tabs, (libcocoa_tab){"Preview", content})) {
        libcocoa_control_set_enabled(example->add_preview, false);
        libcocoa_control_set_enabled(example->close_preview, true);
    }
    libcocoa_release(content);
}

static void close_preview(void *context)
{
    Example *example = context;
    if (libcocoa_tab_view_remove(example->tabs, 2)) {
        libcocoa_control_set_enabled(example->add_preview, true);
        libcocoa_control_set_enabled(example->close_preview, false);
        if (libcocoa_tab_view_selected_index(example->tabs) < 0) {
            libcocoa_tab_view_select(example->tabs, 0);
        }
    }
}

static void update_truncate(void *context)
{
    Example *example = context;
    libcocoa_tab_view_set_truncates_labels(example->tabs, libcocoa_checkbox_checked(example->truncate));
}

static void update_compact(void *context)
{
    Example *example = context;
    libcocoa_tab_view_set_size(example->tabs, libcocoa_checkbox_checked(example->compact) ? LIBCOCOA_CONTROL_SIZE_SMALL : LIBCOCOA_CONTROL_SIZE_REGULAR);
}

static void start(void *context)
{
    Example *example = context;
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 530, 260, "Tabbed Views");
    const char *const names[] = {"りんご", "Pear", "Orange"};
    libcocoa_ref rows = libcocoa_table_create(names, sizeof(names) / sizeof(names[0]));
    libcocoa_ref editor = NULL;
    libcocoa_ref notes = libcocoa_text_log("Notes", 14, 10, &editor);
    const libcocoa_tab tabs[] = {{"Items", rows}, {"Notes", notes}};
    example->tabs = libcocoa_tab_view_create(tabs, sizeof(tabs) / sizeof(tabs[0]));
    example->status = libcocoa_control_label("");
    example->long_labels = libcocoa_control_checkbox("Long Tab Titles", false, rename_tabs, example);
    example->bottom = libcocoa_control_checkbox("Tabs Below", false, move_tabs, example);
    example->add_preview = libcocoa_control_button("Add Preview", add_preview, example);

    example->close_preview = libcocoa_control_button("Close Preview", close_preview, example);
    example->compact = libcocoa_control_checkbox("Compact Tabs", false, update_compact, example);
    example->truncate = libcocoa_control_checkbox("Shorten Tab Labels", false, update_truncate, example);
    libcocoa_control_set_enabled(example->close_preview, false);
    libcocoa_release(rows);
    libcocoa_release(notes);
    if (!example->window || !example->tabs || !example->status || !example->long_labels || !example->bottom ||
        !example->add_preview || !example->close_preview || !example->truncate || !example->compact ||
        !libcocoa_tab_view_set_selection_callback(example->tabs, show_tab, example)) {
        fputs("Could not create the tabbed window.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_text_log_write(editor, "Notes are retained when switching tabs.", false);
    show_tab(example, 0);
    update_compact(example);
    update_truncate(example);
    const libcocoa_ref controls[] = {example->status, example->long_labels, example->bottom};
    libcocoa_ref toolbar = libcocoa_stack_create(false, 12, controls, 3);
    const libcocoa_ref actions[] = {example->add_preview, example->close_preview, example->truncate, example->compact};
    libcocoa_ref buttons = libcocoa_stack_create(false, 8, actions, 4);
    const libcocoa_ref rows_of_controls[] = {toolbar, buttons};
    libcocoa_ref header = libcocoa_stack_create(true, 8, rows_of_controls, 2);
    libcocoa_window_layout(example->window, header, example->tabs, 12, 8);
    libcocoa_release(header);
    libcocoa_release(buttons);
    libcocoa_release(toolbar);
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context)
{
    Example *example = context;
    libcocoa_tab_view_set_selection_callback(example->tabs, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->tabs);
    libcocoa_release(example->status);
    libcocoa_release(example->long_labels);
    libcocoa_release(example->bottom);
    libcocoa_release(example->add_preview);
    libcocoa_release(example->close_preview);
    libcocoa_release(example->compact);
    libcocoa_release(example->truncate);
}

int main(void)
{
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Tabbed Views", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
