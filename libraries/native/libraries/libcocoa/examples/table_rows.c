#include <libcocoa/interface.h>
#include <libcocoa/table_view.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const char *const rows[] = {
    "りんご", "Pear 🍐", "Orange", "Peach", "Plum", "Cherry", "Lemon", "Lime",
    "Grapefruit", "Mandarin", "Banana", "Pineapple", "Papaya", "Pomegranate",
    "Cantaloupe", "Watermelon", "Blueberry", "Strawberry", "Raspberry", "Blackberry",
};
static const char *const replacement[] = {"Kiwi", "Mango"};

typedef enum { ORIGINAL_ORDER, ASCENDING, DESCENDING } RowOrder;

typedef struct {
    libcocoa_ref window;
    libcocoa_ref table;
    libcocoa_ref visibleLabel;
    bool showingReplacement;
    RowOrder order;
    libcocoa_ref type_select;
} Example;

static int compareRows(const void *left, const void *right) {
    return strcmp(*(const char *const *)left, *(const char *const *)right);
}

static int compareRowsReversed(const void *left, const void *right) {
    return compareRows(right, left);
}

static void showRowCount(Example *example) {
    char status[64];
    snprintf(status, sizeof(status), "%zu rows", libcocoa_table_row_count(example->table));
    libcocoa_control_text(example->visibleLabel, status);
}

static bool showRows(Example *example, bool replaced, RowOrder order) {
    const char *const *source = replaced ? replacement : rows;
    size_t count = replaced ? sizeof(replacement) / sizeof(replacement[0]) : sizeof(rows) / sizeof(rows[0]);
    const char *next[sizeof(rows) / sizeof(rows[0])];
    memcpy(next, source, count * sizeof(next[0]));
    if (order != ORIGINAL_ORDER) {
        qsort(next, count, sizeof(next[0]), order == ASCENDING ? compareRows : compareRowsReversed);
    }
    if (!libcocoa_table_replace_rows(example->table, next, count)) return false;
    example->order = order;
    example->showingReplacement = replaced;
    if (example->visibleLabel) showRowCount(example);
    return true;
}

static void sortRows(void *context, bool ascending) {
    Example *example = context;
    showRows(example, example->showingReplacement, ascending ? ASCENDING : DESCENDING);
}

static void selectionChanged(void *context, ptrdiff_t row) {
    (void)context;
    printf("Selection changed: %td\n", row);
    fflush(stdout);
}

static void printRow(Example *example, size_t row, const char *prefix) {
    libcocoa_ref snapshot = libcocoa_table_copy_row_text(example->table, row);
    const char *text = snapshot ? libcocoa_string_utf8(snapshot) : NULL;
    if (text) printf("%s %zu: %s\n", prefix, row, text);
    libcocoa_release(snapshot);
}

static void activateRow(void *context, size_t row) {
    printRow(context, row, "Activated row");
    fflush(stdout);
}

static void printSelection(void *context) {
    Example *example = context;
    size_t selected[sizeof(rows) / sizeof(rows[0])];
    size_t capacity = sizeof(selected) / sizeof(selected[0]);
    libcocoa_table_selected_rows(example->table, selected, capacity);
    libcocoa_ref texts = libcocoa_table_copy_selected_texts(example->table);
    size_t count = texts ? libcocoa_array_count(texts) : 0;
    if (!texts) {
        fputs("Could not read the selection.\n", stderr);
    } else if (!count) {
        puts("No selection");
    } else {
        for (size_t i = 0; i < count && i < capacity; ++i) {
            libcocoa_ref item = libcocoa_array_at(texts, i);
            const char *text = libcocoa_string_utf8(item);
            if (text) printf("Row %zu: %s\n", selected[i], text);
        }
    }
    libcocoa_release(texts);
    fflush(stdout);
}

static void replaceRows(void *context) {
    Example *example = context;
    showRows(example, !example->showingReplacement, example->order);
}

static void revealLastRow(void *context) {
    Example *example = context;
    size_t total = libcocoa_table_row_count(example->table);
    if (total) libcocoa_table_reveal_row(example->table, (ptrdiff_t)(total - 1));
    libcocoa_table_row_range range = libcocoa_table_visible_rows(example->table);
    char status[80];
    if (range.count) {
        snprintf(status, sizeof(status), "Rows %zu to %zu of %zu", range.first + 1, range.first + range.count, total);
    } else {
        snprintf(status, sizeof(status), "No visible rows");
    }
    libcocoa_control_text(example->visibleLabel, status);
}

static void changeTypeSelect(void *context) {
    Example *example = context;
    libcocoa_table_set_type_select(example->table, libcocoa_checkbox_checked(example->type_select));
}

static void start(void *context) {
    Example *example = context;
    example->table = libcocoa_table_create(NULL, 0);
    if (example->table == NULL || !libcocoa_table_set_multiple_selection(example->table, true) ||
        !libcocoa_table_set_column_title(example->table, "Fruit") ||
        !libcocoa_table_set_sort_callback(example->table, sortRows, example) ||
        !showRows(example, false, ORIGINAL_ORDER)) {
        fputs("Could not create the table. macOS 10.12 or later is required.\n", stderr);
        exit(EXIT_FAILURE);
    }
    libcocoa_table_set_selection_callback(example->table, selectionChanged, NULL);
    libcocoa_table_set_activation_callback(example->table, activateRow, example);
    example->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 420, 220, "Table Rows");
    example->visibleLabel = libcocoa_control_label("");
    example->type_select = libcocoa_control_checkbox("Type to Select", true, changeTypeSelect, example);
    if (!example->type_select) exit(EXIT_FAILURE);
    changeTypeSelect(example);
    showRowCount(example);
    const libcocoa_ref buttons[] = {
        libcocoa_control_button("Print Selection", printSelection, example),
        libcocoa_control_button("Replace Rows", replaceRows, example),
        libcocoa_control_button("Last Row", revealLastRow, example),
    };
    libcocoa_ref toolbar = libcocoa_stack_create(false, 8, buttons, sizeof(buttons) / sizeof(buttons[0]));
    const libcocoa_ref status_items[] = {example->type_select, example->visibleLabel};
    libcocoa_ref status = libcocoa_stack_create(false, 8, status_items, 2);
    const libcocoa_ref header_items[] = {toolbar, status};
    libcocoa_ref header = libcocoa_stack_create(true, 6, header_items, 2);
    libcocoa_window_layout(example->window, header, example->table, 12, 8);
    libcocoa_release(header);
    libcocoa_release(status);
    libcocoa_release(toolbar);
    for (size_t i = 0; i < sizeof(buttons) / sizeof(buttons[0]); ++i) {
        libcocoa_release(buttons[i]);
    }
    libcocoa_window_center(example->window);
    libcocoa_window_focus(example->window);
}

static void shutdown(void *context) {
    Example *example = context;
    libcocoa_table_set_selection_callback(example->table, NULL, NULL);
    libcocoa_table_set_activation_callback(example->table, NULL, NULL);
    libcocoa_table_set_sort_callback(example->table, NULL, NULL);
    libcocoa_release(example->window);
    libcocoa_release(example->table);
    libcocoa_release(example->visibleLabel);
    libcocoa_release(example->type_select);
}

int main(void) {
    Example example = {0};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Table Rows", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &example,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
