#ifndef LIBCOCOA_GRID_VIEW_H
#define LIBCOCOA_GRID_VIEW_H

#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread, macOS 10.12+. Creates an owned grid and retains the views
 * in the row-major array of rows * columns elements. Each cell requires a
 * distinct detached view. Spacing is in points, finite and nonnegative.
 * On invalid input returns NULL without moving any views. */
libcocoa_ref libcocoa_grid_create(size_t rows, size_t columns, const libcocoa_ref *views,
                                  double row_spacing, double column_spacing);

/* Main thread, macOS 10.12+. Collapses a zero-based row and hides its
 * cells. The grid retains the cell views for restoration. */
bool libcocoa_grid_row_set_hidden(libcocoa_ref grid, size_t row, bool hidden);

/* Main thread, macOS 10.12+. Sets extra space before and after a zero-based
 * row. The top and bottom values are finite, nonnegative point distances. */
bool libcocoa_grid_row_set_padding(libcocoa_ref grid, size_t row, double top, double bottom);

typedef enum {
    LIBCOCOA_GRID_PLACEMENT_INHERITED = 0,
    LIBCOCOA_GRID_PLACEMENT_LEADING = 2,
    LIBCOCOA_GRID_PLACEMENT_TRAILING = 3,
    LIBCOCOA_GRID_PLACEMENT_CENTER = 4,
    LIBCOCOA_GRID_PLACEMENT_FILL = 5
} libcocoa_grid_placement;
/* Main thread, macOS 10.12+. Sets horizontal placement for a zero-based
 * column. INHERITED follows the grid's setting. Cell overrides still apply. */
bool libcocoa_grid_column_set_placement(libcocoa_ref grid, size_t column, libcocoa_grid_placement placement);

/* Main thread, macOS 10.12+. Collapses a zero-based column and retains
 * its cell views so they can be shown again. */
bool libcocoa_grid_column_set_hidden(libcocoa_ref grid, size_t column, bool hidden);

/* Main thread, macOS 10.12+. Sets extra space on the leading and
 * trailing sides of a zero-based column in finite, nonnegative points. */
bool libcocoa_grid_column_set_padding(libcocoa_ref grid, size_t column, double leading, double trailing);

/* Main thread, macOS 10.12+. Sets the width of a zero-based column
 * in finite, nonnegative points. Pass zero to fit the contents. */
bool libcocoa_grid_column_set_width(libcocoa_ref grid, size_t column, double width);

/* Main thread, macOS 10.12+. Sets the height of a zero-based row
 * in finite, nonnegative points. Pass zero to fit the contents. */
bool libcocoa_grid_row_set_height(libcocoa_ref grid, size_t row, double height);

/* Main thread, macOS 10.12+. Sets vertical placement for a zero-based
 * row. LEADING and TRAILING mean top and bottom respectively.
 * INHERITED follows the grid's setting. Cell overrides still apply. */
bool libcocoa_grid_row_set_placement(libcocoa_ref grid, size_t row, libcocoa_grid_placement placement);

/* Main thread, macOS 10.12+. Changes both gaps in finite, nonnegative
 * points. Extra padding on individual rows and columns is preserved. */
bool libcocoa_grid_set_spacing(libcocoa_ref grid, double row_spacing, double column_spacing);


/* Main thread, macOS 10.12+. Replaces the content of a zero-based cell,
 * detaches its previous view and retains the new view. Pass an unparented
 * view or NULL to clear the cell. The cell's placement settings are preserved. */
bool libcocoa_grid_cell_set_view(libcocoa_ref grid, size_t row, size_t column, libcocoa_ref view);


/* Main thread, macOS 10.12+. Overrides both axes of a zero-based cell.
 * INHERITED restores the corresponding row, column or grid setting. */
bool libcocoa_grid_cell_set_placement(libcocoa_ref grid, size_t row, size_t column,
                                      libcocoa_grid_placement horizontal, libcocoa_grid_placement vertical);


/* Main thread, macOS 10.12+. Inserts a row at a zero-based index. Supply
 * one detached view (or NULL for an empty cell) per existing column.
 * The grid retains the views. Invalid input leaves the grid untouched. */
bool libcocoa_grid_insert_row(libcocoa_ref grid, size_t row, const libcocoa_ref *views, size_t count);


/* Main thread, macOS 10.12+. Removes a zero-based row and its content.
 * Retain any content views before removal if they will be reused. */
bool libcocoa_grid_remove_row(libcocoa_ref grid, size_t row);


/* Main thread, macOS 10.12+. Moves a row and its cells to a zero-based
 * final position. Both indices must identify existing rows. */
bool libcocoa_grid_move_row(libcocoa_ref grid, size_t from, size_t to);


/* Main thread, macOS 10.12+. Inserts a column at a zero-based index.
 * Supply one detached view (or NULL for an empty cell) per existing row.
 * The grid retains the views. Invalid input leaves the grid untouched. */
bool libcocoa_grid_insert_column(libcocoa_ref grid, size_t column, const libcocoa_ref *views, size_t count);


/* Main thread, macOS 10.12+. Removes a zero-based column and its content.
 * Retain any content views before removal if they will be reused. */
bool libcocoa_grid_remove_column(libcocoa_ref grid, size_t column);


/* Main thread, macOS 10.12+. Moves a column and its cells to a zero-based
 * final position. Both indices must identify existing columns. */
bool libcocoa_grid_move_column(libcocoa_ref grid, size_t from, size_t to);


/* Main thread, macOS 10.12+. Expands a row's first selected cell across
 * count consecutive columns. The columns after the first must be empty,
 * and the range must not intersect another merged cell. */
bool libcocoa_grid_merge_row_cells(libcocoa_ref grid, size_t row, size_t column, size_t count);


/* Main thread, macOS 10.12+. Sets the grid-wide fallback on both axes.
 * Pass an explicit placement from LEADING through FILL for each axis.
 * Existing row, column and cell overrides continue to take precedence. */
bool libcocoa_grid_set_placement(libcocoa_ref grid, libcocoa_grid_placement horizontal,
                                libcocoa_grid_placement vertical);


typedef enum {
    LIBCOCOA_GRID_BASELINE_INHERITED,
    LIBCOCOA_GRID_BASELINE_NONE,
    LIBCOCOA_GRID_BASELINE_FIRST,
    LIBCOCOA_GRID_BASELINE_LAST,
} libcocoa_grid_baseline_alignment;
/* Main thread, macOS 10.12+. Aligns text baselines within a zero-based
 * row. INHERITED restores the grid's default baseline setting. */
bool libcocoa_grid_row_set_baseline(libcocoa_ref grid, size_t row, libcocoa_grid_baseline_alignment alignment);

#ifdef __cplusplus
}
#endif

#endif
