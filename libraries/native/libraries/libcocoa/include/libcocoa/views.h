#ifndef LIBCOCOA_VIEWS_H
#define LIBCOCOA_VIEWS_H

#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main-thread functions. The caller owns the new view. Its parent also
 * retains it until it is detached. The parent reference is borrowed. */
libcocoa_ref libcocoa_view_create(double x, double y, double width, double height);
void libcocoa_view_attach(libcocoa_ref view, libcocoa_ref parent);
/* Places a child above existing siblings and tracks the parent's size. */
void libcocoa_view_attach_fill(libcocoa_ref view, libcocoa_ref parent);
/* macOS 10.11+. Uses Auto Layout to preserve the given physical insets in
 * points. The view must be detached and the insets finite and nonnegative.
 * Keep the parent large enough to fit the insets and the child's content.
 * The parent retains the view and its autoresizing mask is excluded from
 * Auto Layout. Detaching removes the constraints.
 * Returns false for invalid input or when layout anchors are unavailable. */
bool libcocoa_view_attach_inset(libcocoa_ref view, libcocoa_ref parent,
                               double top, double right, double bottom, double left);
/* Main thread. Puts an attached view at a rectangle of its parent, in points
 * from the parent's top left corner whichever way the parent counts. The view
 * keeps that place from the top left when the parent is resized. Returns false
 * for a detached view or a rectangle that is not finite or has a negative
 * size. */
bool libcocoa_view_place(libcocoa_ref view, double x, double y, double width, double height);
void libcocoa_view_detach(libcocoa_ref view);
libcocoa_ref libcocoa_view_parent(libcocoa_ref view);
/* Sets whether AppKit hides this view and its descendants. */
bool libcocoa_view_set_hidden(libcocoa_ref view, bool hidden);
/* macOS 10.5+. Sets opacity from 0 (transparent) to 1 (opaque).
 * Invalid input leaves the current opacity in place. */
bool libcocoa_view_set_opacity(libcocoa_ref view, double opacity);
/* Copies a UTF-8 tool tip onto an AppKit view. Pass NULL to remove it.
 * Invalid input leaves any existing tool tip in place. */
bool libcocoa_view_set_tooltip(libcocoa_ref view, const char *tooltip);
/* macOS 10.10+. Sets a UTF-8 name for assistive technologies.
 * Pass NULL to remove the override. */
bool libcocoa_view_set_accessibility_label(libcocoa_ref view, const char *label);
/* Sets a stable UTF-8 accessibility identifier for automation and testing.
 * Pass NULL to remove it. Returns false if the view lacks this property. */
bool libcocoa_view_set_accessibility_identifier(libcocoa_ref view, const char *identifier);


typedef enum {
    LIBCOCOA_LAYOUT_HORIZONTAL,
    LIBCOCOA_LAYOUT_VERTICAL,
} libcocoa_layout_axis;
/* Main thread, macOS 10.7+. Lower hugging priority makes the view more
 * willing to grow beyond its intrinsic size along the given axis.
 * Pass a finite priority from 1 through 1000. */
bool libcocoa_view_set_hugging_priority(libcocoa_ref view, libcocoa_layout_axis axis, float priority);


/* Main thread, macOS 10.7+. Higher resistance makes the view more likely
 * to keep its intrinsic size when space is tight along the given axis.
 * Pass a finite priority from 1 through 1000. */
bool libcocoa_view_set_compression_resistance(libcocoa_ref view, libcocoa_layout_axis axis, float priority);

#ifdef __cplusplus
}
#endif

#endif
