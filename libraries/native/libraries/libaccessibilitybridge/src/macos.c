#include <accessibilitybridge/macos.h>
#include <libcocoa/canvas.h>
#include <libcocoa/panels.h>
#include "accesskit_tree.h"

#include <stdlib.h>

struct ab_macos {
    ab_bridge *bridge;
    struct accesskit_macos_subclassing_adapter *native;
    libcocoa_ref view;
    ab_id *menus;
    size_t menu_count;
    size_t references;
    bool focused;
    bool canvas;
};

typedef struct {
    ab_macos *adapter;
    ab_id id;
    unsigned action;
} queued_action;

static const libcocoa_ax_action canvas_actions[] = {
    LIBCOCOA_AX_ACTION_PRESS, LIBCOCOA_AX_ACTION_FOCUS, LIBCOCOA_AX_ACTION_SELECT,
    LIBCOCOA_AX_ACTION_EXPAND, LIBCOCOA_AX_ACTION_COLLAPSE, LIBCOCOA_AX_ACTION_SHOW_MENU
};

static const ab_action bridge_actions[] = {AB_PRESS, AB_FOCUS, AB_SELECT, AB_EXPAND, AB_COLLAPSE, AB_SHOW_MENU};

static struct accesskit_tree_update *make_update(void *opaque)
{
    const ab_macos *adapter = opaque;
    return ab_accesskit_tree(adapter->bridge, 1);
}

static void dispose_native(ab_macos *adapter)
{
    libcocoa_ax_close_menu_focus(adapter->view, 0);
    if (adapter->native) accesskit_macos_subclassing_adapter_free(adapter->native);
    if (adapter->canvas) libcocoa_canvas_ax_tree_detach(adapter->view);
    adapter->native = NULL;
    adapter->canvas = false;
    adapter->bridge = NULL;
    libcocoa_release(adapter->view);
    adapter->view = NULL;
    free(adapter->menus);
    adapter->menus = NULL;
    adapter->menu_count = 0;
}

static void release(ab_macos *adapter)
{
    if (--adapter->references == 0) free(adapter);
}

static void prepare_menu_focus(ab_macos *adapter)
{
    const ab_node *focused = adapter->focused ? ab_find(adapter->bridge, ab_focus(adapter->bridge)) : NULL;
    size_t count = 0;
    for (const ab_node *node = focused; node;
         node = ab_find(adapter->bridge, node->parent)) {
        if (node->role == AB_MENU) ++count;
    }
    ab_id *menus = count ? malloc(count * sizeof(*menus)) : NULL;
    if (menus) {
        size_t index = count;
        for (const ab_node *node = focused; node; node = ab_find(adapter->bridge, node->parent)) {
            if (node->role == AB_MENU) menus[--index] = node->id;
        }
    } else {
        count = 0;
    }
    size_t keep = 0;
    while (keep < count && keep < adapter->menu_count && menus[keep] == adapter->menus[keep]) ++keep;
    libcocoa_ax_close_menu_focus(adapter->view, keep);
    free(adapter->menus);
    adapter->menus = menus;
    adapter->menu_count = count;
}

static bool publish_canvas(ab_macos *adapter)
{
    const libcocoa_ax_node_role roles[] = {[AB_GROUP] = LIBCOCOA_AX_NODE_GROUP,
        [AB_BUTTON] = LIBCOCOA_AX_NODE_BUTTON, [AB_CHECKBOX] = LIBCOCOA_AX_NODE_CHECKBOX,
        [AB_TREE] = LIBCOCOA_AX_NODE_OUTLINE, [AB_TREE_ROW] = LIBCOCOA_AX_NODE_ROW,
        [AB_MENU] = LIBCOCOA_AX_NODE_MENU, [AB_MENU_ITEM] = LIBCOCOA_AX_NODE_MENU_ITEM};
    const size_t count = ab_count(adapter->bridge);
    if (!count || count > SIZE_MAX / sizeof(libcocoa_ax_node)) return false;
    libcocoa_ax_node *nodes = malloc(count * sizeof(*nodes));
    ab_id *pending = malloc(count * sizeof(*pending));
    if (!nodes || !pending) {
        free(pending);
        free(nodes);
        return false;
    }

    size_t remaining = 1, used = 0;
    pending[0] = ab_root(adapter->bridge);
    while (remaining) {
        const ab_node *node = ab_find(adapter->bridge, pending[--remaining]);
        unsigned actions = 0;
        for (size_t i = 0; i < sizeof(bridge_actions) / sizeof(*bridge_actions); ++i)
            if (node->actions & bridge_actions[i]) actions |= canvas_actions[i];
        const unsigned state = ((node->state & AB_DISABLED) ? LIBCOCOA_AX_NODE_DISABLED : 0) |
            ((node->state & AB_SELECTED) ? LIBCOCOA_AX_NODE_SELECTED : 0) |
            ((node->state & AB_CHECKED) ? LIBCOCOA_AX_NODE_CHECKED : 0) |
            ((node->state & AB_CHECKABLE) ? LIBCOCOA_AX_NODE_CHECKABLE : 0) |
            ((node->state & AB_EXPANDED) ? LIBCOCOA_AX_NODE_EXPANDED : 0) |
            ((node->state & AB_HIDDEN) ? LIBCOCOA_AX_NODE_HIDDEN : 0);
        const ab_rect rect = node->bounds;
        nodes[used++] = (libcocoa_ax_node){node->id, node->parent, node->name, roles[node->role],
            {rect.x, rect.y, rect.width, rect.height}, state, actions};
        size_t children_count;
        const ab_id *children = ab_children(adapter->bridge, node->id, &children_count);
        for (size_t i = children_count; i > 0; --i) pending[remaining++] = children[i - 1];
    }
    const bool published = libcocoa_canvas_ax_tree_replace(adapter->view, nodes, used,
        adapter->focused ? ab_focus(adapter->bridge) : 0);
    free(pending);
    free(nodes);
    return published;
}

static void notify_canvas(ab_macos *adapter, const ab_event *events, size_t count)
{
    bool layout_changed = false;
    for (size_t i = 0; i < count; ++i) {
        const ab_event event = events[i];
        layout_changed |= (event.changes & (AB_ADDED | AB_REMOVED | AB_CHANGED_VISIBILITY | AB_CHANGED_ENABLED)) != 0;
        if ((event.changes & AB_CHANGED_FOCUS) && adapter->focused)
            libcocoa_canvas_ax_tree_post(adapter->view, event.id, LIBCOCOA_AX_FOCUS);
        if (event.changes & AB_CHANGED_CHECK)
            libcocoa_canvas_ax_tree_post(adapter->view, event.id, LIBCOCOA_AX_VALUE);
        const ab_node *node = ab_find(adapter->bridge, event.id);
        if (node && node->role == AB_TREE_ROW && (event.changes & AB_CHANGED_EXPANSION))
            libcocoa_canvas_ax_tree_post(adapter->view, event.id,
                node->state & AB_EXPANDED ? LIBCOCOA_AX_ROW_EXPANDED : LIBCOCOA_AX_ROW_COLLAPSED);
        if (node && (event.changes & AB_CHANGED_SELECTION) && (node->state & AB_SELECTED)) {
            while (node && node->role != AB_TREE) node = ab_find(adapter->bridge, node->parent);
            if (node) libcocoa_canvas_ax_tree_post(adapter->view, node->id, LIBCOCOA_AX_ROW_SELECTION);
        }
    }
    if (layout_changed) libcocoa_canvas_ax_tree_post(adapter->view, 0, LIBCOCOA_AX_LAYOUT);
}

static void changed(void *opaque, const ab_event *events, size_t count)
{
    ab_macos *adapter = opaque;
    if (!count) return;
    if (events[0].changes & AB_DISCONNECTED) {
        dispose_native(adapter);
        return;
    }
    bool menus_changed = false;
    for (size_t i = 0; i < count; ++i) {
        if (events[i].changes & (AB_CHANGED_FOCUS | AB_CHANGED_MENU)) {
            menus_changed = true;
            break;
        }
    }
    if (menus_changed) prepare_menu_focus(adapter);
    struct accesskit_macos_queued_events *pending = NULL;
    if (adapter->canvas) {
        if (!publish_canvas(adapter)) return;
    } else {
        pending = accesskit_macos_subclassing_adapter_update_if_active(adapter->native, make_update, adapter);
    }
    if (menus_changed) libcocoa_ax_sync_menu_focus(adapter->view, adapter->menu_count != 0);
    if (adapter->canvas) notify_canvas(adapter, events, count);
    if (pending) accesskit_macos_queued_events_raise(pending);
}

static void deliver(void *opaque)
{
    queued_action *request = opaque;
    ab_macos *adapter = request->adapter;
    const ab_node *node = ab_find(adapter->bridge, request->id);
    if (node) {
        const ab_action action = adapter->canvas ? (ab_action)request->action : ab_accesskit_action(node, request->action);
        if (action) ab_request(adapter->bridge, request->id, action);
    }
    free(request);
    release(adapter);
}

static bool enqueue_action(ab_macos *adapter, ab_id id, unsigned action)
{
    if (!libcocoa_is_main_thread() || !adapter->bridge) return false;
    queued_action *next = malloc(sizeof(*next));
    if (!next) return false;
    *next = (queued_action){adapter, id, action};
    ++adapter->references;
    libcocoa_enqueue_main(deliver, next);
    return true;
}

static void schedule(struct accesskit_action_request *request, void *opaque)
{
    enqueue_action(opaque, request->target_node, request->action);
    accesskit_action_request_free(request);
}

static bool schedule_canvas(void *opaque, uint64_t id, libcocoa_ax_action action)
{
    for (size_t i = 0; i < sizeof(canvas_actions) / sizeof(*canvas_actions); ++i)
        if (canvas_actions[i] == action) return enqueue_action(opaque, id, bridge_actions[i]);
    return false;
}

static ab_macos *attach(ab_bridge *bridge, void *view, bool focused, bool canvas)
{
    if (!libcocoa_is_main_thread() || !ab_root(bridge) || !view) return NULL;
    ab_macos *adapter = calloc(1, sizeof(*adapter));
    if (!adapter) return NULL;
    adapter->references = 1;
    adapter->bridge = bridge;
    adapter->view = libcocoa_retain(view);
    if (ab_observe(bridge, changed, adapter) != AB_OK) {
        dispose_native(adapter);
        free(adapter);
        return NULL;
    }
    if (canvas) {
        adapter->canvas = libcocoa_canvas_ax_tree_attach(view, schedule_canvas, adapter);
        if (adapter->canvas && !publish_canvas(adapter)) {
            libcocoa_canvas_ax_tree_detach(view);
            adapter->canvas = false;
        }
    } else {
        adapter->native = accesskit_macos_subclassing_adapter_new(view, make_update, adapter, schedule, adapter);
    }
    if (!adapter->canvas && !adapter->native) {
        ab_unobserve(bridge, adapter);
        dispose_native(adapter);
        free(adapter);
        return NULL;
    }
    ab_macos_focus(adapter, focused);
    return adapter;
}

ab_macos *ab_macos_attach(ab_bridge *bridge, void *view, bool focused)
{
    return attach(bridge, view, focused, false);
}

ab_macos *ab_macos_attach_canvas(ab_bridge *bridge, void *canvas, bool focused)
{
    return attach(bridge, canvas, focused, true);
}

void ab_macos_focus(ab_macos *adapter, bool focused)
{
    if (!adapter || !adapter->bridge || !libcocoa_is_main_thread()) return;
    adapter->focused = focused;
    prepare_menu_focus(adapter);
    struct accesskit_macos_queued_events *pending = NULL;
    if (adapter->canvas) {
        if (!publish_canvas(adapter)) return;
    } else {
        pending = accesskit_macos_subclassing_adapter_update_view_focus_state(adapter->native, focused);
    }
    libcocoa_ax_sync_menu_focus(adapter->view, adapter->menu_count != 0);
    if (adapter->canvas && focused)
        libcocoa_canvas_ax_tree_post(adapter->view, ab_focus(adapter->bridge), LIBCOCOA_AX_FOCUS);
    if (pending) accesskit_macos_queued_events_raise(pending);
}

ab_result ab_macos_detach(ab_macos *adapter)
{
    if (!adapter) return AB_OK;
    if (!libcocoa_is_main_thread()) return AB_INVALID;
    if (adapter->bridge) {
        const ab_result result = ab_unobserve(adapter->bridge, adapter);
        if (result != AB_OK) return result;
    }
    dispose_native(adapter);
    release(adapter);
    return AB_OK;
}
