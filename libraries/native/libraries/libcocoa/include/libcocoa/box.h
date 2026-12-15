#ifndef LIBCOCOA_BOX_H
#define LIBCOCOA_BOX_H

#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread. Creates an owned NSBox with a copied UTF-8 title and a
 * detached content view that AppKit retains and resizes. Pass NULL for
 * the default content view, or an empty title to omit the heading. */
libcocoa_ref libcocoa_box_create(const char *title, libcocoa_ref content);
/* Returns the borrowed content view. Add the group's controls to it. */
libcocoa_ref libcocoa_box_content(libcocoa_ref box);

typedef enum {
    LIBCOCOA_BOX_TITLE_HIDDEN = 0,
    LIBCOCOA_BOX_TITLE_ABOVE_TOP = 1,
    LIBCOCOA_BOX_TITLE_AT_TOP = 2,
    LIBCOCOA_BOX_TITLE_BELOW_TOP = 3,
    LIBCOCOA_BOX_TITLE_ABOVE_BOTTOM = 4,
    LIBCOCOA_BOX_TITLE_AT_BOTTOM = 5,
    LIBCOCOA_BOX_TITLE_BELOW_BOTTOM = 6
} libcocoa_box_title_position;
/* Main thread. Moves or hides the title. The title and content view are retained. */
bool libcocoa_box_set_title_position(libcocoa_ref box, libcocoa_box_title_position position);

/* Main thread. Sets symmetric horizontal and vertical margins in points.
 * Values must be finite and nonnegative. AppKit resizes the content view. */
bool libcocoa_box_set_content_margins(libcocoa_ref box, double horizontal, double vertical);

/* Main thread. Copies a UTF-8 title. Keeps the title position and the
 * content view. Invalid UTF-8 or a NULL title leaves the title unchanged. */
bool libcocoa_box_set_title(libcocoa_ref box, const char *title);

#ifdef __cplusplus
}
#endif

#endif
