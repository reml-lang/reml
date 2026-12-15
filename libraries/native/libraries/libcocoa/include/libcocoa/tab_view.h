#ifndef LIBCOCOA_TAB_VIEW_H
#define LIBCOCOA_TAB_VIEW_H

#include "native.h"
#include "interface.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    const char *title;
    libcocoa_ref view;
} libcocoa_tab;

/* Main thread. Returns an owned NSTabView with copied UTF-8 titles and
 * retained, distinct, detached child views. The first tab starts selected.
 * A zero count creates an empty tab view. Invalid input leaves views detached. */
libcocoa_ref libcocoa_tab_view_create(const libcocoa_tab *tabs, size_t count);
/* Appends a detached view and copies its UTF-8 title. The destination
 * retains the view. The view must not already belong to a tab item.
 * An empty tab view starts by selecting the new item. */
bool libcocoa_tab_view_append(libcocoa_ref tabs, libcocoa_tab tab);
/* Removes a tab by its zero-based index. Keep an owned view reference if
 * it needs to survive removal. If the selection is removed, AppKit can
 * select another tab. The last removal leaves the tab view empty. */
bool libcocoa_tab_view_remove(libcocoa_ref tabs, size_t index);
typedef enum {
    LIBCOCOA_TAB_POSITION_TOP = 1,
    LIBCOCOA_TAB_POSITION_LEFT = 2,
    LIBCOCOA_TAB_POSITION_BOTTOM = 3,
    LIBCOCOA_TAB_POSITION_RIGHT = 4
} libcocoa_tab_position;
/* Sets the edge used for tab labels (macOS 10.12+). The selected tab and
 * its view remain in place. An unavailable or invalid setting returns false. */
bool libcocoa_tab_view_set_position(libcocoa_ref tabs, libcocoa_tab_position position);

/* Main thread. Allows AppKit to truncate displayed labels as needed.
 * Keeps the complete titles and the current selection. */
bool libcocoa_tab_view_set_truncates_labels(libcocoa_ref tabs, bool truncates);

/* Main thread. Sets a regular, small, or mini native tab control size.
 * Keeps the tab views and their selection. */
bool libcocoa_tab_view_set_size(libcocoa_ref tabs, libcocoa_control_size size);
/* The zero-based selection, or -1 when no tab is selected. */
ptrdiff_t libcocoa_tab_view_selected_index(libcocoa_ref tabs);
/* An out-of-range index returns false and leaves selection unchanged. */
bool libcocoa_tab_view_select(libcocoa_ref tabs, size_t index);
/* Copies a UTF-8 tab title. Invalid text or index leaves it unchanged.
 * The selected tab and its content view are kept in place. */
bool libcocoa_tab_view_set_title(libcocoa_ref tabs, size_t index, const char *title);
typedef void (*libcocoa_tab_selection_callback)(void *context, size_t index);
/* Reports a newly selected item, including after removal when the new
 * item occupies the same index. Keep context alive
 * while registered. Pass NULL to clear, including from the callback.
 * Returns false if an existing native delegate owns the tab view. */
bool libcocoa_tab_view_set_selection_callback(libcocoa_ref tabs, libcocoa_tab_selection_callback callback,
                                             void *context);

#ifdef __cplusplus
}
#endif

#endif
