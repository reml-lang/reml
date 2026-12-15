#include "accesskit_tree.h"

static accesskit_role native_role(const ab_node *node)
{
    static const accesskit_role roles[] = {
        [AB_GROUP] = ACCESSKIT_ROLE_GROUP, [AB_BUTTON] = ACCESSKIT_ROLE_BUTTON,
        [AB_CHECKBOX] = ACCESSKIT_ROLE_CHECK_BOX, [AB_TREE] = ACCESSKIT_ROLE_TREE,
        [AB_TREE_ROW] = ACCESSKIT_ROLE_TREE_ITEM, [AB_MENU] = ACCESSKIT_ROLE_MENU,
        [AB_MENU_ITEM] = ACCESSKIT_ROLE_MENU_ITEM,
    };
    if (node->role == AB_MENU_ITEM && node->state & (AB_CHECKABLE | AB_CHECKED))
        return ACCESSKIT_ROLE_MENU_ITEM_CHECK_BOX;
    return roles[node->role];
}

static void actions(struct accesskit_node *native, const ab_node *node)
{
    if (node->state & AB_DISABLED) return;
    if (node->actions & (AB_PRESS | AB_SELECT | AB_SHOW_MENU))
        accesskit_node_add_action(native, ACCESSKIT_ACTION_CLICK);
    if (node->actions & AB_FOCUS) accesskit_node_add_action(native, ACCESSKIT_ACTION_FOCUS);
    if (node->actions & AB_EXPAND && !(node->state & AB_EXPANDED))
        accesskit_node_add_action(native, ACCESSKIT_ACTION_EXPAND);
    if (node->actions & AB_COLLAPSE && node->state & AB_EXPANDED)
        accesskit_node_add_action(native, ACCESSKIT_ACTION_COLLAPSE);
    if (node->actions & AB_SHOW_MENU) accesskit_node_add_action(native, ACCESSKIT_ACTION_SHOW_CONTEXT_MENU);
}

struct accesskit_tree_update *ab_accesskit_tree(const ab_bridge *bridge, double scale)
{
    const ab_id root = ab_root(bridge), focus = ab_focus(bridge);
    const size_t count = ab_count(bridge);
    struct accesskit_tree_update *update = accesskit_tree_update_with_capacity_and_focus(count, focus ? focus : root);
    accesskit_tree_update_set_tree_info(update, accesskit_tree_info_new(root));
    for (size_t i = 0; i < count; ++i) {
        const ab_node *node = ab_node_at(bridge, i);
        if (!ab_visible(bridge, node->id)) continue;
        struct accesskit_node *native = accesskit_node_new(native_role(node));
        accesskit_node_set_label(native, node->name);
        const ab_rect rect = node->bounds;
        accesskit_node_set_bounds(native, (struct accesskit_rect){rect.x * scale, rect.y * scale,
            (rect.x + rect.width) * scale, (rect.y + rect.height) * scale});
        if (node->state & AB_DISABLED) accesskit_node_set_disabled(native);
        if (node->role == AB_TREE_ROW || node->actions & AB_SELECT)
            accesskit_node_set_selected(native, (node->state & AB_SELECTED) != 0);
        if (node->role == AB_CHECKBOX || node->state & (AB_CHECKABLE | AB_CHECKED))
            accesskit_node_set_toggled(native, node->state & AB_CHECKED ? ACCESSKIT_TOGGLED_TRUE : ACCESSKIT_TOGGLED_FALSE);
        if (node->actions & (AB_EXPAND | AB_COLLAPSE))
            accesskit_node_set_expanded(native, (node->state & AB_EXPANDED) != 0);
        if (node->actions & AB_SHOW_MENU) accesskit_node_set_has_popup(native, ACCESSKIT_HAS_POPUP_MENU);
        actions(native, node);
        size_t length;
        const ab_id *children = ab_children(bridge, node->id, &length);
        for (size_t j = 0; j < length; ++j)
            if (ab_visible(bridge, children[j])) accesskit_node_push_child(native, children[j]);
        accesskit_tree_update_push_node(update, node->id, native);
    }
    return update;
}

ab_action ab_accesskit_action(const ab_node *node, accesskit_action action)
{
    switch (action) {
        case ACCESSKIT_ACTION_CLICK:
            if (node->actions & AB_PRESS) return AB_PRESS;
            if (node->actions & AB_SELECT) return AB_SELECT;
            return AB_SHOW_MENU;
        case ACCESSKIT_ACTION_FOCUS: return AB_FOCUS;
        case ACCESSKIT_ACTION_EXPAND: return AB_EXPAND;
        case ACCESSKIT_ACTION_COLLAPSE: return AB_COLLAPSE;
        case ACCESSKIT_ACTION_SHOW_CONTEXT_MENU: return AB_SHOW_MENU;
        default: return 0;
    }
}
