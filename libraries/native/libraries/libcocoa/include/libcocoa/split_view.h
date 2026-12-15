#ifndef LIBCOCOA_SPLIT_VIEW_H
#define LIBCOCOA_SPLIT_VIEW_H

#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread, macOS 10.11+. Returns an owned split view that retains two
 * distinct, detached NSViews. Side by side uses a vertical divider.
 * Otherwise it stacks the panes vertically. The panes start equal. */
libcocoa_ref libcocoa_split_view_create(libcocoa_ref first, libcocoa_ref second, bool side_by_side);
/* Rearranges existing panes without replacing their views (macOS 10.11+).
 * Preserves the divider fraction when AppKit can lay it out on both axes. */
bool libcocoa_split_view_set_side_by_side(libcocoa_ref split_view, bool side_by_side);
typedef enum {
    LIBCOCOA_SPLIT_DIVIDER_THIN,
    LIBCOCOA_SPLIT_DIVIDER_THICK,
    LIBCOCOA_SPLIT_DIVIDER_PANE
} libcocoa_split_divider_style;
/* Sets the native divider's appearance. New split views use thin dividers. */
bool libcocoa_split_view_set_divider_style(libcocoa_ref split_view, libcocoa_split_divider_style style);

/* Main thread, macOS 10.8+. Sets a zero-based pane's holding priority.
 * The finite priority ranges from 1 to 1000. AppKit resizes panes with
 * lower priorities first, and may apply divider and window constraints. */
bool libcocoa_split_view_set_holding_priority(libcocoa_ref split_view, size_t pane, float priority);
/* Moves the divider to a fraction of its possible range, from 0 through 1.
 * AppKit applies any pane constraints. Returns false for invalid input or
 * if there is no movable divider. */
bool libcocoa_split_view_set_divider_fraction(libcocoa_ref split_view, double fraction);
/* Reads the laid-out divider in the same 0 through 1 coordinate as the
 * setter. Returns NaN for an invalid view or an unavailable range. */
double libcocoa_split_view_divider_fraction(libcocoa_ref split_view);

/* Main thread. Enables AppKit's automatic saving and restoration of pane
 * sizes under a stable UTF-8 name in the app's preferences. Set it once the
 * panes are laid out. Use a distinct name for each independently saved
 * split view. NULL or an empty string disables autosaving. */
bool libcocoa_split_view_set_autosave_name(libcocoa_ref split_view, const char *name);


/* Main thread, macOS 10.11+. Reads whether the zero-based arranged pane
 * is collapsed. An invalid pane or split leaves the output untouched. */
bool libcocoa_split_view_get_pane_collapsed(libcocoa_ref split_view, size_t pane, bool *collapsed);


/* Main thread, macOS 10.11+. Sets the divider in a two-pane split at an
 * absolute point position in the split's own coordinates. Positions
 * outside the current native range are rejected. AppKit can limit the
 * resulting position to honor the panes' layout constraints. */
bool libcocoa_split_view_set_divider_position(libcocoa_ref split_view, double points);


typedef struct { double minimum, maximum; } libcocoa_split_divider_range;
/* Main thread, macOS 10.11+. Reads the current movable range in points for
 * a two-pane split. AppKit may refresh pane layout. Failure leaves the
 * output untouched. */
bool libcocoa_split_view_get_divider_range(libcocoa_ref split_view, libcocoa_split_divider_range *range);

#ifdef __cplusplus
}
#endif

#endif
