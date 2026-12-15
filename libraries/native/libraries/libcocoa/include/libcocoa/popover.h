#ifndef LIBCOCOA_POPOVER_H
#define LIBCOCOA_POPOVER_H

#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread, macOS 10.7+. Returns an owned transient NSPopover.
 * Its controller retains the detached content view. Supply positive,
 * finite dimensions in points. */
libcocoa_ref libcocoa_popover_create(libcocoa_ref content, double width, double height);
/* Main thread, macOS 10.7+. Sets the content dimensions in points, even
 * while shown. Invalid dimensions leave it unchanged. */
bool libcocoa_popover_set_content_size(libcocoa_ref popover, double width, double height);
/* Main thread, macOS 10.7+. Replaces a closed popover's content with a
 * detached NSView. The popover retains it and preserves its content size.
 * Returns false while shown or when the view belongs to another hierarchy
 * or view controller. */
bool libcocoa_popover_set_content(libcocoa_ref popover, libcocoa_ref content);
typedef enum {
    LIBCOCOA_POPOVER_APPLICATION_DEFINED,
    LIBCOCOA_POPOVER_TRANSIENT,
    LIBCOCOA_POPOVER_SEMITRANSIENT
} libcocoa_popover_behavior;
/* Changes how AppKit dismisses the popover. New popovers are transient.
 * With application-defined behavior, close the popover from the app. */
bool libcocoa_popover_set_behavior(libcocoa_ref popover, libcocoa_popover_behavior behavior);
/* Requests animated or immediate popover transitions. AppKit can apply
 * system animation preferences (macOS 10.7+). */
bool libcocoa_popover_set_animates(libcocoa_ref popover, bool animates);
/* Shows the popover next to a view in a visible window. Returns whether
 * the popover is shown after the request. */
bool libcocoa_popover_show(libcocoa_ref popover, libcocoa_ref anchor);
typedef enum {
    LIBCOCOA_POPOVER_LEFT,
    LIBCOCOA_POPOVER_BELOW,
    LIBCOCOA_POPOVER_RIGHT,
    LIBCOCOA_POPOVER_ABOVE
} libcocoa_popover_edge;
/* Shows a popover beside the visible anchor, independent of the anchor's
 * coordinate direction. AppKit can choose another edge to fit the screen.
 * Semitransient popovers require an anchor in an ordinary window. */
bool libcocoa_popover_show_at_edge(libcocoa_ref popover, libcocoa_ref anchor, libcocoa_popover_edge edge);
/* Main thread, macOS 10.7+. Positions relative to a positive-size
 * rectangle in the anchor view's local coordinates. Values must be finite.
 * If already shown, updates the anchor and positioning rectangle. */
bool libcocoa_popover_show_relative_to_rect(libcocoa_ref popover, libcocoa_ref anchor, libcocoa_popover_edge edge,
                                          double x, double y, double width, double height);
bool libcocoa_popover_is_shown(libcocoa_ref popover);
void libcocoa_popover_close(libcocoa_ref popover);

#ifdef __cplusplus
}
#endif

#endif
