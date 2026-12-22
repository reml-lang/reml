/* The file list, the tabs, the search bar and the status line as UI Automation
 * sees them. The text of the document is not offered: the bridge has no role
 * for text. Nothing is built until a client asks for the window's tree. */
#include "app.h"

#include <accessibilitybridge/win32.h>

#include <commctrl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { UIA_ROOT_OBJECT = -25 };

/* An id belongs to what a key names for as long as that stays in the tree. */
typedef struct {
    char *key;
    ab_id id;
} named;

typedef struct {
    ab_node *nodes;
    named *names;
    size_t count, capacity;
    bool failed;
} snapshot;

struct accessibility {
    ab_bridge *bridge;
    ab_win32 *native;
    HWND window;
    named *names;                 /* Of the published tree, sorted by key. */
    size_t count;
    ab_id next;
    uint64_t published;
    bool wanted;
    platform_timer *update, *act;
    char *pending;                /* The key an action is for. */
    ab_action action;
};

static int by_key(const void *a, const void *b) { return strcmp(((const named *)a)->key, ((const named *)b)->key); }

/* Adds one element and returns its id, or zero without memory. */
static ab_id put(struct accessibility *ax, snapshot *s, const char *key, ab_id parent, const char *name,
                 ab_role role, uisurface_rect at, unsigned state, unsigned actions)
{
    if (s->count == s->capacity) {
        const size_t capacity = s->capacity ? s->capacity * 2 : 64;
        ab_node *nodes = realloc(s->nodes, capacity * sizeof(*nodes));
        if (nodes) s->nodes = nodes;
        named *names = realloc(s->names, capacity * sizeof(*names));
        if (names) s->names = names;
        if (!nodes || !names) {
            s->failed = true;
            return 0;
        }
        s->capacity = capacity;
    }
    const named wanted = {(char *)key, 0};
    const named *had = ax->count ? bsearch(&wanted, ax->names, ax->count, sizeof(*ax->names), by_key) : NULL;
    const ab_id id = had ? had->id : ++ax->next;
    char *kept_key = _strdup(key), *kept_name = _strdup(name);
    if (!kept_key || !kept_name) {
        free(kept_key);
        free(kept_name);
        s->failed = true;
        return 0;
    }
    s->names[s->count] = (named){kept_key, id};
    s->nodes[s->count++] = (ab_node){id, parent, kept_name, role,
        {at.x, at.y, at.width > 0 ? at.width : 0, at.height > 0 ? at.height : 0}, state, actions};
    return id;
}

static void add_tree(app_state *app, snapshot *s, ab_id root, ab_id *focus)
{
    struct accessibility *ax = app->access;
    if (app->left <= 0 || !explorer_root(app->files)) return;
    const uisurface_rect view = app->tree_bars.view;
    const ab_id list = put(ax, s, "list", root, "ファイル一覧", AB_TREE, view, 0, 0);
    uic_tree *tree = explorer_tree(app->files);
    const size_t count = uic_tree_row_count(tree);
    const double height = rows_height(app->list_painter);
    /* The ids of the folders above the row, by depth. */
    ab_id above[64] = {list};
    for (size_t i = 0; i < count && !s->failed; ++i) {
        unsigned depth;
        const uic_item item = uic_tree_row(tree, i, &depth);
        char *path = explorer_path(app->files, item);
        if (!path) continue;
        const bool folder = uic_tree_is_container(tree, item), open = folder && uic_tree_is_open(tree, item);
        const size_t size = strlen(path) + 2;
        char *key = malloc(size);
        if (key) {
            snprintf(key, size, "r%s", path);
            if (depth > 62) depth = 62;
            const unsigned state = (pathset_contains(&app->tree_set, path) ? AB_SELECTED : 0u) |
                                   (open ? AB_EXPANDED : 0u);
            const ab_id id = put(ax, s, key, above[depth], uic_tree_label(tree, item), AB_TREE_ROW,
                (uisurface_rect){view.x, view.y + (double)i * height - app->tree_scroll, view.width, height}, state,
                AB_FOCUS | AB_SELECT | AB_PRESS | (folder ? AB_EXPAND | AB_COLLAPSE : 0u));
            above[depth + 1] = id;
            if (app->tree_focus && app->tree_sel && !strcmp(app->tree_sel, path)) *focus = id;
            free(key);
        }
        free(path);
    }
}

static void add_tabs(app_state *app, snapshot *s, ab_id root)
{
    struct accessibility *ax = app->access;
    const double height = rows_height(app->list_painter) + 8, width = uisurface_get_metrics(app->surface).width;
    const ab_id bar = put(ax, s, "tabs", root, "タブ", AB_GROUP,
                          (uisurface_rect){app->left, 0, width - app->left, height}, 0, 0);
    for (size_t i = 0; i < tabs_count(app->tabs) && !s->failed; ++i) {
        const tab *one = tabs_at(app->tabs, i);
        const uisurface_rect at = {app->left + one->x - tabs_offset(app->tabs), 0, one->width, height};
        char label[512], name[600], key[32];
        tabs_label(app->tabs, one, label, sizeof(label));
        snprintf(name, sizeof(name), "%s%s", label, editor_modified(one->ed) ? "（未保存）" : "");
        snprintf(key, sizeof(key), "t%p", (const void *)one);
        put(ax, s, key, bar, name, AB_BUTTON, at, one == app->tab ? AB_SELECTED : 0, AB_PRESS | AB_SELECT);
        snprintf(name, sizeof(name), "%s を閉じる", label);
        snprintf(key, sizeof(key), "x%p", (const void *)one);
        put(ax, s, key, bar, name, AB_BUTTON,
            (uisurface_rect){at.x + at.width - 24, at.y, 24, at.height}, 0, AB_PRESS);
    }
}

static void add_find(app_state *app, snapshot *s, ab_id root, ab_id *focus)
{
    struct accessibility *ax = app->access;
    if (!app->find_shown) return;
    const ab_id bar = put(ax, s, "find", root, "検索と置換", AB_GROUP, app->find_area, 0, 0);
    for (int i = 0; i < 2 && !s->failed; ++i) {
        uisurface_rect at;
        if (!find_field_area(app, i, &at)) continue;
        size_t length;
        char *text = editor_copy_text(app->find_field[i], &length);
        char name[512], key[8];
        snprintf(name, sizeof(name), "%s: %s", i ? "置換後の文字列" : "検索する文字列", text ? text : "");
        free(text);
        snprintf(key, sizeof(key), "f%d", i);
        const ab_id id = put(ax, s, key, bar, name, AB_BUTTON, at, 0, AB_PRESS | AB_FOCUS);
        if (app->find_focus == i + 1) *focus = id;
    }
    for (int i = 0; !s->failed; ++i) {
        uisurface_rect at;
        const char *name;
        if (!find_button(i, &at, &name)) break;
        if (at.width <= 0) continue;
        char key[8];
        snprintf(key, sizeof(key), "b%d", i);
        const bool check = i == FIND_CASE;
        put(ax, s, key, bar, name, check ? AB_CHECKBOX : AB_BUTTON, at,
            check && app->find_match_case ? AB_CHECKED : 0, AB_PRESS);
    }
}

static uint64_t hash(uint64_t at, const void *data, size_t size)
{
    for (const unsigned char *p = data; size--; ++p) at = (at ^ *p) * 1099511628211u;
    return at;
}

static void publish(app_state *app)
{
    struct accessibility *ax = app->access;
    snapshot s = {0};
    const uisurface_metrics metrics = uisurface_get_metrics(app->surface);
    const ab_id root = put(ax, &s, "win", 0, "Reml IDE", AB_GROUP, (uisurface_rect){0, 0, metrics.width, metrics.height},
                           0, 0);
    ab_id focus = root;
    add_tree(app, &s, root, &focus);
    add_tabs(app, &s, root);
    add_find(app, &s, root, &focus);
    char status[600];
    access_status(app, status, sizeof(status));
    if (app->strip_height > 0 && !s.failed)
        put(ax, &s, "status", root, status[0] ? status : "状態行", AB_GROUP,
            (uisurface_rect){app->left, app->strip_top, metrics.width - app->left, app->strip_height}, 0, 0);

    uint64_t mark = hash(14695981039346656037u, &focus, sizeof(focus));
    for (size_t i = 0; i < s.count; ++i) {
        const ab_node *n = &s.nodes[i];
        mark = hash(mark, &n->id, sizeof(n->id));
        mark = hash(mark, &n->bounds, sizeof(n->bounds));
        mark = hash(mark, &n->state, sizeof(n->state));
        mark = hash(mark, n->name, strlen(n->name) + 1);
    }
    const bool accepted = !s.failed && root && mark != ax->published &&
                          ab_replace(ax->bridge, s.nodes, s.count, root, focus) == AB_OK;
    for (size_t i = 0; i < s.count; ++i) free((char *)s.nodes[i].name);
    free(s.nodes);
    if (accepted) {
        for (size_t i = 0; i < ax->count; ++i) free(ax->names[i].key);
        free(ax->names);
        ax->names = s.names;
        ax->count = s.count;
        qsort(ax->names, ax->count, sizeof(*ax->names), by_key);
        ax->published = mark;
    } else {
        for (size_t i = 0; i < s.count; ++i) free(s.names[i].key);
        free(s.names);
    }
}

static void update_due(void *context)
{
    app_state *app = context;
    app->access->update = NULL;
    publish(app);
}

void access_changed(app_state *app)
{
    struct accessibility *ax = app->access;
    if (ax && ax->wanted && !ax->update) ax->update = platform_after(0.1, update_due, app);
}

/* Does what a client asked, outside its request: closing may ask a question. */
static void act_due(void *context)
{
    app_state *app = context;
    struct accessibility *ax = app->access;
    ax->act = NULL;
    char *key = ax->pending;
    ax->pending = NULL;
    if (!key || busy(app)) {
        free(key);
        return;
    }
    if (key[0] == 'r') {
        tree_access(app, key + 1, ax->action);
    } else if (key[0] == 't' || key[0] == 'x') {
        for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
            tab *one = tabs_at(app->tabs, i);
            char name[32];
            snprintf(name, sizeof(name), "%c%p", key[0], (const void *)one);
            if (strcmp(name, key)) continue;
            if (key[0] == 't') activate(app, one);
            else close_tab(app, one);
            break;
        }
    } else if (key[0] == 'f' && app->find_shown) {
        end_composition(app);
        app->find_focus = key[1] == '1' ? 2 : 1;
        focus_changed(app);
    } else if (key[0] == 'b' && app->find_shown) {
        find_press_button(app, key[1] - '0');
    }
    free(key);
    access_changed(app);
}

static bool on_action(void *context, ab_id id, ab_action action)
{
    app_state *app = context;
    struct accessibility *ax = app->access;
    for (size_t i = 0; i < ax->count; ++i) {
        if (ax->names[i].id != id) continue;
        free(ax->pending);
        ax->pending = _strdup(ax->names[i].key);
        ax->action = action;
        if (!ax->act) ax->act = platform_after(0, act_due, app);
        return ax->pending != NULL;
    }
    return false;
}

/* Installed after the bridge's own, so that it sees a request first and the
 * tree is current when the bridge answers. */
static LRESULT CALLBACK asked(HWND window, UINT message, WPARAM wparam, LPARAM lparam, UINT_PTR id, DWORD_PTR data)
{
    app_state *app = (app_state *)data;
    if (message == WM_GETOBJECT && (LONG)lparam == UIA_ROOT_OBJECT && app->access && !app->access->wanted) {
        app->access->wanted = true;
        publish(app);
    }
    if (message == WM_NCDESTROY) RemoveWindowSubclass(window, asked, id);
    return DefSubclassProc(window, message, wparam, lparam);
}

void access_start(app_state *app)
{
    struct accessibility *ax = calloc(1, sizeof(*ax));
    if (!ax) return;
    app->access = ax;
    ax->window = wh_win32_window(app->window);
    ax->bridge = ab_create(on_action, app);
    const ab_node window = {1, 0, "Reml IDE", AB_GROUP, {0, 0, 0, 0}, 0, 0};
    ax->next = 1;
    ax->names = malloc(sizeof(*ax->names));
    char *key = _strdup("win");
    if (ax->names && key) {
        ax->names[0] = (named){key, 1};
        ax->count = 1;
    } else {
        free(key);
    }
    if (!ax->bridge || !ax->count || ab_replace(ax->bridge, &window, 1, 1, 0) != AB_OK) return;
    ax->native = ab_win32_attach(ax->bridge, ax->window);
    if (ax->native) SetWindowSubclass(ax->window, asked, 2, (DWORD_PTR)app);
}

/* Before the window goes, or after it has gone. */
void access_stop(app_state *app)
{
    struct accessibility *ax = app->access;
    if (!ax) return;
    platform_cancel(ax->update);
    platform_cancel(ax->act);
    if (app->window && ax->native) RemoveWindowSubclass(ax->window, asked, 2);
    if (ax->native) ab_win32_detach(ax->native);
    if (ax->bridge) ab_destroy(ax->bridge);
    for (size_t i = 0; i < ax->count; ++i) free(ax->names[i].key);
    free(ax->names);
    free(ax->pending);
    free(ax);
    app->access = NULL;
}
