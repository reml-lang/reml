#ifndef LIBCOCOA_CANVAS_H
#define LIBCOCOA_CANVAS_H

#include "drawing.h"
#include "native.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef enum {
    LIBCOCOA_POINTER_DOWN, LIBCOCOA_POINTER_UP, LIBCOCOA_POINTER_MOVE, LIBCOCOA_POINTER_LEAVE
} libcocoa_pointer_event;

typedef enum {
    LIBCOCOA_KEY_TAB, LIBCOCOA_KEY_SPACE, LIBCOCOA_KEY_ENTER, LIBCOCOA_KEY_ESCAPE,
    LIBCOCOA_KEY_LEFT, LIBCOCOA_KEY_RIGHT, LIBCOCOA_KEY_DOWN, LIBCOCOA_KEY_UP
} libcocoa_key;

typedef enum {
    LIBCOCOA_AX_CHECKBOX, LIBCOCOA_AX_RADIO_GROUP, LIBCOCOA_AX_RADIO_BUTTON,
    LIBCOCOA_AX_BUTTON, LIBCOCOA_AX_STATIC_TEXT
} libcocoa_accessibility_role;

typedef enum {
    LIBCOCOA_AX_FOCUS, LIBCOCOA_AX_VALUE, LIBCOCOA_AX_SELECTION, LIBCOCOA_AX_LAYOUT,
    LIBCOCOA_AX_ROW_EXPANDED, LIBCOCOA_AX_ROW_COLLAPSED, LIBCOCOA_AX_ROW_SELECTION
} libcocoa_accessibility_event;

typedef struct {
    libcocoa_drawing_rect bounds;
    libcocoa_ref parent;
    const char *label;
    const char *text;
    bool enabled;
    bool focused;
    bool checked;
} libcocoa_accessibility_info;

typedef struct {
    void (*resize)(void *context, double width, double height);
    void (*draw)(void *context, libcocoa_drawing_ref drawing, libcocoa_drawing_rect dirty);
    void (*pointer)(void *context, libcocoa_pointer_event event, double x, double y);
    bool (*key)(void *context, libcocoa_key key, bool down, bool shift, bool modified, bool repeat);
    void (*focus)(void *context, bool gained);
    bool (*accessibility_info)(void *context, uint32_t id, libcocoa_accessibility_info *info);
    libcocoa_ref (*child)(void *context, uint32_t id, bool selected, size_t index);
    libcocoa_ref (*focused_element)(void *context);
    libcocoa_ref (*hit_test)(void *context, double x, double y);
    void (*focus_element)(void *context, uint32_t id);
    bool (*press_element)(void *context, uint32_t id);
} libcocoa_canvas_callbacks;

/* Owned. Coordinates have a top-left origin. Invalidate before freeing the
 * callback context, including when an accessibility client may retain elements. */
libcocoa_ref libcocoa_canvas_create(double width, double height,
                                    const libcocoa_canvas_callbacks *callbacks, void *context);
/* An overlay still handles input and exposes accessibility elements. */
void libcocoa_canvas_set_opaque(libcocoa_ref canvas, bool opaque);
void libcocoa_canvas_invalidate(libcocoa_ref canvas);
void libcocoa_canvas_redraw(libcocoa_ref canvas);
bool libcocoa_canvas_key_window(libcocoa_ref canvas);
bool libcocoa_canvas_focused(libcocoa_ref canvas);
void libcocoa_canvas_take_focus(libcocoa_ref canvas);
void libcocoa_window_set_content(libcocoa_ref window, libcocoa_ref content);

/* A canvas is the root group. Extra elements are owned by the caller. */
libcocoa_ref libcocoa_canvas_ax_element(libcocoa_ref canvas, uint32_t id, libcocoa_accessibility_role role);
void libcocoa_ax_post(libcocoa_ref element, libcocoa_accessibility_event event);

typedef enum {
    LIBCOCOA_AX_NODE_GROUP, LIBCOCOA_AX_NODE_BUTTON, LIBCOCOA_AX_NODE_CHECKBOX,
    LIBCOCOA_AX_NODE_OUTLINE, LIBCOCOA_AX_NODE_ROW, LIBCOCOA_AX_NODE_MENU, LIBCOCOA_AX_NODE_MENU_ITEM
} libcocoa_ax_node_role;

typedef enum {
    LIBCOCOA_AX_ACTION_PRESS = 1u << 0, LIBCOCOA_AX_ACTION_FOCUS = 1u << 1,
    LIBCOCOA_AX_ACTION_SELECT = 1u << 2, LIBCOCOA_AX_ACTION_EXPAND = 1u << 3,
    LIBCOCOA_AX_ACTION_COLLAPSE = 1u << 4, LIBCOCOA_AX_ACTION_SHOW_MENU = 1u << 5
} libcocoa_ax_action;

enum {
    LIBCOCOA_AX_NODE_DISABLED = 1u << 0, LIBCOCOA_AX_NODE_SELECTED = 1u << 1,
    LIBCOCOA_AX_NODE_CHECKED = 1u << 2, LIBCOCOA_AX_NODE_EXPANDED = 1u << 3,
    LIBCOCOA_AX_NODE_CHECKABLE = 1u << 4, LIBCOCOA_AX_NODE_HIDDEN = 1u << 5
};

typedef struct {
    uint64_t id, parent;
    const char *label;
    libcocoa_ax_node_role role;
    libcocoa_drawing_rect bounds;
    unsigned state, actions;
} libcocoa_ax_node;

typedef bool (*libcocoa_ax_action_handler)(void *context, uint64_t id, libcocoa_ax_action action);

/* Main thread only. Attach to a canvas without another AX provider. Detach
 * before freeing the action context. Publish nodes in parent-first display
 * order with nonzero IDs and zero for the root's parent or no focus.
 * The provider copies the snapshot and preserves live element identities.
 * Do not reuse removed IDs in the same attachment. */
bool libcocoa_canvas_ax_tree_attach(libcocoa_ref canvas, libcocoa_ax_action_handler action, void *context);
bool libcocoa_canvas_ax_tree_replace(libcocoa_ref canvas, const libcocoa_ax_node *nodes, size_t count, uint64_t focus);
void libcocoa_canvas_ax_tree_detach(libcocoa_ref canvas);
void libcocoa_canvas_ax_tree_post(libcocoa_ref canvas, uint64_t id, libcocoa_accessibility_event event);

/* On the main thread, close tracked menus beyond the retained ancestor count
 * before updating or removing the accessibility provider. Then sync the new
 * focus after publishing the tree. Pass false when focus is outside a menu. */
void libcocoa_ax_close_menu_focus(libcocoa_ref view, size_t keep);
void libcocoa_ax_sync_menu_focus(libcocoa_ref view, bool track);

#ifdef __cplusplus
}
#endif

#endif
