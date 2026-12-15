#include "libcocoa/grid_view.h"
#include "libcocoa/common/types.h"
#include "libcocoa/views.h"

#include <math.h>
#include <stdlib.h>

/* Defined by AppKit in NSGridView.h starting in macOS 10.12. */
extern const CGFloat NSGridViewSizeForContent __attribute__((weak_import));

static bool is_grid(libcocoa_ref grid)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)grid, sel_registerName("isKindOfClass:"), objc_getClass("NSGridView"));
}

static id grid_part(libcocoa_ref grid, size_t index, const char *count_property, const char *accessor)
{
    if (!is_grid(grid)) {
        return nil;
    }
    NSInteger count = ((NSInteger (*)(id, SEL))objc_msgSend)((id)grid, sel_registerName(count_property));
    if (index >= (size_t)count) {
        return nil;
    }
    return ((id (*)(id, SEL, NSInteger))objc_msgSend)((id)grid, sel_registerName(accessor), (NSInteger)index);
}

static id grid_row(libcocoa_ref grid, size_t row)
{
    return grid_part(grid, row, "numberOfRows", "rowAtIndex:");
}

static bool valid_placement(libcocoa_grid_placement placement)
{
    return placement == LIBCOCOA_GRID_PLACEMENT_INHERITED ||
        (placement >= LIBCOCOA_GRID_PLACEMENT_LEADING && placement <= LIBCOCOA_GRID_PLACEMENT_FILL);
}

bool libcocoa_grid_column_set_placement(libcocoa_ref grid, size_t column, libcocoa_grid_placement placement)
{
    if (!valid_placement(placement)) {
        return false;
    }
    id item = grid_part(grid, column, "numberOfColumns", "columnAtIndex:");
    if (!item) {
        return false;
    }
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(item, sel_registerName("setXPlacement:"), (NSInteger)placement);
    return true;
}

bool libcocoa_grid_row_set_padding(libcocoa_ref grid, size_t row, double top, double bottom)
{
    if (!isfinite(top) || !isfinite(bottom) || top < 0 || bottom < 0) {
        return false;
    }
    id item = grid_row(grid, row);
    if (!item) {
        return false;
    }
    void (*set_padding)(id, SEL, CGFloat) = (void (*)(id, SEL, CGFloat))objc_msgSend;
    set_padding(item, sel_registerName("setTopPadding:"), top);
    set_padding(item, sel_registerName("setBottomPadding:"), bottom);
    return true;
}

bool libcocoa_grid_row_set_hidden(libcocoa_ref grid, size_t row, bool hidden)
{
    id item = grid_row(grid, row);
    if (!item) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)(item, sel_registerName("setHidden:"), hidden);
    return true;
}

bool libcocoa_grid_column_set_hidden(libcocoa_ref grid, size_t column, bool hidden)
{
    id item = grid_part(grid, column, "numberOfColumns", "columnAtIndex:");
    if (!item) {
        return false;
    }
    ((void (*)(id, SEL, BOOL))objc_msgSend)(item, sel_registerName("setHidden:"), hidden);
    return true;
}

bool libcocoa_grid_column_set_padding(libcocoa_ref grid, size_t column, double leading, double trailing)
{
    if (!isfinite(leading) || !isfinite(trailing) || leading < 0 || trailing < 0) {
        return false;
    }
    id item = grid_part(grid, column, "numberOfColumns", "columnAtIndex:");
    if (!item) {
        return false;
    }
    void (*set_padding)(id, SEL, CGFloat) = (void (*)(id, SEL, CGFloat))objc_msgSend;
    set_padding(item, sel_registerName("setLeadingPadding:"), leading);
    set_padding(item, sel_registerName("setTrailingPadding:"), trailing);
    return true;
}

bool libcocoa_grid_column_set_width(libcocoa_ref grid, size_t column, double width)
{
    if (!isfinite(width) || width < 0) {
        return false;
    }
    id item = grid_part(grid, column, "numberOfColumns", "columnAtIndex:");
    if (!item || (width == 0 && &NSGridViewSizeForContent == NULL)) {
        return false;
    }
    CGFloat size = width == 0 ? NSGridViewSizeForContent : width;
    ((void (*)(id, SEL, CGFloat))objc_msgSend)(item, sel_registerName("setWidth:"), size);
    return true;
}

bool libcocoa_grid_row_set_height(libcocoa_ref grid, size_t row, double height)
{
    if (!isfinite(height) || height < 0) {
        return false;
    }
    id item = grid_row(grid, row);
    if (!item || (height == 0 && &NSGridViewSizeForContent == NULL)) {
        return false;
    }
    CGFloat size = height == 0 ? NSGridViewSizeForContent : height;
    ((void (*)(id, SEL, CGFloat))objc_msgSend)(item, sel_registerName("setHeight:"), size);
    return true;
}

bool libcocoa_grid_row_set_placement(libcocoa_ref grid, size_t row, libcocoa_grid_placement placement)
{
    if (!valid_placement(placement)) {
        return false;
    }
    id item = grid_row(grid, row);
    if (!item) {
        return false;
    }
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(item, sel_registerName("setYPlacement:"), (NSInteger)placement);
    return true;
}

bool libcocoa_grid_set_spacing(libcocoa_ref grid, double row_spacing, double column_spacing)
{
    if (!is_grid(grid) || !isfinite(row_spacing) || !isfinite(column_spacing) || row_spacing < 0 || column_spacing < 0) {
        return false;
    }
    void (*set_spacing)(id, SEL, CGFloat) = (void (*)(id, SEL, CGFloat))objc_msgSend;
    set_spacing((id)grid, sel_registerName("setRowSpacing:"), row_spacing);
    set_spacing((id)grid, sel_registerName("setColumnSpacing:"), column_spacing);
    return true;
}

static NSInteger grid_count(libcocoa_ref grid, const char *property)
{
    return ((NSInteger (*)(id, SEL))objc_msgSend)((id)grid, sel_registerName(property));
}

static id grid_cell(libcocoa_ref grid, size_t row, size_t column)
{
    if (!is_grid(grid) || row >= (size_t)grid_count(grid, "numberOfRows") ||
        column >= (size_t)grid_count(grid, "numberOfColumns")) {
        return nil;
    }
    return ((id (*)(id, SEL, NSInteger, NSInteger))objc_msgSend)(
        (id)grid, sel_registerName("cellAtColumnIndex:rowIndex:"), (NSInteger)column, (NSInteger)row);
}

static id grid_cell_for_view(libcocoa_ref grid, libcocoa_ref view)
{
    return ((id (*)(id, SEL, id))objc_msgSend)((id)grid, sel_registerName("cellForView:"), (id)view);
}

static bool grid_can_add_view(libcocoa_ref grid, libcocoa_ref view)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)((id)view, sel_registerName("isKindOfClass:"),
            objc_getClass("NSView")) &&
        !libcocoa_view_parent(view) &&
        !((id (*)(id, SEL))objc_msgSend)((id)view, sel_registerName("window")) &&
        !((BOOL (*)(id, SEL, id))objc_msgSend)((id)grid, sel_registerName("isDescendantOf:"), (id)view) &&
        !grid_cell_for_view(grid, view);
}

bool libcocoa_grid_cell_set_view(libcocoa_ref grid, size_t row, size_t column, libcocoa_ref view)
{
    id cell = grid_cell(grid, row, column);
    if (!cell) {
        return false;
    }
    id current = ((id (*)(id, SEL))objc_msgSend)(cell, sel_registerName("contentView"));
    if (current == (id)view) {
        return true;
    }
    if (view && !grid_can_add_view(grid, view)) {
        return false;
    }
    libcocoa_ref previous = libcocoa_retain((libcocoa_ref)current);
    ((void (*)(id, SEL, id))objc_msgSend)(cell, sel_registerName("setContentView:"), (id)view);
    /* The cell setter leaves the previous view in the grid's hierarchy. */
    if (libcocoa_view_parent(previous) == grid) {
        libcocoa_view_detach(previous);
    }
    libcocoa_release(previous);
    return true;
}

bool libcocoa_grid_cell_set_placement(libcocoa_ref grid, size_t row, size_t column,
                                      libcocoa_grid_placement horizontal, libcocoa_grid_placement vertical)
{
    id cell = grid_cell(grid, row, column);
    if (!cell || !valid_placement(horizontal) || !valid_placement(vertical)) {
        return false;
    }
    void (*set)(id, SEL, NSInteger) = (void (*)(id, SEL, NSInteger))objc_msgSend;
    set(cell, sel_registerName("setXPlacement:"), (NSInteger)horizontal);
    set(cell, sel_registerName("setYPlacement:"), (NSInteger)vertical);
    return true;
}

static id grid_added_views(libcocoa_ref grid, const libcocoa_ref *views, size_t count)
{
    id empty = ((id (*)(Class, SEL))objc_msgSend)(objc_getClass("NSGridCell"), sel_registerName("emptyContentView"));
    id items = ((id (*)(Class, SEL, NSUInteger))objc_msgSend)(
        objc_getClass("NSMutableArray"), sel_registerName("arrayWithCapacity:"), count);
    CFMutableSetRef seen = CFSetCreateMutable(kCFAllocatorDefault, 0, NULL);
    if (!seen || !items || !empty) {
        if (seen) CFRelease(seen);
        return nil;
    }
    for (size_t i = 0; i < count; ++i) {
        libcocoa_ref view = views[i];
        if (view) {
            if (!grid_can_add_view(grid, view) || CFSetContainsValue(seen, view)) {
                CFRelease(seen);
                return nil;
            }
            CFSetAddValue(seen, view);
        }
        ((void (*)(id, SEL, id))objc_msgSend)(items, sel_registerName("addObject:"), view ? (id)view : empty);
    }
    CFRelease(seen);
    return items;
}

static bool grid_insert_axis(libcocoa_ref grid, size_t index, const libcocoa_ref *views, size_t count,
                             const char *axis, const char *other_axis, const char *selector)
{
    if (!is_grid(grid) || !views || index > (size_t)grid_count(grid, axis) ||
        count != (size_t)grid_count(grid, other_axis)) {
        return false;
    }
    id items = grid_added_views(grid, views, count);
    return items && ((id (*)(id, SEL, NSInteger, id))objc_msgSend)(
        (id)grid, sel_registerName(selector), (NSInteger)index, items);
}

bool libcocoa_grid_insert_row(libcocoa_ref grid, size_t row, const libcocoa_ref *views, size_t count)
{
    return grid_insert_axis(grid, row, views, count, "numberOfRows", "numberOfColumns", "insertRowAtIndex:withViews:");
}

static bool grid_remove_axis(libcocoa_ref grid, size_t index, id part, SEL selector)
{
    if (!part) {
        return false;
    }
    size_t count = ((NSInteger (*)(id, SEL))objc_msgSend)(part, sel_registerName("numberOfCells"));
    libcocoa_ref *views = count ? calloc(count, sizeof(*views)) : NULL;
    if (count && !views) {
        return false;
    }
    SEL at = sel_registerName("cellAtIndex:");
    SEL content = sel_registerName("contentView");
    for (size_t i = 0; i < count; ++i) {
        id cell = ((id (*)(id, SEL, NSInteger))objc_msgSend)(part, at, (NSInteger)i);
        id view = ((id (*)(id, SEL))objc_msgSend)(cell, content);
        views[i] = libcocoa_retain((libcocoa_ref)view);
    }
    ((void (*)(id, SEL, NSInteger))objc_msgSend)((id)grid, selector, (NSInteger)index);
    for (size_t i = 0; i < count; ++i) {
        libcocoa_ref view = views[i];
        if (libcocoa_view_parent(view) == grid && !grid_cell_for_view(grid, view)) {
            libcocoa_view_detach(view);
        }
        libcocoa_release(view);
    }
    free(views);
    return true;
}

bool libcocoa_grid_remove_row(libcocoa_ref grid, size_t row)
{
    return grid_remove_axis(grid, row, grid_row(grid, row), sel_registerName("removeRowAtIndex:"));
}

static bool grid_move_axis(libcocoa_ref grid, size_t from, size_t to, const char *axis, const char *selector)
{
    if (!is_grid(grid)) {
        return false;
    }
    size_t count = (size_t)grid_count(grid, axis);
    if (from >= count || to >= count) {
        return false;
    }
    if (from != to) {
        ((void (*)(id, SEL, NSInteger, NSInteger))objc_msgSend)((id)grid,
            sel_registerName(selector), (NSInteger)from, (NSInteger)to);
    }
    return true;
}

bool libcocoa_grid_move_row(libcocoa_ref grid, size_t from, size_t to)
{
    return grid_move_axis(grid, from, to, "numberOfRows", "moveRowAtIndex:toIndex:");
}

bool libcocoa_grid_insert_column(libcocoa_ref grid, size_t column, const libcocoa_ref *views, size_t count)
{
    return grid_insert_axis(grid, column, views, count, "numberOfColumns", "numberOfRows", "insertColumnAtIndex:withViews:");
}

bool libcocoa_grid_remove_column(libcocoa_ref grid, size_t column)
{
    id part = grid_part(grid, column, "numberOfColumns", "columnAtIndex:");
    return grid_remove_axis(grid, column, part, sel_registerName("removeColumnAtIndex:"));
}

bool libcocoa_grid_move_column(libcocoa_ref grid, size_t from, size_t to)
{
    return grid_move_axis(grid, from, to, "numberOfColumns", "moveColumnAtIndex:toIndex:");
}

bool libcocoa_grid_merge_row_cells(libcocoa_ref grid, size_t row, size_t column, size_t count)
{
    id item = grid_row(grid, row);
    if (!item) {
        return false;
    }
    size_t columns = (size_t)grid_count(grid, "numberOfColumns");
    if (column >= columns || count == 0 || count > columns - column) {
        return false;
    }
    if (count == 1) {
        return true;
    }
    size_t end = column + count;
    id left = column ? grid_cell(grid, row, column - 1) : nil;
    id right = grid_cell(grid, row, end);
    id previous = nil;
    id (*get)(id, SEL) = (id (*)(id, SEL))objc_msgSend;
    SEL content = sel_registerName("contentView");
    SEL owning_row = sel_registerName("row");
    for (size_t i = column; i < end; ++i) {
        id cell = grid_cell(grid, row, i);
        if (!cell || cell == left || cell == right || get(cell, owning_row) != item ||
            grid_cell(grid, row + 1, i) == cell || cell == previous || (i != column && get(cell, content))) {
            return false;
        }
        previous = cell;
    }
    /* NSRange has two NSUInteger fields on both macOS architectures. */
    struct grid_range { NSUInteger location, length; } range = {column, count};
    ((void (*)(id, SEL, struct grid_range))objc_msgSend)(item, sel_registerName("mergeCellsInRange:"), range);
    return true;
}

bool libcocoa_grid_set_placement(libcocoa_ref grid, libcocoa_grid_placement horizontal,
                                libcocoa_grid_placement vertical)
{
    if (!is_grid(grid) || horizontal == LIBCOCOA_GRID_PLACEMENT_INHERITED ||
        vertical == LIBCOCOA_GRID_PLACEMENT_INHERITED ||
        !valid_placement(horizontal) || !valid_placement(vertical)) {
        return false;
    }
    void (*set)(id, SEL, NSInteger) = (void (*)(id, SEL, NSInteger))objc_msgSend;
    set((id)grid, sel_registerName("setXPlacement:"), (NSInteger)horizontal);
    set((id)grid, sel_registerName("setYPlacement:"), (NSInteger)vertical);
    return true;
}

bool libcocoa_grid_row_set_baseline(libcocoa_ref grid, size_t row, libcocoa_grid_baseline_alignment alignment)
{
    id item = grid_row(grid, row);
    if (!item || alignment < LIBCOCOA_GRID_BASELINE_INHERITED || alignment > LIBCOCOA_GRID_BASELINE_LAST) {
        return false;
    }
    /* The public constants match NSGridRowAlignment. */
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(item, sel_registerName("setRowAlignment:"), (NSInteger)alignment);
    return true;
}
