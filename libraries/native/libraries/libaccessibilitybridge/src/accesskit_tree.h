#ifndef AB_ACCESSKIT_TREE_H
#define AB_ACCESSKIT_TREE_H

#include <accessibilitybridge/accessibilitybridge.h>
#include <accesskit.h>

struct accesskit_tree_update *ab_accesskit_tree(const ab_bridge *bridge, double scale);
ab_action ab_accesskit_action(const ab_node *node, accesskit_action action);

#endif
