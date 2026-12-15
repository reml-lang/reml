#ifndef LIBCOCOA_POPUP_BUTTON_H
#define LIBCOCOA_POPUP_BUTTON_H

#include "panels.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Main thread. Returns an owned pop-up button and copies the UTF-8 titles
 * in order, including duplicates. The first item starts selected.
 * A zero count creates an empty button, and invalid UTF-8 returns NULL. */
libcocoa_ref libcocoa_popup_button_create(const char *const *titles, size_t count);
/* Appends a copied UTF-8 choice, allowing duplicate titles. Selects the
 * first choice on an empty button and otherwise preserves the selection. */
bool libcocoa_popup_button_append(libcocoa_ref button, const char *title);
/* Removes the choice at a zero-based index. Other selected items stay
 * selected. If removing the selected item, select the next choice or
 * the preceding choice at the end. Empty buttons have no selection. */
bool libcocoa_popup_button_remove(libcocoa_ref button, size_t index);

ptrdiff_t libcocoa_popup_button_selected_index(libcocoa_ref button);
/* Returns borrowed UTF-8 bytes for the current choice, or NULL if unselected. */
const char *libcocoa_popup_button_selected_title(libcocoa_ref button);
/* Uses a zero-based index, or -1 to deselect. Out-of-range input returns
 * false and preserves the selection. */
bool libcocoa_popup_button_select(libcocoa_ref button, ptrdiff_t index);
/* Controls whether the user can choose the item at the zero-based index.
 * Invalid indexes leave the menu unchanged. Does not select another item. */
bool libcocoa_popup_button_set_item_enabled(libcocoa_ref button, size_t index, bool enabled);
/* Copies an item's UTF-8 title without changing its identity, enabled
 * state, or selection. Renaming does not send the control's action. */
bool libcocoa_popup_button_set_item_title(libcocoa_ref button, size_t index, const char *title);
/* Invokes a C callback for the pop-up button's user action. Keep context
 * alive while registered. Pass NULL to clear. Selecting an index from C
 * does not invoke the callback. */
bool libcocoa_popup_button_set_callback(libcocoa_ref button, libcocoa_callback callback, void *context);

/* Main thread. Copies a UTF-8 item title at a zero-based insertion index.
 * Existing selection follows its item. The first item in an empty menu
 * is selected. Duplicate titles are allowed. No action is sent. */
bool libcocoa_popup_button_insert(libcocoa_ref button, size_t index, const char *title);

/* Main thread. Copies a UTF-8 tool tip to one item. Pass NULL to clear. */
bool libcocoa_popup_button_set_item_tooltip(libcocoa_ref button, size_t index, const char *tooltip);

/* Main thread. Associates a numeric identifier with an item. */
bool libcocoa_popup_button_set_item_tag(libcocoa_ref button, size_t index, long tag);
/* Selects the first item with this tag. No action is sent. */
bool libcocoa_popup_button_select_tag(libcocoa_ref button, long tag);
/* Returns the selected tag, or false with the output untouched if absent. */
bool libcocoa_popup_button_selected_tag(libcocoa_ref button, long *tag);

/* Main thread. Hides a menu item while preserving its index and tag.
 * To avoid displaying a hidden item as the current choice, select another
 * item before hiding the current one. No action is sent. */
bool libcocoa_popup_button_set_item_hidden(libcocoa_ref button, size_t index, bool hidden);

typedef enum {
    LIBCOCOA_POPUP_EDGE_LEFT,
    LIBCOCOA_POPUP_EDGE_BOTTOM,
    LIBCOCOA_POPUP_EDGE_RIGHT,
    LIBCOCOA_POPUP_EDGE_TOP,
} libcocoa_popup_edge;

/* Main thread. Suggests the opening edge of the menu. AppKit can choose
 * another side to keep the menu on screen. */
bool libcocoa_popup_button_set_preferred_edge(libcocoa_ref button, libcocoa_popup_edge edge);

#ifdef __cplusplus
}
#endif

#endif
