#include <accessibilitybridge/accessibilitybridge.h>

#include <math.h>
#include <stdlib.h>
#include <string.h>

#define AB_ALL_STATES (AB_DISABLED | AB_SELECTED | AB_CHECKED | AB_EXPANDED | AB_HIDDEN | AB_CHECKABLE)
#define AB_ALL_ACTIONS (AB_PRESS | AB_FOCUS | AB_SELECT | AB_EXPAND | AB_COLLAPSE | AB_SHOW_MENU)

typedef struct {
    ab_node node;
    size_t first, count;
    bool visible;
} entry;

typedef struct {
    entry *entries;
    ab_id *children;
    size_t *paint_order;
    size_t count;
    ab_id root, focus;
} tree;

struct ab_bridge {
    tree current;
    ab_id *seen;
    size_t seen_count;
    ab_action_handler action;
    void *action_context;
    ab_observer observer;
    void *observer_context;
    bool connected, dispatching, notifying;
};

static size_t index_of(const tree *t, ab_id id)
{
    size_t first = 0, end = t->count;
    while (first < end) {
        const size_t middle = first + (end - first) / 2;
        if (t->entries[middle].node.id < id) first = middle + 1;
        else end = middle;
    }
    return first < t->count && t->entries[first].node.id == id ? first : SIZE_MAX;
}

static int compare_entries(const void *a, const void *b)
{
    const ab_id left = ((const entry *)a)->node.id, right = ((const entry *)b)->node.id;
    return (left > right) - (left < right);
}

static void clear(tree *t)
{
    if (t->entries)
        for (size_t i = 0; i < t->count; ++i) free((void *)t->entries[i].node.name);
    free(t->entries);
    free(t->children);
    free(t->paint_order);
    *t = (tree){0};
}

static bool utf8(const char *text)
{
    if (!text) return false;
    const unsigned char *p = (const unsigned char *)text;
    while (*p) {
        const unsigned lead = *p++;
        if (lead < 0x80) continue;
        unsigned left, lower = 0x80, upper = 0xbf;
        if (lead >= 0xc2 && lead <= 0xdf) left = 1;
        else if (lead >= 0xe0 && lead <= 0xef) {
            left = 2;
            if (lead == 0xe0) lower = 0xa0;
            if (lead == 0xed) upper = 0x9f;
        } else if (lead >= 0xf0 && lead <= 0xf4) {
            left = 3;
            if (lead == 0xf0) lower = 0x90;
            if (lead == 0xf4) upper = 0x8f;
        } else return false;
        if (*p < lower || *p > upper) return false;
        ++p;
        while (--left) {
            if (*p < 0x80 || *p > 0xbf) return false;
            ++p;
        }
    }
    return true;
}

static bool valid_node(const ab_node *n, ab_id root)
{
    const ab_rect b = n->bounds;
    return n->id && (n->id == root) == (n->parent == 0) &&
        (unsigned)n->role <= AB_MENU_ITEM && !(n->state & ~AB_ALL_STATES) && !(n->actions & ~AB_ALL_ACTIONS) &&
        isfinite(b.x) && isfinite(b.y) && isfinite(b.width) && isfinite(b.height) &&
        b.width >= 0 && b.height >= 0 && isfinite(b.x + b.width) && isfinite(b.y + b.height) && utf8(n->name);
}

static ab_result copy_nodes(tree *t, const ab_node *nodes)
{
    for (size_t i = 0; i < t->count; ++i) {
        if (!valid_node(&nodes[i], t->root)) return AB_INVALID;
        const size_t length = strlen(nodes[i].name) + 1;
        char *name = malloc(length);
        if (!name) return AB_OUT_OF_MEMORY;
        memcpy(name, nodes[i].name, length);
        t->entries[i].node = nodes[i];
        t->entries[i].node.name = name;
    }
    qsort(t->entries, t->count, sizeof(*t->entries), compare_entries);
    for (size_t i = 1; i < t->count; ++i)
        if (t->entries[i - 1].node.id == t->entries[i].node.id) return AB_INVALID;
    return AB_OK;
}

static ab_result link_nodes(tree *t, const ab_node *nodes, size_t *queue)
{
    const size_t root = index_of(t, t->root);
    if (root == SIZE_MAX) return AB_INVALID;
    for (size_t i = 0; i < t->count; ++i) {
        if (!nodes[i].parent) continue;
        const size_t parent = index_of(t, nodes[i].parent);
        if (parent == SIZE_MAX) return AB_INVALID;
        ++t->entries[parent].count;
    }
    size_t start = 0;
    for (size_t i = 0; i < t->count; ++i) {
        t->entries[i].first = start;
        start += t->entries[i].count;
        queue[i] = t->entries[i].first;
    }
    for (size_t i = 0; i < t->count; ++i) {
        if (!nodes[i].parent) continue;
        const size_t parent = index_of(t, nodes[i].parent);
        t->children[queue[parent]++] = nodes[i].id;
    }
    queue[0] = root;
    t->entries[root].visible = !(t->entries[root].node.state & AB_HIDDEN);
    size_t used = 1;
    for (size_t i = 0; i < used; ++i) {
        const entry *p = &t->entries[queue[i]];
        for (size_t j = 0; j < p->count; ++j) {
            const size_t child = index_of(t, t->children[p->first + j]);
            t->entries[child].visible = p->visible && !(t->entries[child].node.state & AB_HIDDEN);
            queue[used++] = child;
        }
    }
    if (used != t->count || !t->entries[root].visible) return AB_INVALID;
    if (t->focus) {
        const size_t focus = index_of(t, t->focus);
        if (focus == SIZE_MAX || !t->entries[focus].visible) return AB_INVALID;
    }
    size_t pending = 1, order = 0;
    queue[0] = root;
    while (pending) {
        const size_t index = queue[--pending];
        t->paint_order[order++] = index;
        const entry *e = &t->entries[index];
        for (size_t j = e->count; j > 0; --j)
            queue[pending++] = index_of(t, t->children[e->first + j - 1]);
    }
    return AB_OK;
}

static ab_result prepare(tree *t, const ab_node *nodes, size_t count, ab_id root, ab_id focus)
{
    if (!nodes || !count || !root || count > SIZE_MAX / sizeof(entry) ||
        count > SIZE_MAX / sizeof(ab_id) || count > SIZE_MAX / sizeof(size_t)) return AB_INVALID;
    *t = (tree){.count = count, .root = root, .focus = focus};
    t->entries = calloc(count, sizeof(*t->entries));
    t->children = malloc(count * sizeof(*t->children));
    t->paint_order = malloc(count * sizeof(*t->paint_order));
    size_t *queue = malloc(count * sizeof(*queue));
    ab_result result = AB_OUT_OF_MEMORY;
    if (t->entries && t->children && t->paint_order && queue) {
        result = copy_nodes(t, nodes);
        if (result == AB_OK) result = link_nodes(t, nodes, queue);
    }
    free(queue);
    return result;
}

static ab_result update_history(const ab_bridge *bridge, const tree *next, ab_id **out, size_t *count)
{
    if (next->count > SIZE_MAX / sizeof(ab_id) - bridge->seen_count) return AB_OUT_OF_MEMORY;
    ab_id *ids = malloc((bridge->seen_count + next->count) * sizeof(*ids));
    if (!ids) return AB_OUT_OF_MEMORY;
    size_t previous = 0, current = 0, used = 0;
    while (previous < bridge->seen_count || current < next->count) {
        if (previous == bridge->seen_count ||
            (current < next->count && next->entries[current].node.id < bridge->seen[previous])) {
            ids[used++] = next->entries[current++].node.id;
            continue;
        }
        const ab_id id = bridge->seen[previous++];
        if (current < next->count && next->entries[current].node.id == id) {
            if (index_of(&bridge->current, id) == SIZE_MAX) {
                free(ids);
                return AB_INVALID;
            }
            ++current;
        }
        ids[used++] = id;
    }
    *out = ids;
    *count = used;
    return AB_OK;
}

static unsigned state_changes(const entry *before, const entry *after)
{
    const unsigned changed = before->node.state ^ after->node.state;
    unsigned result = 0;
    if (changed & AB_SELECTED) result |= AB_CHANGED_SELECTION;
    if (changed & (AB_CHECKED | AB_CHECKABLE)) result |= AB_CHANGED_CHECK;
    if (changed & AB_EXPANDED) result |= AB_CHANGED_EXPANSION;
    if (changed & AB_DISABLED) result |= AB_CHANGED_ENABLED;
    if (before->visible != after->visible) result |= AB_CHANGED_VISIBILITY;
    if (after->node.role == AB_MENU && (result & (AB_CHANGED_VISIBILITY | AB_CHANGED_EXPANSION)))
        result |= AB_CHANGED_MENU;
    return result;
}

static ab_event *events_for(const tree *before, const tree *after, size_t *count)
{
    const size_t capacity = SIZE_MAX / sizeof(ab_event);
    if (before->count > capacity - 2 || after->count > capacity - 2 - before->count) return NULL;
    ab_event *events = malloc((before->count + after->count + 2) * sizeof(*events));
    if (!events) return NULL;
    size_t used = 0;
    events[used++] = (ab_event){after->root, AB_CHANGED_TREE};
    for (size_t i = 0; i < before->count; ++i) {
        const entry *e = &before->entries[i];
        if (index_of(after, e->node.id) == SIZE_MAX)
            events[used++] = (ab_event){e->node.id, AB_REMOVED | (e->node.role == AB_MENU ? AB_CHANGED_MENU : 0)};
    }
    for (size_t i = 0; i < after->count; ++i) {
        const entry *e = &after->entries[i];
        const size_t previous = index_of(before, e->node.id);
        const unsigned changes = previous != SIZE_MAX ? state_changes(&before->entries[previous], e) :
            AB_ADDED | (e->node.role == AB_MENU ? AB_CHANGED_MENU : 0);
        if (changes) events[used++] = (ab_event){e->node.id, changes};
    }
    if (before->focus != after->focus) events[used++] = (ab_event){after->focus, AB_CHANGED_FOCUS};
    *count = used;
    return events;
}

static void notify(ab_bridge *bridge, const ab_event *events, size_t count)
{
    if (!bridge->observer) return;
    bridge->notifying = true;
    bridge->observer(bridge->observer_context, events, count);
    bridge->notifying = false;
}

ab_bridge *ab_create(ab_action_handler actions, void *context)
{
    ab_bridge *bridge = calloc(1, sizeof(*bridge));
    if (bridge) {
        bridge->action = actions;
        bridge->action_context = context;
        bridge->connected = true;
    }
    return bridge;
}

ab_result ab_replace(ab_bridge *bridge, const ab_node *nodes, size_t count, ab_id root, ab_id focus)
{
    if (!bridge || !bridge->connected) return AB_GONE;
    if (bridge->notifying) return AB_BUSY;
    tree next = {0};
    ab_id *seen = NULL;
    ab_event *events = NULL;
    size_t seen_count, event_count;
    ab_result result = prepare(&next, nodes, count, root, focus);
    if (result == AB_OK) result = update_history(bridge, &next, &seen, &seen_count);
    if (result == AB_OK && bridge->observer) {
        events = events_for(&bridge->current, &next, &event_count);
        if (!events) result = AB_OUT_OF_MEMORY;
    }
    if (result != AB_OK) {
        clear(&next);
        free(seen);
        return result;
    }
    clear(&bridge->current);
    free(bridge->seen);
    bridge->current = next;
    bridge->seen = seen;
    bridge->seen_count = seen_count;
    if (events) notify(bridge, events, event_count);
    free(events);
    return AB_OK;
}

ab_result ab_request(ab_bridge *bridge, ab_id id, ab_action action)
{
    if (!bridge || !bridge->connected) return AB_GONE;
    if (bridge->dispatching || bridge->notifying) return AB_BUSY;
    const unsigned bit = (unsigned)action;
    if (!bit || (bit & (bit - 1)) || (bit & ~AB_ALL_ACTIONS)) return AB_INVALID;
    const size_t index = index_of(&bridge->current, id);
    if (index == SIZE_MAX) return AB_GONE;
    const entry *e = &bridge->current.entries[index];
    const ab_node *n = &e->node;
    if (!e->visible || n->state & AB_DISABLED || !(n->actions & bit) || !bridge->action ||
        (action == AB_EXPAND && n->state & AB_EXPANDED) || (action == AB_COLLAPSE && !(n->state & AB_EXPANDED)))
        return AB_REJECTED;
    bridge->dispatching = true;
    const bool success = bridge->action(bridge->action_context, id, action);
    bridge->dispatching = false;
    return success ? AB_OK : AB_REJECTED;
}

ab_result ab_observe(ab_bridge *bridge, ab_observer observer, void *context)
{
    if (!bridge || !bridge->connected) return AB_GONE;
    if (!observer) return AB_INVALID;
    if (bridge->observer || bridge->notifying || bridge->dispatching) return AB_BUSY;
    bridge->observer = observer;
    bridge->observer_context = context;
    return AB_OK;
}

ab_result ab_unobserve(ab_bridge *bridge, void *context)
{
    if (!bridge) return AB_INVALID;
    if (bridge->notifying || bridge->dispatching) return AB_BUSY;
    if (!bridge->observer || bridge->observer_context != context) return AB_GONE;
    bridge->observer = NULL;
    bridge->observer_context = NULL;
    return AB_OK;
}

ab_result ab_disconnect(ab_bridge *bridge)
{
    if (!bridge) return AB_INVALID;
    if (bridge->dispatching || bridge->notifying) return AB_BUSY;
    if (!bridge->connected) return AB_OK;
    bridge->connected = false;
    clear(&bridge->current);
    const ab_event event = {0, AB_DISCONNECTED};
    notify(bridge, &event, 1);
    bridge->observer = NULL;
    bridge->observer_context = NULL;
    return AB_OK;
}

ab_result ab_destroy(ab_bridge *bridge)
{
    if (!bridge) return AB_OK;
    const ab_result result = ab_disconnect(bridge);
    if (result != AB_OK) return result;
    free(bridge->seen);
    free(bridge);
    return AB_OK;
}

ab_id ab_root(const ab_bridge *b) { return b ? b->current.root : 0; }
ab_id ab_focus(const ab_bridge *b) { return b ? b->current.focus : 0; }
size_t ab_count(const ab_bridge *b) { return b ? b->current.count : 0; }

const ab_node *ab_node_at(const ab_bridge *b, size_t index)
{
    return b && index < b->current.count ? &b->current.entries[index].node : NULL;
}

const ab_node *ab_find(const ab_bridge *b, ab_id id)
{
    return b ? ab_node_at(b, index_of(&b->current, id)) : NULL;
}

const ab_id *ab_children(const ab_bridge *b, ab_id id, size_t *count)
{
    if (!count) return NULL;
    *count = 0;
    const size_t index = b ? index_of(&b->current, id) : SIZE_MAX;
    if (index == SIZE_MAX) return NULL;
    const entry *e = &b->current.entries[index];
    *count = e->count;
    return e->count ? b->current.children + e->first : NULL;
}

bool ab_visible(const ab_bridge *b, ab_id id)
{
    const size_t index = b ? index_of(&b->current, id) : SIZE_MAX;
    return index != SIZE_MAX && b->current.entries[index].visible;
}

ab_id ab_hit(const ab_bridge *b, double x, double y)
{
    const ab_id id = ab_root(b);
    if (!id || !isfinite(x) || !isfinite(y)) return 0;
    const ab_rect root = ab_find(b, id)->bounds;
    if (x < root.x || y < root.y || x >= root.x + root.width || y >= root.y + root.height) return 0;
    for (size_t i = b->current.count; i > 0; --i) {
        const entry *e = &b->current.entries[b->current.paint_order[i - 1]];
        const ab_rect a = e->node.bounds;
        if (e->visible && x >= a.x && y >= a.y && x < a.x + a.width && y < a.y + a.height)
            return e->node.id;
    }
    return 0;
}
