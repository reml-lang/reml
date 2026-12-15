#import <AppKit/AppKit.h>

#include "libcocoa/grid_view.h"

#include <math.h>

libcocoa_ref libcocoa_grid_create(size_t rows, size_t columns, const libcocoa_ref *views,
                                  double row_spacing, double column_spacing)
{
    if (!views || !rows || !columns || rows > NSIntegerMax / columns ||
        !isfinite(row_spacing) || row_spacing < 0 || !isfinite(column_spacing) || column_spacing < 0) {
        return NULL;
    }
    if (@available(macOS 10.12, *)) {
        NSHashTable<NSView *> *seen = [NSHashTable hashTableWithOptions:NSPointerFunctionsObjectPointerPersonality];
        NSMutableArray<NSArray<NSView *> *> *cells = [NSMutableArray array];
        for (size_t row = 0; row < rows; ++row) {
            NSMutableArray<NSView *> *line = [NSMutableArray array];
            for (size_t column = 0; column < columns; ++column) {
                NSView *view = (__bridge NSView *)views[row * columns + column];
                if (![view isKindOfClass:NSView.class] || view.superview || view.window || [seen containsObject:view]) {
                    return NULL;
                }
                [seen addObject:view];
                [line addObject:view];
            }
            [cells addObject:line];
        }
        NSGridView *grid = [NSGridView gridViewWithViews:cells];
        grid.rowSpacing = row_spacing;
        grid.columnSpacing = column_spacing;
        grid.xPlacement = NSGridCellPlacementLeading;
        return (__bridge_retained libcocoa_ref)grid;
    }
    return NULL;
}
