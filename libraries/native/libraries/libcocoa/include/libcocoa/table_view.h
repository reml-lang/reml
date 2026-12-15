#ifndef LIBCOCOA_TABLE_VIEW_H
#define LIBCOCOA_TABLE_VIEW_H

#include "color_well.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread, macOS 10.12+. Returns an owned scrollable single-column
 * view. It copies the UTF-8 rows; NULL rows is valid when count is zero.
 * Returns NULL for invalid input or if the view cannot be created. */
libcocoa_ref libcocoa_table_create(const char *const *rows, size_t count);

/* Copies a UTF-8 column title and displays the native header. Pass NULL or
 * an empty title to hide it. The header is initially hidden. Invalid input
 * leaves the header unchanged. */
bool libcocoa_table_set_column_title(libcocoa_ref table, const char *title);
typedef enum {
    LIBCOCOA_TABLE_STYLE_AUTOMATIC,
    LIBCOCOA_TABLE_STYLE_FULL_WIDTH,
    LIBCOCOA_TABLE_STYLE_INSET,
    LIBCOCOA_TABLE_STYLE_SOURCE_LIST,
    LIBCOCOA_TABLE_STYLE_PLAIN
} libcocoa_table_style;
/* Chooses the AppKit table style (macOS 11+). Invalid styles and older
 * systems return false. Keeps the existing data and selection. */
bool libcocoa_table_set_style(libcocoa_ref table, libcocoa_table_style style);
/* Sets a uniform row height in points. The height must be finite and at
 * least 1. AppKit may round the height for pixel alignment. */
bool libcocoa_table_set_row_height(libcocoa_ref table, double height);
/* Sets the finite nonnegative vertical gap between rows, in points.
 * Keeps horizontal spacing and the configured row height. */
bool libcocoa_table_set_row_spacing(libcocoa_ref table, double spacing);
/* Uses AppKit's alternating background colors when enabled. */
bool libcocoa_table_set_alternating_rows(libcocoa_ref table, bool enabled);
/* Shows or hides AppKit's selection highlight. Keeps selected indexes
 * and selection callbacks in place. */
bool libcocoa_table_set_selection_highlight(libcocoa_ref table, bool visible);
typedef enum {
    LIBCOCOA_TABLE_NO_SEPARATORS,
    LIBCOCOA_TABLE_SOLID_SEPARATORS,
    LIBCOCOA_TABLE_DASHED_SEPARATORS
} libcocoa_table_row_separators;
/* Configures horizontal separators using the table's native grid color. */
bool libcocoa_table_set_row_separators(libcocoa_ref table, libcocoa_table_row_separators style);

typedef void (*libcocoa_table_sort_callback)(void *context, bool ascending);
/* Enables sorting requests from the column header when it is visible.
 * The callback controls the order of the rows, for example by replacing
 * them. Keep context alive while registered. Pass NULL to remove sorting
 * and its indicator, including from inside the callback. */
bool libcocoa_table_set_sort_callback(libcocoa_ref table, libcocoa_table_sort_callback callback, void *context);

/* Copies the replacement rows and clears selection. If selection is
 * required, selects the first new row when present. NULL with count zero
 * empties the table. On failure the data and selection stay unchanged. */
bool libcocoa_table_replace_rows(libcocoa_ref table, const char *const *rows, size_t count);
/* Copies text for one row and refreshes that cell. The selection and
 * other rows stay in place. Invalid indexes or UTF-8 leave it unchanged. */
bool libcocoa_table_set_row_text(libcocoa_ref table, size_t row, const char *text);
/* Returns an owned immutable string from the zero-based row. It stays
 * valid after row replacement. Returns NULL for an invalid table or index. */
libcocoa_ref libcocoa_table_copy_row_text(libcocoa_ref table, size_t row);
/* Counts all data rows, including rows outside the viewport. Returns
 * zero for an empty or invalid table. */
size_t libcocoa_table_row_count(libcocoa_ref table);

/* Index of the last row added to the selection, or -1 if it is empty. */
ptrdiff_t libcocoa_table_selected_row(libcocoa_ref table);
/* Pass -1 to clear selection when the table allows it. An out-of-range row returns false and
 * leaves the selection unchanged. */
bool libcocoa_table_select_row(libcocoa_ref table, ptrdiff_t row);
/* Scrolls the zero-based row into view while preserving the selection.
 * Returns false for an invalid table or row. */
bool libcocoa_table_reveal_row(libcocoa_ref table, ptrdiff_t row);
typedef struct {
    size_t first;
    size_t count;
} libcocoa_table_row_range;
/* Returns the zero-based range of wholly or partially visible rows.
 * Invalid or empty tables return a range with first and count both zero. */
libcocoa_table_row_range libcocoa_table_visible_rows(libcocoa_ref table);
/* Enables AppKit's keyboard prefix matching against the table's UTF-8
 * rows. Existing mouse and programmatic selection still work. */
bool libcocoa_table_set_type_select(libcocoa_ref table, bool enabled);
/* Allows multiple selected rows. Disabling retains only the last selected
 * row. Tables start in single-selection mode. */
bool libcocoa_table_set_multiple_selection(libcocoa_ref table, bool allowed);
/* Replaces selection with the given row indexes. Duplicates collapse to
 * one row. Selecting several distinct rows requires multiple-selection
 * mode. Pass NULL and zero to clear when empty selection is allowed. */
bool libcocoa_table_select_rows(libcocoa_ref table, const size_t *rows, size_t count);
/* Returns the total selected count and copies up to capacity indexes in
 * ascending order. Pass NULL to read only the count. */
size_t libcocoa_table_selected_rows(libcocoa_ref table, size_t *rows, size_t capacity);
/* Returns an owned array of the selected UTF-8 strings in row order.
 * The immutable strings survive selection and data changes. Release the
 * array with libcocoa_release. An empty selection yields an empty array. */
libcocoa_ref libcocoa_table_copy_selected_texts(libcocoa_ref table);

typedef void (*libcocoa_table_selection_callback)(void *context, ptrdiff_t row);
/* Sets one main-thread callback for selection changes. The row is the last
 * selected index, or -1 when cleared. Keep context alive while registered.
 * A NULL callback removes the registration, including inside the callback. */
bool libcocoa_table_set_selection_callback(libcocoa_ref table,
                                          libcocoa_table_selection_callback callback, void *context);

typedef void (*libcocoa_table_activation_callback)(void *context, size_t row);
/* Handles double-clicks on data rows, using the clicked index. Keep context
 * alive while registered. Pass NULL to clear, including during the callback. */
bool libcocoa_table_set_activation_callback(libcocoa_ref table,
                                           libcocoa_table_activation_callback callback, void *context);

/* Main thread. Sets the sRGB RGBA color for enabled grid lines.
 * Pass NULL to restore AppKit's default color. */
bool libcocoa_table_set_grid_color(libcocoa_ref table, const libcocoa_rgba *color);

/* Main thread. Controls whether a populated table can be left without
 * a selection. If selection is required and no row is selected, selects
 * the first row when available. An empty table has no selection. */
bool libcocoa_table_set_empty_selection_allowed(libcocoa_ref table, bool allowed);

/* Main thread. Sets the sRGB RGBA row background. If alternating rows are enabled, AppKit supplies their colors.
 * Pass NULL to restore AppKit's default color. */
bool libcocoa_table_set_background_color(libcocoa_ref table, const libcocoa_rgba *color);

#ifdef __cplusplus
}
#endif

#endif
