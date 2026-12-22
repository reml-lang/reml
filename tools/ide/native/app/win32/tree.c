/* The file list: what is selected, the keys, the pointer and the commands on
 * files. The rules that need no window are in tree_model.c. */
#include "app.h"

#include "fileops.h"
#include "platform.h"
#include "platform_win32.h"
#include "tree_model.h"

#include <errno.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>

static size_t row_count(app_state *app) { return uic_tree_row_count(explorer_tree(app->files)); }

/* Watches the folders the list has open. */
void tree_watch(app_state *app)
{
    size_t count = 0;
    char **folders = explorer_open_folders(app->files, &count);
    watcher_set_folders(app->watch, folders, count);
    for (size_t i = 0; i < count; ++i) free(folders[i]);
    free(folders);
}

static void show_row(app_state *app, uic_item item)
{
    const double height = rows_height(app->list_painter);
    const double top = (double)uic_tree_row_of(explorer_tree(app->files), item) * height;
    const double view = app->tree_bars.view.height > 0 ? app->tree_bars.view.height
                                                      : uisurface_get_metrics(app->surface).height;
    if (top < app->tree_scroll) app->tree_scroll = top;
    else if (view > 0 && top + height > app->tree_scroll + view) app->tree_scroll = top + height - view;
}

/* Selects one path, or nothing, and makes it the one the keys start from. */
static void select_one(app_state *app, const char *path)
{
    char *copy = path ? _strdup(path) : NULL; /* The path may be what is freed below. */
    free(app->tree_sel);
    free(app->tree_anchor);
    app->tree_sel = copy;
    app->tree_anchor = copy ? _strdup(copy) : NULL;
    pathset_clear(&app->tree_set);
    if (copy) pathset_add(&app->tree_set, copy);
}

void tree_open_folder(app_state *app, const char *path)
{
    char resolved[PATH_MAX];
    if (!win_resolve(path, resolved) || !explorer_set_root(app->files, resolved)) {
        say(app, "フォルダを読めません");
        paint(app);
        return;
    }
    app->tree_shown = true;
    app->tree_scroll = app->tree_scroll_x = app->tree_wide = 0;
    select_one(app, NULL);
    tree_show_current(app);
    relayout(app);
}

/* Gives the keys to the file list, or back to the editor. */
void tree_focus_set(app_state *app, bool focus)
{
    if (app->tree_focus == focus) return;
    if (focus) {
        end_composition(app);
        dismiss(app);
    }
    app->tree_focus = focus;
    focus_changed(app);
}

void tree_show_current(app_state *app)
{
    if (!explorer_root(app->files)) return;
    if (app->tab->file.path && fileops_inside(app->tab->file.path, explorer_root(app->files)))
        explorer_reveal(app->files, app->tab->file.path);
    tree_watch(app);
}

void tree_refresh(app_state *app)
{
    if (!explorer_root(app->files)) return;
    explorer_refresh(app->files);
    tree_watch(app);
    paint(app);
}

/* After files came or went: reads the folders again and selects some paths,
 * the last of which is where the keys start from. */
static void changed_set(app_state *app, const pathset *select, const char *focus)
{
    char *keep = focus ? _strdup(focus) : NULL; /* It may point into what is replaced. */
    explorer_refresh(app->files);
    if (select) pathset_assign(&app->tree_set, select);
    else pathset_clear(&app->tree_set);
    free(app->tree_sel);
    free(app->tree_anchor);
    app->tree_sel = keep;
    app->tree_anchor = keep ? _strdup(keep) : NULL;
    if (keep) {
        const uic_item item = explorer_reveal(app->files, keep);
        if (item) show_row(app, item);
    }
    tree_watch(app);
    paint(app);
}

static void changed(app_state *app, const char *select)
{
    pathset one = {0};
    if (select) pathset_add(&one, select);
    changed_set(app, select ? &one : NULL, select);
    pathset_clear(&one);
}

static void report(app_state *app, const char *what, const char *path, int error)
{
    char detail[PATH_MAX + 200];
    const char *reason = error == EEXIST ? "同じ名前のものが既にあります。" :
        error == EINVAL ? "フォルダを自分自身の中へは動かせません。" :
        error == EXDEV ? "別のドライブへは動かせません。コピーして貼り付けてください。" : strerror(error);
    snprintf(detail, sizeof(detail), "%s\n%s", path, reason);
    static const char *const buttons[] = {"OK"};
    ask(app, what, detail, buttons, 1);
}

/* The tabs showing a file that moved, or a file in a folder that moved, now
 * show it at its new place. */
static void retarget_tabs(app_state *app, const char *from, const char *to)
{
    bool active = false;
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
        tab *one = tabs_at(app->tabs, i);
        if (!one->file.path || !fileops_inside(one->file.path, from)) continue;
        const char *rest = one->file.path + strlen(from);
        const size_t size = strlen(to) + strlen(rest) + 1;
        char *moved = malloc(size);
        if (!moved) continue;
        snprintf(moved, size, "%s%s", to, rest);
        free(one->file.path);
        one->file.path = moved;
        if (one == app->tab) active = true;
    }
    if (active) show_document(app);
}

/* The folder new things go into: the selected one, the folder of a selected
 * file, or the top. The caller frees it. */
static char *target_folder(app_state *app)
{
    const char *root = explorer_root(app->files);
    if (!root) return NULL;
    if (!app->tree_sel || !fileops_exists(app->tree_sel)) return _strdup(root);
    if (fileops_is_folder(app->tree_sel)) return _strdup(app->tree_sel);
    char folder[PATH_MAX];
    fileops_parent(app->tree_sel, folder, sizeof(folder));
    return _strdup(folder);
}

/* Whether two paths name the same thing but for the case of letters. */
static bool same_name(const char *a, const char *b)
{
    wchar_t *first = win_wide(a), *second = win_wide(b);
    const bool same = first && second && CompareStringOrdinal(first, -1, second, -1, TRUE) == CSTR_EQUAL;
    free(first);
    free(second);
    return same;
}

const char *tree_name_problem(const app_state *app, const char *name)
{
    const char *problem = fileops_name_problem(name);
    if (problem) return problem;
    char *path = join_path(app->box.folder, name);
    if (!path) return "メモリが足りません";
    /* A change of case only is a renaming of the thing itself. */
    const bool own = app->box.from && same_name(path, app->box.from);
    const bool taken = !own && fileops_exists(path);
    free(path);
    return taken ? "同じ名前が既にあります" : NULL;
}

void tree_name_commit(app_state *app, int op, const char *folder, const char *from, const char *name)
{
    char *path = join_path(folder, name);
    if (!path) return;
    int error = 0;
    if (op == NAME_RENAME) {
        if (!from || !strcmp(from, path)) {
            free(path);
            return;
        }
        error = fileops_move(from, path);
        if (!error) retarget_tabs(app, from, path);
    } else {
        error = op == NAME_NEW_FILE ? fileops_create_file(path) : fileops_create_folder(path);
    }
    if (error) {
        report(app, op == NAME_RENAME ? "名前を変えられません" : op == NAME_NEW_FILE ? "ファイルを作れません"
                                                                                : "フォルダを作れません",
               path, error);
    } else {
        changed(app, path);
        if (op == NAME_NEW_FILE) {
            tree_focus_set(app, false);
            open_path(app, path);
        }
    }
    free(path);
}

void tree_new(app_state *app, int op)
{
    char *folder = target_folder(app);
    if (!folder) {
        say(app, "フォルダを開いてから使います（Ctrl+Shift+O）");
        paint(app);
        return;
    }
    box_open_name(app, op, folder, NULL, "");
    free(folder);
}

static bool has_selection(const app_state *app) { return app->tree_sel && fileops_exists(app->tree_sel); }

static void rename_selected(app_state *app)
{
    if (!has_selection(app)) return;
    char folder[PATH_MAX];
    fileops_parent(app->tree_sel, folder, sizeof(folder));
    box_open_name(app, NAME_RENAME, folder, app->tree_sel, base_name(app->tree_sel));
}

static void clip(app_state *app, bool cut)
{
    pathset roots = {0};
    tree_roots(&app->tree_set, app->tree_sel, &roots);
    if (!roots.count) {
        pathset_clear(&roots);
        return;
    }
    pathset_clear(&app->clip);
    app->clip = roots;
    app->clip_cut = cut;
}

static void paste(app_state *app)
{
    if (!app->clip.count) return;
    char *folder = target_folder(app);
    if (!folder) return;
    pathset made = {0}, from = {0};
    pathset_assign(&from, &app->clip);
    if (app->clip_cut) pathset_clear(&app->clip);
    for (size_t i = 0; i < from.count; ++i) {
        const char *source = from.items[i];
        char to[PATH_MAX];
        if (!fileops_exists(source)) {
            report(app, "貼り付けられません", source, ENOENT);
            continue;
        }
        if (app->clip_cut) {
            char parent[PATH_MAX];
            fileops_parent(source, parent, sizeof(parent));
            if (!strcmp(parent, folder)) continue; /* Already there. */
            char *moved = join_path(folder, base_name(source));
            if (!moved) break;
            const int error = fileops_move(source, moved);
            if (error) {
                report(app, "移動できません", moved, error);
                free(moved);
                break;
            }
            retarget_tabs(app, source, moved);
            pathset_add(&made, moved);
            free(moved);
        } else {
            fileops_unique(folder, base_name(source), to, sizeof(to));
            const int error = fileops_copy(source, to);
            if (error) {
                report(app, "コピーできません", to, error);
                break;
            }
            pathset_add(&made, to);
        }
    }
    if (made.count) changed_set(app, &made, made.items[made.count - 1]);
    pathset_clear(&made);
    pathset_clear(&from);
    free(folder);
}

static void duplicate(app_state *app)
{
    pathset roots = {0}, made = {0};
    tree_roots(&app->tree_set, app->tree_sel, &roots);
    for (size_t i = 0; i < roots.count; ++i) {
        char folder[PATH_MAX], to[PATH_MAX];
        fileops_parent(roots.items[i], folder, sizeof(folder));
        fileops_unique(folder, base_name(roots.items[i]), to, sizeof(to));
        const int error = fileops_copy(roots.items[i], to);
        if (error) {
            report(app, "複製できません", to, error);
            break;
        }
        pathset_add(&made, to);
    }
    if (made.count) changed_set(app, &made, made.items[made.count - 1]);
    pathset_clear(&made);
    pathset_clear(&roots);
}

static void trash(app_state *app)
{
    if (busy(app)) return;
    pathset roots = {0};
    tree_roots(&app->tree_set, app->tree_sel, &roots);
    if (!roots.count) {
        pathset_clear(&roots);
        return;
    }
    char title[96], detail[PATH_MAX + 400];
    tree_delete_text(&roots, title, sizeof(title), detail, sizeof(detail));
    /* The first button is the default, so that Enter does not delete. */
    static const char *const buttons[] = {"キャンセル", "ゴミ箱に入れる"};
    if (ask(app, title, detail, buttons, 2) == 1) {
        for (size_t i = 0; i < roots.count; ++i) {
            if (!platform_trash(roots.items[i])) {
                report(app, "ゴミ箱に入れられません", roots.items[i], EACCES);
                break;
            }
            for (size_t k = app->clip.count; k-- > 0;) {
                if (fileops_inside(app->clip.items[k], roots.items[i])) pathset_remove(&app->clip, app->clip.items[k]);
            }
        }
        changed(app, NULL);
    }
    pathset_clear(&roots);
}

/* Puts the selected paths, or their parts below the root, on the clipboard. */
static void copy_paths(app_state *app, bool relative)
{
    pathset roots = {0};
    tree_roots(&app->tree_set, app->tree_sel, &roots);
    size_t size = 1;
    for (size_t i = 0; i < roots.count; ++i) size += strlen(roots.items[i]) + 1;
    char *text = malloc(size);
    if (text) {
        size_t used = 0;
        text[0] = '\0';
        for (size_t i = 0; i < roots.count; ++i) {
            const char *one = relative ? fileops_relative(explorer_root(app->files), roots.items[i]) : roots.items[i];
            used += (size_t)snprintf(text + used, size - used, "%s%s", i ? "\n" : "", one);
        }
        if (used) platform_clipboard_write(text);
    }
    free(text);
    pathset_clear(&roots);
}

static long row_of_path(app_state *app, const char *path)
{
    const uic_item item = path ? explorer_find(app->files, path) : UIC_ITEM_NONE;
    return item ? (long)uic_tree_row_of(explorer_tree(app->files), item) : -1;
}

/* Moves the focus to a row, keeping it in view. With extend the selection is
 * every row from where the last plain move or click was to this one. */
static void go(app_state *app, long row, bool extend)
{
    uic_tree *tree = explorer_tree(app->files);
    const long count = (long)row_count(app);
    if (count <= 0) return;
    if (row < 0) row = 0;
    if (row >= count) row = count - 1;
    const uic_item item = uic_tree_row(tree, (size_t)row, NULL);
    char *path = explorer_path(app->files, item);
    if (!path) return;
    if (extend && app->tree_anchor) {
        const long from = row_of_path(app, app->tree_anchor);
        const long start = from >= 0 ? from : row;
        const long low = start < row ? start : row, high = start < row ? row : start;
        pathset_clear(&app->tree_set);
        for (long r = low; r <= high; ++r) {
            char *one = explorer_path(app->files, uic_tree_row(tree, (size_t)r, NULL));
            if (one) pathset_add(&app->tree_set, one);
            free(one);
        }
        free(app->tree_sel);
        app->tree_sel = path;
    } else {
        select_one(app, path);
        free(path);
    }
    show_row(app, item);
    paint(app);
}

static void toggle_folder(app_state *app, uic_item item)
{
    explorer_toggle(app->files, item);
    tree_watch(app);
    paint(app);
}

void tree_access(app_state *app, const char *path, int action)
{
    /* The values of ab_action: press, focus, select, expand, collapse. */
    enum { PRESS = 1, FOCUS = 2, SELECT = 4, EXPAND = 8, COLLAPSE = 16 };
    const uic_item item = explorer_root(app->files) ? explorer_find(app->files, path) : UIC_ITEM_NONE;
    if (!item) return;
    uic_tree *tree = explorer_tree(app->files);
    const bool folder = uic_tree_is_container(tree, item), open = folder && uic_tree_is_open(tree, item);
    if (action == EXPAND || action == COLLAPSE) {
        if (folder && open != (action == EXPAND)) toggle_folder(app, item);
        return;
    }
    tree_focus_set(app, true);
    select_one(app, path);
    show_row(app, item);
    if (action == PRESS) {
        if (folder) {
            toggle_folder(app, item);
        } else {
            char *copy = _strdup(path);
            tree_focus_set(app, false);
            if (copy) open_path(app, copy);
            free(copy);
        }
    }
    paint(app);
}

bool tree_on_key(app_state *app, const wh_key *key)
{
    if (!explorer_root(app->files)) return false;
    const bool ctrl = (key->modifiers & WH_MOD_CONTROL) != 0, shift = (key->modifiers & WH_MOD_SHIFT) != 0,
               alt = (key->modifiers & WH_MOD_ALT) != 0;
    const unsigned code = key->native_code;
    if (alt && shift && code == 'C') { copy_paths(app, false); return true; }
    if (alt && ctrl && code == 'R') {
        pathset roots = {0};
        tree_roots(&app->tree_set, app->tree_sel, &roots);
        if (roots.count) platform_reveal((const char *const *)roots.items, roots.count);
        pathset_clear(&roots);
        return true;
    }
    if (alt && shift && code == 'R') { copy_paths(app, true); return true; }
    if (ctrl && !alt && code == 'D') { duplicate(app); return true; }
    if (ctrl && !alt && code == 'A') {
        pathset_clear(&app->tree_set);
        for (size_t r = 0; r < row_count(app); ++r) {
            char *one = explorer_path(app->files, uic_tree_row(explorer_tree(app->files), r, NULL));
            if (one) pathset_add(&app->tree_set, one);
            free(one);
        }
        if (!app->tree_sel && app->tree_set.count) app->tree_sel = _strdup(app->tree_set.items[0]);
        paint(app);
        return true;
    }
    if (ctrl || alt) return false;

    /* The rules are written with the codes of the macOS keyboard. Enter opens
     * here and F2 renames, as is usual on Windows. */
    static const struct { unsigned from, to; } keys[] = {
        {VK_UP, TREE_KEY_UP}, {VK_DOWN, TREE_KEY_DOWN}, {VK_LEFT, TREE_KEY_LEFT}, {VK_RIGHT, TREE_KEY_RIGHT},
        {VK_HOME, TREE_KEY_HOME}, {VK_END, TREE_KEY_END}, {VK_PRIOR, TREE_KEY_PAGE_UP},
        {VK_NEXT, TREE_KEY_PAGE_DOWN}, {VK_SPACE, TREE_KEY_SPACE}, {VK_RETURN, TREE_KEY_SPACE},
        {VK_F2, TREE_KEY_RETURN}, {VK_DELETE, TREE_KEY_FORWARD_DELETE}, {VK_ESCAPE, TREE_KEY_ESCAPE},
        {VK_TAB, TREE_KEY_TAB}};
    unsigned mapped = 0;
    bool known = false;
    for (size_t i = 0; i < sizeof(keys) / sizeof(keys[0]); ++i) {
        if (keys[i].from == code) {
            mapped = keys[i].to;
            known = true;
        }
    }
    if (!known) return code < VK_F1 || code > VK_F12; /* Typing does not reach the document. */

    uic_tree *tree = explorer_tree(app->files);
    const uic_item item = app->tree_sel ? explorer_find(app->files, app->tree_sel) : UIC_ITEM_NONE;
    const uic_item parent = item ? uic_tree_parent(tree, item) : UIC_ITEM_NONE;
    const tree_cursor at = {
        .here = row_of_path(app, app->tree_sel), .count = (long)row_count(app),
        .page = (long)(uisurface_get_metrics(app->surface).height / rows_height(app->list_painter)) - 1,
        .has_item = item != UIC_ITEM_NONE,
        .is_folder = item && uic_tree_is_container(tree, item), .is_open = item && uic_tree_is_open(tree, item),
        .parent_row = parent != UIC_ITEM_NONE ? (long)uic_tree_row_of(tree, parent) : -1,
        .has_child = item && uic_tree_first_child(tree, item) != UIC_ITEM_NONE,
        .selected = app->tree_set.count};
    const tree_action action = tree_key_action(mapped, shift, false, false, &at);
    switch (action.what) {
    case TREE_PASS: return false;
    case TREE_GO: go(app, action.row, action.extend); break;
    case TREE_TOGGLE: toggle_folder(app, item); break;
    case TREE_OPEN_FILE:
        if (app->tree_sel) open_path(app, app->tree_sel);
        break;
    case TREE_RENAME: rename_selected(app); break;
    case TREE_DELETE: trash(app); break;
    case TREE_UNSELECT:
        select_one(app, app->tree_sel);
        paint(app);
        break;
    case TREE_LEAVE: tree_focus_set(app, false); break;
    case TREE_SWALLOW: break;
    }
    return true;
}

bool tree_command(app_state *app, wh_command command)
{
    if (command == WH_COMMAND_COPY) clip(app, false);
    else if (command == WH_COMMAND_CUT) clip(app, true);
    else if (command == WH_COMMAND_PASTE) paste(app);
    return true; /* The other editing commands do nothing to the list. */
}

/* The paths a drag carries: the selection, or the row pressed outside it. */
static void drag_roots(app_state *app, pathset *roots)
{
    if (pathset_contains(&app->tree_set, app->drag_path)) {
        tree_roots(&app->tree_set, app->tree_sel, roots);
    } else {
        pathset one = {0};
        pathset_add(&one, app->drag_path);
        pathset_assign(roots, &one);
        pathset_clear(&one);
    }
}

/* The folder under the pointer, or the top of the list below its rows, and
 * whether what is dragged may land there. */
static void update_drop(app_state *app, const wh_pointer *pointer)
{
    free(app->drop_path);
    app->drop_path = NULL;
    app->drop_allowed = false;
    app->drag_x = pointer->x;
    app->drag_y = pointer->y;
    const uisurface_rect view = app->tree_bars.view;
    if (pointer->x < view.x || pointer->x >= view.x + view.width || pointer->y < view.y ||
        pointer->y >= view.y + view.height) return;
    uic_tree *tree = explorer_tree(app->files);
    const uic_item item = uic_tree_row(tree, (size_t)((pointer->y + app->tree_scroll) /
                                                      rows_height(app->list_painter)), NULL);
    if (!item) app->drop_path = _strdup(explorer_root(app->files));
    else if (uic_tree_is_container(tree, item)) app->drop_path = explorer_path(app->files, item);
    if (!app->drop_path) return;
    pathset roots = {0};
    drag_roots(app, &roots);
    app->drop_allowed = roots.count > 0;
    for (size_t i = 0; i < roots.count && app->drop_allowed; ++i)
        app->drop_allowed = tree_may_move_into(roots.items[i], app->drop_path);
    pathset_clear(&roots);
}

static void move_dragged(app_state *app, const char *folder)
{
    pathset roots = {0}, made = {0};
    drag_roots(app, &roots);
    for (size_t i = 0; i < roots.count; ++i) {
        char *moved = join_path(folder, base_name(roots.items[i]));
        if (!moved) break;
        const int error = fileops_move(roots.items[i], moved);
        if (error) {
            report(app, "移動できません", moved, error);
            free(moved);
            break;
        }
        retarget_tabs(app, roots.items[i], moved);
        pathset_add(&made, moved);
        free(moved);
    }
    if (made.count) changed_set(app, &made, made.items[made.count - 1]);
    pathset_clear(&made);
    pathset_clear(&roots);
}

/* Ends a press or a drag without moving anything. */
void tree_drag_end(app_state *app)
{
    free(app->drag_path);
    free(app->drop_path);
    app->drag_path = app->drop_path = NULL;
    app->dragging = app->press_opens = app->press_collapses = false;
}

static void press_row(app_state *app, const wh_pointer *pointer)
{
    uic_tree *tree = explorer_tree(app->files);
    const size_t row = (size_t)((pointer->y + app->tree_scroll) / rows_height(app->list_painter));
    const uic_item item = uic_tree_row(tree, row, NULL);
    const bool extend = (pointer->modifiers & WH_MOD_SHIFT) != 0, toggle = (pointer->modifiers & WH_MOD_CONTROL) != 0;
    tree_drag_end(app);
    tree_focus_set(app, true);
    char *path = item ? explorer_path(app->files, item) : NULL;
    if (!path) {
        if (!extend && !toggle) select_one(app, NULL);
    } else if (extend) {
        go(app, (long)row, true);
    } else if (toggle) {
        if (pathset_contains(&app->tree_set, path)) pathset_remove(&app->tree_set, path);
        else pathset_add(&app->tree_set, path);
        free(app->tree_sel);
        free(app->tree_anchor);
        app->tree_sel = _strdup(path);
        app->tree_anchor = _strdup(path);
    } else {
        /* A row of a selection keeps it until release, so that it can be dragged. */
        if (app->tree_set.count > 1 && pathset_contains(&app->tree_set, path)) app->press_collapses = true;
        else select_one(app, path);
        app->drag_path = path;
        app->drag_from_y = pointer->y;
        app->press_opens = true;
        path = NULL;
    }
    free(path);
    paint(app);
}

static void release_row(app_state *app)
{
    if (app->dragging) {
        if (app->drop_path && app->drop_allowed) move_dragged(app, app->drop_path);
    } else if (app->drag_path) {
        if (app->press_collapses) select_one(app, app->drag_path);
        const uic_item item = explorer_find(app->files, app->drag_path);
        if (app->press_opens && item) {
            if (uic_tree_is_container(explorer_tree(app->files), item)) {
                toggle_folder(app, item);
            } else {
                char *open = _strdup(app->drag_path);
                tree_focus_set(app, false);
                if (open) open_path(app, open);
                free(open);
            }
        }
    }
    tree_drag_end(app);
    paint(app);
}

void tree_pointer(app_state *app, const wh_pointer *pointer)
{
    if (!explorer_root(app->files)) return;
    if (pointer->kind == WH_POINTER_DOWN) {
        const scrollbar *bar = scrollbar_contains(&app->tree_bars.vertical, pointer->x, pointer->y)
                                   ? &app->tree_bars.vertical
                             : scrollbar_contains(&app->tree_bars.horizontal, pointer->x, pointer->y)
                                   ? &app->tree_bars.horizontal : NULL;
        app->tree_thumb_held = false;
        if (bar) {
            app->tree_thumb = *bar;
            app->tree_thumb_held = true;
            double *offset = bar->vertical ? &app->tree_scroll : &app->tree_scroll_x;
            *offset = scrollbar_press(bar, pointer->x, pointer->y, &app->tree_grab);
            paint(app);
        } else {
            press_row(app, pointer);
        }
    } else if (app->tree_thumb_held) {
        if (pointer->kind == WH_POINTER_DRAG && app->tree_grab >= 0) {
            double *offset = app->tree_thumb.vertical ? &app->tree_scroll : &app->tree_scroll_x;
            *offset = scrollbar_drag(&app->tree_thumb, pointer->x, pointer->y, app->tree_grab);
            paint(app);
        }
        if (pointer->kind == WH_POINTER_UP) app->tree_thumb_held = false;
    } else if (pointer->kind == WH_POINTER_DRAG) {
        if (!app->drag_path || (!app->dragging && fabs(pointer->y - app->drag_from_y) < 4)) return;
        app->dragging = true;
        update_drop(app, pointer);
        paint(app);
    } else if (pointer->kind == WH_POINTER_UP) {
        release_row(app);
    }
}

void tree_wheel(app_state *app, const wh_scroll *scroll)
{
    const double step = scroll->precise ? 1 : 40;
    if (scroll->modifiers & WH_MOD_SHIFT) app->tree_scroll_x -= scroll->delta_y * step;
    else app->tree_scroll -= scroll->delta_y * step;
    app->tree_scroll_x -= scroll->delta_x * step;
    paint(app); /* Which keeps it inside the list. */
}

static void outline(app_state *app, uisurface_rect box, uint32_t color)
{
    const uisurface_rect sides[4] = {{box.x, box.y, box.width, 1}, {box.x, box.y + box.height - 1, box.width, 1},
                                     {box.x, box.y, 1, box.height}, {box.x + box.width - 1, box.y, 1, box.height}};
    for (int i = 0; i < 4; ++i) rows_paint(app->list_painter, app->surface, sides[i], 0, NULL, 0, color);
}

/* Where a dragged row would land, and its name beside the pointer. */
static void paint_drag(app_state *app, uisurface_rect view)
{
    const double height = rows_height(app->list_painter);
    const uint32_t color = app->drop_allowed ? app->theme->caret : app->theme->error;
    if (app->drop_path) {
        const bool root = !strcmp(app->drop_path, explorer_root(app->files));
        uisurface_rect box = view;
        if (!root) {
            const long row = row_of_path(app, app->drop_path);
            box.y = view.y + (double)row * height - app->tree_scroll;
            box.height = height;
        }
        if (box.y >= view.y - 1 && box.y + box.height <= view.y + view.height + 1) outline(app, box, color);
    }
    char note[512];
    snprintf(note, sizeof(note), "%s%s%s", base_name(app->drag_path),
             !app->drop_path ? "" : app->drop_allowed ? "  → " : "  移せません",
             app->drop_path && app->drop_allowed ? base_name(app->drop_path) : "");
    const double width = rows_text_width(app->list_painter, note) + 16;
    double x = app->drag_x + 8, y = app->drag_y + 8;
    if (x + width > view.x + view.width) x = view.x + view.width - width;
    if (x < view.x) x = view.x;
    if (y + height > view.y + view.height) y = app->drag_y - height - 4;
    const row_item item = {.text = note, .indent = 8, .color = app->theme->foreground};
    const uisurface_rect ghost = {x, y, width < view.width ? width : view.width, height};
    rows_paint(app->list_painter, app->surface, ghost, 0, &item, 1, app->theme->popup);
    outline(app, ghost, color);
}

void tree_paint(app_state *app, uisurface_rect area)
{
    uic_tree *tree = explorer_tree(app->files);
    const size_t count = explorer_root(app->files) ? row_count(app) : 0;
    const double height = rows_height(app->list_painter);
    app->tree_bars = scrollbar_layout(area, app->tree_wide, (double)count * height, app->tree_scroll_x,
                                      app->tree_scroll);
    const uisurface_rect view = app->tree_bars.view;
    const double most = (double)count * height - view.height + height;
    if (app->tree_scroll > most) app->tree_scroll = most;
    if (app->tree_scroll < 0) app->tree_scroll = 0;
    const double widest = app->tree_wide - view.width;
    if (app->tree_scroll_x > widest) app->tree_scroll_x = widest;
    if (app->tree_scroll_x < 0) app->tree_scroll_x = 0;

    /* Only the rows on screen are prepared. */
    const size_t first = (size_t)(app->tree_scroll / height);
    const size_t shown = (size_t)(view.height / height) + 2;
    row_item *items = calloc(shown, sizeof(*items));
    char **texts = calloc(shown, sizeof(*texts));
    const uic_item current = app->tab->file.path && count ? explorer_find(app->files, app->tab->file.path)
                                                          : UIC_ITEM_NONE;
    size_t used = 0;
    double wide = app->tree_wide;
    for (; items && texts && used < shown && first + used < count; ++used) {
        unsigned depth;
        const uic_item item = uic_tree_row(tree, first + used, &depth);
        const bool folder = uic_tree_is_container(tree, item);
        const char *label = uic_tree_label(tree, item);
        const size_t size = strlen(label) + 8;
        texts[used] = malloc(size);
        if (!texts[used]) break;
        snprintf(texts[used], size, "%s %s", folder ? (uic_tree_is_open(tree, item) ? "▾" : "▸") : "  ", label);
        const double need = (double)depth * 14 + rows_text_width(app->list_painter, texts[used]) + 16;
        if (need > wide) wide = need;
        char *path = app->tree_set.count || app->dragging ? explorer_path(app->files, item) : NULL;
        const bool chosen = path && pathset_contains(&app->tree_set, path);
        const bool held = app->dragging && path && !strcmp(path, app->drag_path);
        free(path);
        items[used] = (row_item){.text = texts[used], .indent = (float)((double)depth * 14 - app->tree_scroll_x),
                                 .color = held ? app->theme->dim : app->theme->foreground,
                                 .background = chosen ? (app->tree_focus ? app->theme->popup_selected
                                                                         : app->theme->selection)
                                               : item == current ? app->theme->current : 0};
    }
    rows_paint(app->list_painter, app->surface, view, app->tree_scroll - (double)first * height, items, used,
               app->theme->tree);
    for (size_t i = 0; texts && i < used; ++i) free(texts[i]);
    free(texts);
    free(items);
    const long focus = app->tree_focus ? row_of_path(app, app->tree_sel) : -1;
    if (focus >= 0) {
        /* The row the keys act on. */
        const double top = view.y + (double)focus * height - app->tree_scroll;
        if (top >= view.y - 1 && top + height <= view.y + view.height + 1)
            outline(app, (uisurface_rect){view.x, top, view.width, height}, app->theme->caret);
    }
    scrollbar_paint(app->surface, &app->tree_bars.vertical, app->theme->tree, app->theme->foreground);
    scrollbar_paint(app->surface, &app->tree_bars.horizontal, app->theme->tree, app->theme->foreground);
    if (app->tree_bars.corner.width > 0) scrollbar_fill(app->surface, app->tree_bars.corner, app->theme->tree);
    if (app->dragging) paint_drag(app, view);
    rows_paint(app->list_painter, app->surface, (uisurface_rect){area.x + area.width, area.y, 1, area.height}, 0,
               NULL, 0, app->theme->separator);
    if (wide > app->tree_wide) {
        app->tree_wide = wide; /* A wider row came into view: lay out once more. */
        if (wide > view.width && !app->tree_bars.horizontal.track.width) tree_paint(app, area);
    }
}
