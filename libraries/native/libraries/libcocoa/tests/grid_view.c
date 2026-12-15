#include <libcocoa/common/types.h>
#include <libcocoa/grid_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(libcocoa_application_initialize());
    libcocoa_ref label = libcocoa_control_label("Name");
    libcocoa_ref field = libcocoa_control_entry("Your name", 160);
    const libcocoa_ref cells[] = {label, field};
    const libcocoa_ref duplicate[] = {label, label};
    CHECK(!libcocoa_grid_create(0, 1, cells, 0, 0));
    CHECK(!libcocoa_grid_create(SIZE_MAX, 2, cells, 0, 0));
    CHECK(!libcocoa_grid_create(1, 2, cells, NAN, 0));
    CHECK(!libcocoa_grid_create(1, 2, duplicate, 0, 0));
    CHECK(!libcocoa_view_parent(label));
    libcocoa_view_attach(field, label);
    CHECK(!libcocoa_grid_create(1, 2, cells, 0, 0));
    CHECK(libcocoa_view_parent(field) == label && !libcocoa_view_parent(label));
    libcocoa_view_detach(field);
    libcocoa_ref grid = libcocoa_grid_create(1, 2, cells, 5, 10);
    CHECK(grid);
    libcocoa_release(field);
    libcocoa_release(label);
    id cell = ((id (*)(id, SEL, NSInteger, NSInteger))objc_msgSend)(
        (id)grid, sel_registerName("cellAtColumnIndex:rowIndex:"), 1, 0);
    CHECK(((id (*)(id, SEL))objc_msgSend)(cell, sel_registerName("contentView")) == (id)field);
    CHECK(!libcocoa_grid_row_set_hidden(label, 0, true));
    CHECK(!libcocoa_grid_row_set_hidden(grid, SIZE_MAX, true));
    CHECK(libcocoa_grid_row_set_hidden(grid, 0, true));
    id row = ((id (*)(id, SEL, NSInteger))objc_msgSend)((id)grid, sel_registerName("rowAtIndex:"), 0);
    BOOL (*flag)(id, SEL) = (BOOL (*)(id, SEL))objc_msgSend;
    CHECK(row && flag(row, sel_registerName("isHidden")));
    CHECK(libcocoa_grid_row_set_hidden(grid, 0, false));
    CHECK(!flag(row, sel_registerName("isHidden")));
    CHECK(((id (*)(id, SEL))objc_msgSend)(cell, sel_registerName("contentView")) == (id)field);
    CHECK(!libcocoa_grid_row_set_padding(grid, 1, 0, 0));
    CHECK(libcocoa_grid_row_set_padding(grid, 0, 11, 7));
    CHECK(!libcocoa_grid_row_set_padding(grid, 0, 0, NAN));
    CGFloat (*padding)(id, SEL) = (CGFloat (*)(id, SEL))objc_msgSend;
    CHECK(padding(row, sel_registerName("topPadding")) == 11);
    CHECK(padding(row, sel_registerName("bottomPadding")) == 7);
    CHECK(!libcocoa_grid_column_set_placement(grid, 2, LIBCOCOA_GRID_PLACEMENT_LEADING));
    CHECK(libcocoa_grid_column_set_placement(grid, 0, LIBCOCOA_GRID_PLACEMENT_TRAILING));
    CHECK(!libcocoa_grid_column_set_placement(grid, 0, (libcocoa_grid_placement)1));
    id column = ((id (*)(id, SEL, NSInteger))objc_msgSend)((id)grid, sel_registerName("columnAtIndex:"), 0);
    CHECK(((NSInteger (*)(id, SEL))objc_msgSend)(column, sel_registerName("xPlacement")) == 3);
    CHECK(!libcocoa_grid_column_set_hidden(label, 0, true));
    CHECK(!libcocoa_grid_column_set_hidden(grid, SIZE_MAX, true));
    CHECK(libcocoa_grid_column_set_hidden(grid, 0, true));
    CHECK(flag(column, sel_registerName("isHidden")));
    CHECK(libcocoa_grid_column_set_hidden(grid, 0, false));
    CHECK(!flag(column, sel_registerName("isHidden")));
    CHECK(((id (*)(id, SEL))objc_msgSend)(cell, sel_registerName("contentView")) == (id)field);
    CHECK(!libcocoa_grid_column_set_padding(grid, 2, 0, 0));
    CHECK(libcocoa_grid_column_set_padding(grid, 0, 18, 6));
    CHECK(!libcocoa_grid_column_set_padding(grid, 0, 2, -1));
    CHECK(padding(column, sel_registerName("leadingPadding")) == 18);
    CHECK(padding(column, sel_registerName("trailingPadding")) == 6);
    CGFloat original_width = padding(column, sel_registerName("width"));
    CHECK(!libcocoa_grid_column_set_width(grid, SIZE_MAX, 0));
    CHECK(libcocoa_grid_column_set_width(grid, 0, 139));
    CHECK(!libcocoa_grid_column_set_width(grid, 0, -1));
    CHECK(padding(column, sel_registerName("width")) == 139);
    CHECK(libcocoa_grid_column_set_width(grid, 0, 0));
    CHECK(padding(column, sel_registerName("width")) == original_width);
    CGFloat original_height = padding(row, sel_registerName("height"));
    CHECK(!libcocoa_grid_row_set_height(grid, SIZE_MAX, 0));
    CHECK(libcocoa_grid_row_set_height(grid, 0, 55));
    CHECK(!libcocoa_grid_row_set_height(grid, 0, -1));
    CHECK(padding(row, sel_registerName("height")) == 55);
    CHECK(libcocoa_grid_row_set_height(grid, 0, 0));
    CHECK(padding(row, sel_registerName("height")) == original_height);
    NSInteger (*placement)(id, SEL) = (NSInteger (*)(id, SEL))objc_msgSend;
    CHECK(!libcocoa_grid_row_set_placement(grid, 2, LIBCOCOA_GRID_PLACEMENT_CENTER));
    CHECK(libcocoa_grid_row_set_placement(grid, 0, LIBCOCOA_GRID_PLACEMENT_CENTER));
    CHECK(!libcocoa_grid_row_set_placement(grid, 0, (libcocoa_grid_placement)1));
    CHECK(placement(row, sel_registerName("yPlacement")) == LIBCOCOA_GRID_PLACEMENT_CENTER);
    CHECK(libcocoa_grid_row_set_placement(grid, 0, LIBCOCOA_GRID_PLACEMENT_INHERITED));
    CHECK(!libcocoa_grid_set_spacing(field, 0, 0));
    CHECK(libcocoa_grid_set_spacing(grid, 20, 26));
    CHECK(!libcocoa_grid_set_spacing(grid, 5, NAN));
    CHECK(padding((id)grid, sel_registerName("rowSpacing")) == 20);
    CHECK(padding((id)grid, sel_registerName("columnSpacing")) == 26);
    CHECK(padding(row, sel_registerName("topPadding")) == 11);
    CHECK(padding(column, sel_registerName("leadingPadding")) == 18);

    libcocoa_ref station = libcocoa_control_label("Replacement");
    id (*content_view)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    SEL content = sel_registerName("contentView");
    CHECK(station && !libcocoa_grid_cell_set_view(grid, 0, 2, station));
    CHECK(!libcocoa_grid_cell_set_view(grid, SIZE_MAX, 1, station));
    CHECK(!libcocoa_grid_cell_set_view(grid, 0, 1, label));
    CHECK(!libcocoa_grid_cell_set_view(grid, 0, 1, grid));
    CHECK(content_view(cell, content) == (id)field);
    CHECK(libcocoa_grid_cell_set_view(grid, 0, 1, field));
    libcocoa_retain(field);
    CHECK(libcocoa_grid_cell_set_view(grid, 0, 1, station));
    CHECK(content_view(cell, content) == (id)station);
    CHECK(!libcocoa_view_parent(field));
    libcocoa_release(field);
    libcocoa_release(station);
    CHECK(libcocoa_grid_cell_set_view(grid, 0, 1, NULL));
    CHECK(!content_view(cell, content));

    CHECK(!libcocoa_grid_cell_set_placement(grid, 1, 1, LIBCOCOA_GRID_PLACEMENT_CENTER,
        LIBCOCOA_GRID_PLACEMENT_CENTER));
    CHECK(libcocoa_grid_cell_set_placement(grid, 0, 1, LIBCOCOA_GRID_PLACEMENT_TRAILING,
        LIBCOCOA_GRID_PLACEMENT_LEADING));
    CHECK(!libcocoa_grid_cell_set_placement(grid, 0, 1, LIBCOCOA_GRID_PLACEMENT_CENTER,
        (libcocoa_grid_placement)99));
    CHECK(placement(cell, sel_registerName("xPlacement")) == LIBCOCOA_GRID_PLACEMENT_TRAILING);
    CHECK(placement(cell, sel_registerName("yPlacement")) == LIBCOCOA_GRID_PLACEMENT_LEADING);
    CHECK(placement(column, sel_registerName("xPlacement")) == LIBCOCOA_GRID_PLACEMENT_TRAILING);

    libcocoa_ref carrier = libcocoa_control_label("Local courier");
    const libcocoa_ref shipping[] = {NULL, carrier};
    const libcocoa_ref repeat[] = {carrier, carrier};
    CHECK(carrier && !libcocoa_grid_insert_row(grid, 2, shipping, 2));
    CHECK(!libcocoa_grid_insert_row(grid, 0, shipping, 1));
    CHECK(!libcocoa_grid_insert_row(grid, 0, repeat, 2));
    CHECK(libcocoa_grid_insert_row(grid, 0, shipping, 2));
    libcocoa_release(carrier);
    id (*cell_at)(id, SEL, NSInteger, NSInteger) = (id (*)(id, SEL, NSInteger, NSInteger))objc_msgSend;
    SEL cell_selector = sel_registerName("cellAtColumnIndex:rowIndex:");
    CHECK(!content_view(cell_at((id)grid, cell_selector, 0, 0), content));
    CHECK(content_view(cell_at((id)grid, cell_selector, 1, 0), content) == (id)carrier);
    CHECK(cell_at((id)grid, cell_selector, 1, 1) == cell);
    CHECK(padding(row, sel_registerName("topPadding")) == 11);

    CHECK(!libcocoa_grid_remove_row(grid, 2));
    CHECK(!libcocoa_grid_remove_row(label, 0));
    libcocoa_retain(carrier);
    CHECK(libcocoa_grid_remove_row(grid, 0));
    CHECK(!libcocoa_view_parent(carrier));
    CHECK(cell_at((id)grid, cell_selector, 1, 0) == cell);
    CHECK(libcocoa_grid_insert_row(grid, 1, shipping, 2));
    libcocoa_release(carrier);

    CHECK(!libcocoa_grid_move_row(grid, 0, 2));
    CHECK(!libcocoa_grid_move_row(NULL, 0, 0));
    CHECK(libcocoa_grid_move_row(grid, 0, 1));
    CHECK(cell_at((id)grid, cell_selector, 1, 1) == cell);
    CHECK(padding(row, sel_registerName("topPadding")) == 11);
    CHECK(libcocoa_grid_move_row(grid, 1, 1));
    CHECK(libcocoa_grid_move_row(grid, 1, 0));
    CHECK(cell_at((id)grid, cell_selector, 1, 0) == cell);

    libcocoa_ref code = libcocoa_control_label("F-241");
    const libcocoa_ref codes[] = {code, NULL};
    CHECK(code && !libcocoa_grid_insert_column(grid, 1, codes, 1));
    CHECK(!libcocoa_grid_insert_column(grid, 3, codes, 2));
    CHECK(libcocoa_grid_insert_column(grid, 1, codes, 2));
    libcocoa_release(code);
    CHECK(content_view(cell_at((id)grid, cell_selector, 1, 0), content) == (id)code);
    CHECK(!content_view(cell_at((id)grid, cell_selector, 1, 1), content));
    CHECK(cell_at((id)grid, cell_selector, 2, 0) == cell);

    CHECK(!libcocoa_grid_remove_column(grid, 3));
    CHECK(!libcocoa_grid_remove_column(label, 0));
    libcocoa_retain(code);
    CHECK(libcocoa_grid_remove_column(grid, 1));
    CHECK(!libcocoa_view_parent(code));
    CHECK(cell_at((id)grid, cell_selector, 1, 0) == cell);
    CHECK(libcocoa_grid_insert_column(grid, 2, codes, 2));
    libcocoa_release(code);

    CHECK(!libcocoa_grid_move_column(grid, 0, 3));
    CHECK(!libcocoa_grid_move_column(NULL, 0, 0));
    CHECK(libcocoa_grid_move_column(grid, 1, 2));
    CHECK(cell_at((id)grid, cell_selector, 2, 0) == cell);
    CHECK(libcocoa_grid_move_column(grid, 2, 2));
    CHECK(libcocoa_grid_move_column(grid, 2, 1));
    CHECK(cell_at((id)grid, cell_selector, 1, 0) == cell);

    CHECK(!libcocoa_grid_merge_row_cells(grid, 1, 2, 2));
    CHECK(!libcocoa_grid_merge_row_cells(grid, 0, 0, SIZE_MAX));
    CHECK(!libcocoa_grid_merge_row_cells(grid, 0, 0, 3));
    CHECK(libcocoa_grid_merge_row_cells(grid, 0, 0, 2));
    id title_cell = cell_at((id)grid, cell_selector, 0, 0);
    CHECK(cell_at((id)grid, cell_selector, 1, 0) == title_cell);
    CHECK(content_view(title_cell, content) == (id)label);
    CHECK(!libcocoa_grid_merge_row_cells(grid, 0, 1, 2));

    CHECK(!libcocoa_grid_set_placement(grid, LIBCOCOA_GRID_PLACEMENT_INHERITED, LIBCOCOA_GRID_PLACEMENT_FILL));
    CHECK(!libcocoa_grid_set_placement(grid, LIBCOCOA_GRID_PLACEMENT_FILL, (libcocoa_grid_placement)99));
    CHECK(libcocoa_grid_set_placement(grid, LIBCOCOA_GRID_PLACEMENT_CENTER, LIBCOCOA_GRID_PLACEMENT_FILL));
    CHECK(placement((id)grid, sel_registerName("xPlacement")) == LIBCOCOA_GRID_PLACEMENT_CENTER);
    CHECK(placement((id)grid, sel_registerName("yPlacement")) == LIBCOCOA_GRID_PLACEMENT_FILL);
    CHECK(placement(column, sel_registerName("xPlacement")) == LIBCOCOA_GRID_PLACEMENT_TRAILING);

    CHECK(!libcocoa_grid_row_set_baseline(grid, 2, LIBCOCOA_GRID_BASELINE_FIRST));
    CHECK(libcocoa_grid_row_set_baseline(grid, 0, LIBCOCOA_GRID_BASELINE_LAST));
    CHECK(!libcocoa_grid_row_set_baseline(grid, 0, (libcocoa_grid_baseline_alignment)99));
    CHECK(placement(row, sel_registerName("rowAlignment")) == LIBCOCOA_GRID_BASELINE_LAST);
    CHECK(libcocoa_grid_row_set_baseline(grid, 0, LIBCOCOA_GRID_BASELINE_INHERITED));
    libcocoa_release(grid);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
