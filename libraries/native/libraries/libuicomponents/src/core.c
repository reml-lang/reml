#include <uicomponents/core.h>

#include <stddef.h>
#include <stdlib.h>
#include <string.h>

typedef struct Node Node;
typedef struct { Node *first, *last; } Children;
typedef struct { UicId owner, panel, previous_focus; } Popup;

struct Node {
    UicId id;
    UicNode spec;
    Node *parent, *previous, *next;
    Children children;
    bool visible, enabled;
};

struct UicContext {
    Node **nodes;              /* Live nodes in ID order. */
    size_t count, capacity;
    UicId last_id;
    Children roots;
    UicRect viewport;
    UicId focus, hover, pointer_press, key_press;
    UicKey pressed_key;
    Popup *popups;
    size_t popup_count, popup_capacity;
    bool dismiss_press;
};

static size_t lower_bound(const UicContext *ui, UicId id)
{
    size_t first = 0, end = ui->count;
    while (first < end) {
        const size_t middle = first + (end - first) / 2;
        if (ui->nodes[middle]->id < id) first = middle + 1;
        else end = middle;
    }
    return first;
}

static Node *find_node(const UicContext *ui, UicId id)
{
    if (id == UIC_NONE) return NULL;
    const size_t index = lower_bound(ui, id);
    return index < ui->count && ui->nodes[index]->id == id ? ui->nodes[index] : NULL;
}

static char *copy_label(const char *label)
{
    if (!label) return NULL;
    const size_t size = strlen(label) + 1;
    char *copy = malloc(size);
    if (copy) memcpy(copy, label, size);
    return copy;
}

static float minf(float a, float b) { return a < b ? a : b; }
static float maxf(float a, float b) { return a > b ? a : b; }

static UicRect intersection(UicRect a, UicRect b)
{
    const float x = maxf(a.x, b.x), y = maxf(a.y, b.y);
    return (UicRect){x, y, maxf(0, minf(a.x + a.width, b.x + b.width) - x),
                           maxf(0, minf(a.y + a.height, b.y + b.height) - y)};
}

bool uic_contains(UicRect rect, float x, float y)
{
    return x >= rect.x && y >= rect.y && x < rect.x + rect.width && y < rect.y + rect.height;
}

static const Popup *popup_for_panel(const UicContext *ui, UicId panel);

static bool inspect(const UicContext *ui, const Node *node, UicEntry *entry)
{
    UicRect bounds = node->spec.bounds;
    UicRect clip = bounds;
    bool enabled = node->enabled;
    if (!node->visible) return false;
    for (const Node *parent = node->parent; parent; parent = parent->parent) {
        if (!parent->visible) return false;
        const UicRect outer = parent->spec.bounds;
        bounds.x += outer.x;
        bounds.y += outer.y;
        clip.x += outer.x;
        clip.y += outer.y;
        if (parent->spec.clip_children) clip = intersection(clip, outer);
        enabled = enabled && parent->enabled;
    }
    clip = intersection(clip, ui->viewport);
    if (clip.width <= 0 || clip.height <= 0) return false;
    const Popup *popup = node->parent ? NULL : popup_for_panel(ui, node->id);
    *entry = (UicEntry){
        .id = node->id, .parent = popup ? popup->owner : node->spec.parent, .bounds = bounds, .clip = clip,
        .label = node->spec.label, .enabled = enabled, .hovered = ui->hover == node->id,
        .focused = ui->focus == node->id,
        .pressed = ui->key_press == node->id
            || (ui->pointer_press == node->id && ui->hover == node->id)
    };
    return true;
}

static bool actionable(const Node *node)
{
    return node && node->spec.behavior && node->spec.behavior->action;
}

static const Node *root_of(const Node *node)
{
    while (node && node->parent) node = node->parent;
    return node;
}

static const Popup *popup_for_panel(const UicContext *ui, UicId panel)
{
    for (size_t i = 0; i < ui->popup_count; ++i)
        if (ui->popups[i].panel == panel) return &ui->popups[i];
    return NULL;
}

static bool available(const UicContext *ui, const Node *node)
{
    UicEntry entry;
    return actionable(node) && (!ui->popup_count || popup_for_panel(ui, root_of(node)->id)) &&
        inspect(ui, node, &entry) && entry.enabled;
}

static void close_popups_from(UicContext *ui, size_t first)
{
    if (first >= ui->popup_count) return;
    const UicId previous = ui->popups[first].previous_focus;
    while (ui->popup_count > first) {
        Node *panel = find_node(ui, ui->popups[--ui->popup_count].panel);
        if (panel) panel->visible = false;
    }
    uic_cancel_input(ui);
    ui->focus = available(ui, find_node(ui, previous)) ? previous : UIC_NONE;
}

static void discard_unavailable_state(UicContext *ui)
{
    for (size_t i = 0; i < ui->popup_count; ++i) {
        UicEntry owner, panel;
        if (!uic_inspect(ui, ui->popups[i].owner, &owner) || !owner.enabled ||
            !uic_inspect(ui, ui->popups[i].panel, &panel) || !panel.enabled) {
            close_popups_from(ui, i);
            break;
        }
    }
    if (!available(ui, find_node(ui, ui->focus))) ui->focus = UIC_NONE;
    if (!available(ui, find_node(ui, ui->hover))) ui->hover = UIC_NONE;
    if (!available(ui, find_node(ui, ui->pointer_press))) ui->pointer_press = UIC_NONE;
    if (!available(ui, find_node(ui, ui->key_press))) ui->key_press = UIC_NONE;
}

UicContext *uic_create(float width, float height)
{
    UicContext *ui = calloc(1, sizeof(*ui));
    if (ui) uic_resize(ui, width, height);
    return ui;
}

static void dispose(Node *node)
{
    const UicBehavior *behavior = node->spec.behavior;
    if (behavior && behavior->dispose) behavior->dispose(node->spec.data);
    free((char *)node->spec.label);
    free(node);
}

void uic_destroy(UicContext *ui)
{
    if (!ui) return;
    for (size_t i = ui->count; i > 0; --i) dispose(ui->nodes[i - 1]);
    free(ui->popups);
    free(ui->nodes);
    free(ui);
}

void uic_resize(UicContext *ui, float width, float height)
{
    ui->viewport = (UicRect){0, 0, maxf(0, width), maxf(0, height)};
    discard_unavailable_state(ui);
}

static Children *children_of(UicContext *ui, Node *parent)
{
    return parent ? &parent->children : &ui->roots;
}

UicId uic_add(UicContext *ui, UicNode spec)
{
    Node *parent = find_node(ui, spec.parent);
    if ((spec.parent && !parent) || ui->last_id == UINT64_MAX) return UIC_NONE;
    if (ui->count == ui->capacity) {
        if (ui->capacity > SIZE_MAX / sizeof(*ui->nodes) / 2) return UIC_NONE;
        const size_t capacity = ui->capacity ? ui->capacity * 2 : 16;
        Node **nodes = realloc(ui->nodes, capacity * sizeof(*nodes));
        if (!nodes) return UIC_NONE;
        ui->nodes = nodes;
        ui->capacity = capacity;
    }

    Node *node = malloc(sizeof(*node));
    if (!node) return UIC_NONE;
    char *label = copy_label(spec.label);
    if (spec.label && !label) {
        free(node);
        return UIC_NONE;
    }
    spec.label = label;
    Children *children = children_of(ui, parent);
    *node = (Node){
        .id = ++ui->last_id, .spec = spec, .parent = parent, .previous = children->last,
        .visible = true, .enabled = true
    };
    if (children->last) children->last->next = node;
    else children->first = node;
    children->last = node;
    ui->nodes[ui->count++] = node;
    return node->id;
}

static void unlink_node(UicContext *ui, Node *node)
{
    Children *siblings = children_of(ui, node->parent);
    if (node->previous) node->previous->next = node->next;
    else siblings->first = node->next;
    if (node->next) node->next->previous = node->previous;
    else siblings->last = node->previous;
}

bool uic_move_before(UicContext *ui, UicId id, UicId before)
{
    Node *node = find_node(ui, id), *next = find_node(ui, before);
    if (!node || (before && (!next || node->parent != next->parent))) return false;
    if (node == next || node->next == next) return true;
    Children *siblings = children_of(ui, node->parent);
    unlink_node(ui, node);
    node->previous = next ? next->previous : siblings->last;
    node->next = next;
    if (node->previous) node->previous->next = node;
    else siblings->first = node;
    if (next) next->previous = node;
    else siblings->last = node;
    return true;
}

void uic_remove(UicContext *ui, UicId id)
{
    Node *root = find_node(ui, id);
    if (!root) return;
    Node *node = root;
    for (;;) {
        if (node->children.last) {
            node = node->children.last;
            continue;
        }
        const size_t index = lower_bound(ui, node->id);
        memmove(ui->nodes + index, ui->nodes + index + 1,
                (ui->count - index - 1) * sizeof(*ui->nodes));
        --ui->count;
        const bool finished = node == root;
        Node *parent = node->parent;
        unlink_node(ui, node);
        dispose(node);
        if (finished) break;
        node = parent;
    }
    discard_unavailable_state(ui);
}

void *uic_node_data(const UicContext *ui, UicId id, const UicBehavior *behavior)
{
    const Node *node = find_node(ui, id);
    return node && node->spec.behavior == behavior ? node->spec.data : NULL;
}

UicId uic_first_child(const UicContext *ui, UicId parent)
{
    const Node *node = find_node(ui, parent);
    const Node *child = parent == UIC_NONE ? ui->roots.first : node ? node->children.first : NULL;
    return child ? child->id : UIC_NONE;
}

UicId uic_next_sibling(const UicContext *ui, UicId id)
{
    const Node *node = find_node(ui, id);
    return node && node->next ? node->next->id : UIC_NONE;
}

void uic_set_bounds(UicContext *ui, UicId id, UicRect bounds)
{
    Node *node = find_node(ui, id);
    if (!node) return;
    node->spec.bounds = bounds;
    discard_unavailable_state(ui);
}

void uic_set_visible(UicContext *ui, UicId id, bool visible)
{
    Node *node = find_node(ui, id);
    if (!node) return;
    node->visible = visible;
    discard_unavailable_state(ui);
}

void uic_set_enabled(UicContext *ui, UicId id, bool enabled)
{
    Node *node = find_node(ui, id);
    if (!node) return;
    node->enabled = enabled;
    discard_unavailable_state(ui);
}

bool uic_set_label(UicContext *ui, UicId id, const char *label)
{
    Node *node = find_node(ui, id);
    if (!node) return false;
    char *copy = copy_label(label);
    if (label && !copy) return false;
    free((char *)node->spec.label);
    node->spec.label = copy;
    return true;
}

static const Node *next_in_branch(const Node *node, const Node *root)
{
    if (node->visible && node->children.first) return node->children.first;
    for (; node != root; node = node->parent)
        if (node->next) return node->next;
    return NULL;
}

static void visit_branch(const UicContext *ui, const Node *root, UicVisit visit, void *data)
{
    for (const Node *node = root; node; node = next_in_branch(node, root)) {
        UicEntry entry;
        if (inspect(ui, node, &entry)) visit(data, &entry);
    }
}

static void visit_popups(const UicContext *ui, UicVisit visit, void *data)
{
    for (size_t i = 0; i < ui->popup_count; ++i)
        visit_branch(ui, find_node(ui, ui->popups[i].panel), visit, data);
}

static void visit_contents(const UicContext *ui, UicVisit visit, void *data)
{
    for (const Node *root = ui->roots.first; root; root = root->next)
        if (!popup_for_panel(ui, root->id)) visit_branch(ui, root, visit, data);
}

void uic_visit(const UicContext *ui, UicVisit visit, void *data)
{
    visit_contents(ui, visit, data);
    visit_popups(ui, visit, data);
}

bool uic_inspect(const UicContext *ui, UicId id, UicEntry *entry)
{
    const Node *node = find_node(ui, id);
    return node && inspect(ui, node, entry);
}

typedef struct { const UicContext *ui; float x, y; UicId result; } Hit;

static void hit_entry(void *data, const UicEntry *entry)
{
    Hit *hit = data;
    if (!uic_contains(entry->clip, hit->x, hit->y)) return;
    if (popup_for_panel(hit->ui, entry->id)) hit->result = UIC_NONE;
    if (actionable(find_node(hit->ui, entry->id)))
        hit->result = entry->id;
}

UicId uic_hit(const UicContext *ui, float x, float y)
{
    if (!uic_contains(ui->viewport, x, y)) return UIC_NONE;
    Hit hit = {ui, x, y, UIC_NONE};
    if (ui->popup_count) visit_popups(ui, hit_entry, &hit);
    else visit_contents(ui, hit_entry, &hit);
    return hit.result;
}

bool uic_open_popup(UicContext *ui, UicId owner_id, UicId panel_id)
{
    const Node *owner = find_node(ui, owner_id);
    Node *panel = find_node(ui, panel_id);
    UicEntry entry;
    if (!owner || !panel || panel->parent || root_of(owner) == panel || !panel->enabled ||
        popup_for_panel(ui, panel_id) || !inspect(ui, owner, &entry) || !entry.enabled) return false;
    if (ui->popup_count && root_of(owner)->id != ui->popups[ui->popup_count - 1].panel) return false;
    const UicRect bounds = intersection(panel->spec.bounds, ui->viewport);
    if (bounds.width <= 0 || bounds.height <= 0) return false;
    if (ui->popup_count == ui->popup_capacity) {
        if (ui->popup_capacity > SIZE_MAX / sizeof(*ui->popups) / 2) return false;
        const size_t capacity = ui->popup_capacity ? ui->popup_capacity * 2 : 4;
        Popup *popups = realloc(ui->popups, capacity * sizeof(*popups));
        if (!popups) return false;
        ui->popups = popups;
        ui->popup_capacity = capacity;
    }
    ui->popups[ui->popup_count++] = (Popup){owner_id, panel_id, ui->focus};
    panel->visible = true;
    uic_cancel_input(ui);
    ui->focus = UIC_NONE;
    for (const Node *node = panel; node; node = next_in_branch(node, panel)) {
        if (!available(ui, node)) continue;
        ui->focus = node->id;
        break;
    }
    return true;
}

bool uic_close_popup(UicContext *ui)
{
    if (!ui->popup_count) return false;
    close_popups_from(ui, ui->popup_count - 1);
    return true;
}

size_t uic_popup_depth(const UicContext *ui) { return ui->popup_count; }

UicId uic_focus(const UicContext *ui) { return ui->focus; }

bool uic_set_focus(UicContext *ui, UicId id)
{
    if (id && !available(ui, find_node(ui, id))) return false;
    if (ui->focus != id) ui->key_press = UIC_NONE;
    ui->focus = id;
    return true;
}

static bool move_focus(UicContext *ui, bool backwards)
{
    UicId first = UIC_NONE, previous = UIC_NONE;
    bool passed_focus = false;
    const Node *root = ui->popup_count ? find_node(ui, ui->popups[ui->popup_count - 1].panel) : ui->roots.first;
    for (; root; root = ui->popup_count ? NULL : root->next) {
        for (const Node *node = root; node; node = next_in_branch(node, root)) {
            if (!available(ui, node)) continue;
            if (!first) first = node->id;
            if (backwards && node->id == ui->focus && previous)
                return uic_set_focus(ui, previous);
            if (!backwards && passed_focus) return uic_set_focus(ui, node->id);
            passed_focus = node->id == ui->focus;
            previous = node->id;
        }
    }
    const UicId target = backwards ? previous : first;
    return target && uic_set_focus(ui, target);
}

static bool dispatch(UicContext *ui, UicId id, UicAction action)
{
    Node *node = find_node(ui, id);
    if (!available(ui, node)) return false;
    return node->spec.behavior->action(ui, id, action, node->spec.data);
}

bool uic_activate(UicContext *ui, UicId id)
{
    return dispatch(ui, id, UIC_ACTION_ACTIVATE);
}

void uic_cancel_input(UicContext *ui)
{
    ui->hover = UIC_NONE;
    ui->pointer_press = UIC_NONE;
    ui->key_press = UIC_NONE;
    ui->dismiss_press = false;
}

bool uic_pointer(UicContext *ui, UicPointer event, float x, float y)
{
    if (ui->dismiss_press && event == UIC_POINTER_UP) {
        ui->dismiss_press = false;
        return true;
    }
    const bool captured = ui->popup_count != 0;
    const UicId hit = event == UIC_POINTER_LEAVE ? UIC_NONE : uic_hit(ui, x, y);
    const UicId target = available(ui, find_node(ui, hit)) ? hit : UIC_NONE;
    ui->hover = target;
    if (event == UIC_POINTER_DOWN) {
        if (captured && !hit) {
            bool inside_panel = false;
            for (size_t i = 0; i < ui->popup_count && !inside_panel; ++i) {
                UicEntry panel;
                inside_panel = uic_inspect(ui, ui->popups[i].panel, &panel) && uic_contains(panel.clip, x, y);
            }
            if (!inside_panel) {
                close_popups_from(ui, 0);
                ui->dismiss_press = true;
            }
        }
        ui->key_press = UIC_NONE;
        ui->pointer_press = target;
        if (target) uic_set_focus(ui, target);
    } else if (event == UIC_POINTER_UP) {
        const UicId pressed = ui->pointer_press;
        ui->pointer_press = UIC_NONE;
        if (pressed && pressed == target) return uic_activate(ui, pressed) || captured;
    }
    return captured || target != UIC_NONE;
}

bool uic_key(UicContext *ui, UicKey key, bool down, bool repeat)
{
    const bool captured = ui->popup_count != 0;
    if (key == UIC_KEY_SPACE || key == UIC_KEY_ENTER) {
        if (down) {
            if (!repeat && ui->focus && !ui->key_press) {
                ui->key_press = ui->focus;
                ui->pressed_key = key;
            }
            return ui->key_press != UIC_NONE || captured;
        }
        if (!ui->key_press || key != ui->pressed_key) return captured;
        const UicId target = ui->key_press;
        ui->key_press = UIC_NONE;
        return uic_activate(ui, target) || captured;
    }
    if (!down) return captured;
    switch (key) {
        case UIC_KEY_TAB: return move_focus(ui, false) || captured;
        case UIC_KEY_BACK_TAB: return move_focus(ui, true) || captured;
        case UIC_KEY_ESCAPE:
            if (!uic_close_popup(ui)) uic_cancel_input(ui);
            return true;
        case UIC_KEY_LEFT:
        case UIC_KEY_UP: return dispatch(ui, ui->focus, UIC_ACTION_PREVIOUS) || captured;
        case UIC_KEY_RIGHT:
        case UIC_KEY_DOWN: return dispatch(ui, ui->focus, UIC_ACTION_NEXT) || captured;
        case UIC_KEY_SPACE:
        case UIC_KEY_ENTER: break;
    }
    return false;
}
