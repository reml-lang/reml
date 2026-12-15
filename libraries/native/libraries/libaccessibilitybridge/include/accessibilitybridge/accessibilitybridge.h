#ifndef ACCESSIBILITYBRIDGE_ACCESSIBILITYBRIDGE_H
#define ACCESSIBILITYBRIDGE_ACCESSIBILITYBRIDGE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef uint64_t ab_id;
typedef struct ab_bridge ab_bridge;

typedef enum {
    AB_OK, AB_INVALID, AB_OUT_OF_MEMORY, AB_GONE, AB_REJECTED, AB_BUSY
} ab_result;

typedef enum {
    AB_GROUP, AB_BUTTON, AB_CHECKBOX, AB_TREE, AB_TREE_ROW, AB_MENU, AB_MENU_ITEM
} ab_role;

enum {
    AB_DISABLED = 1u << 0, AB_SELECTED = 1u << 1, AB_CHECKED = 1u << 2,
    AB_EXPANDED = 1u << 3, AB_HIDDEN = 1u << 4, AB_CHECKABLE = 1u << 5
};

typedef enum {
    AB_PRESS = 1u << 0, AB_FOCUS = 1u << 1, AB_SELECT = 1u << 2,
    AB_EXPAND = 1u << 3, AB_COLLAPSE = 1u << 4, AB_SHOW_MENU = 1u << 5
} ab_action;

typedef struct { double x, y, width, height; } ab_rect;

typedef struct {
    ab_id id, parent;
    const char *name;
    ab_role role;
    ab_rect bounds;
    unsigned state, actions;
} ab_node;

enum {
    AB_CHANGED_TREE = 1u << 0, AB_CHANGED_FOCUS = 1u << 1, AB_CHANGED_SELECTION = 1u << 2,
    AB_CHANGED_CHECK = 1u << 3, AB_CHANGED_EXPANSION = 1u << 4, AB_CHANGED_ENABLED = 1u << 5,
    AB_CHANGED_MENU = 1u << 6, AB_ADDED = 1u << 7, AB_REMOVED = 1u << 8,
    AB_DISCONNECTED = 1u << 9, AB_CHANGED_VISIBILITY = 1u << 10
};

typedef struct { ab_id id; unsigned changes; } ab_event;
typedef bool (*ab_action_handler)(void *context, ab_id id, ab_action action);
typedef void (*ab_observer)(void *context, const ab_event *events, size_t count);

/* Serialize access on one owner thread. A native connection must use its UI
 * thread. Action callbacks may replace the tree synchronously. Observers may
 * read the new tree, but cannot mutate it during a notification. */
ab_bridge *ab_create(ab_action_handler actions, void *context);
ab_result ab_destroy(ab_bridge *bridge);
ab_result ab_disconnect(ab_bridge *bridge);

/* Tree and names are copied. Zero is reserved for no parent or no focus.
 * The order of input nodes determines sibling order. IDs that have left
 * the tree cannot be reused in this connection. Bounds use view-local,
 * top-left logical points. Hidden ancestors also hide their descendants. */
ab_result ab_replace(ab_bridge *bridge, const ab_node *nodes, size_t count, ab_id root, ab_id focus);
ab_result ab_request(ab_bridge *bridge, ab_id id, ab_action action);

/* The observer slot belongs to one backend. Clearing it requires the
 * context used at registration. Notification arrays are borrowed. */
ab_result ab_observe(ab_bridge *bridge, ab_observer observer, void *context);
ab_result ab_unobserve(ab_bridge *bridge, void *context);

/* Nodes and child arrays are borrowed until the next accepted replacement
 * or disconnect. Node iteration is ordered by ID. Children retain UI order. */
ab_id ab_root(const ab_bridge *bridge);
ab_id ab_focus(const ab_bridge *bridge);
size_t ab_count(const ab_bridge *bridge);
const ab_node *ab_node_at(const ab_bridge *bridge, size_t index);
const ab_node *ab_find(const ab_bridge *bridge, ab_id id);
const ab_id *ab_children(const ab_bridge *bridge, ab_id id, size_t *count);
bool ab_visible(const ab_bridge *bridge, ab_id id);
ab_id ab_hit(const ab_bridge *bridge, double x, double y);

#ifdef __cplusplus
}
#endif
#endif
