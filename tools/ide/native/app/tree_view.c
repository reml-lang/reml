#include "app_state.h"
#include "app_services.h"
#include "tree_model.h"

/* The file list: what is selected, the keys, dragging and the commands on files. */

/* ---- Files and folders in the file list ---- */

void copy_text(const char *text) { libcocoa_pasteboard_write_text(libcocoa_pasteboard_general(), text); }

void reveal_in_finder(const char *path)
{
    libcocoa_ref url = libcocoa_url_from_path(libcocoa_string_from_utf8(path));
    if (!url) return;
    libcocoa_ref urls = libcocoa_array_create(&url, 1);
    if (urls) libcocoa_workspace_reveal_file_urls(urls);
}

static void tree_error(app_state *app, const char *what, const char *path, int error)
{
    char detail[PATH_MAX + 160];
    const char *reason = error == EEXIST ? "同じ名前のものが既にあります。" :
        error == EINVAL ? "フォルダを自分自身の中へは動かせません。" :
        error == EXDEV ? "別のボリュームへは動かせません。コピーして貼り付けてください。" : strerror(error);
    snprintf(detail, sizeof(detail), "%s\n%s", path, reason);
    static const char *const buttons[] = {"OK"};
    ask(app, what, detail, buttons, 1);
}

/* Scrolls the list so that a row shows. */
static void show_tree_row(app_state *app, uic_item item)
{
    uic_tree *tree = explorer_tree(app->files);
    const double height = rows_height(app->list_painter);
    const double top = (double)uic_tree_row_of(tree, item) * height;
    const double view = app->tree_bars.view.height;
    if (top < app->tree_scroll) app->tree_scroll = top;
    else if (view > 0 && top + height > app->tree_scroll + view) app->tree_scroll = top + height - view;
}

/* ---- Focus and selection in the file list ---- */

/* Gives the keys to the file list, or back to the editor. The text input stays
 * away from the list, so that typing does not reach the document. */
void tree_focus_set(app_state *app, bool focus)
{
#ifdef IDE_GAME_PREVIEW
    if (focus && app->preview_focus) preview_focus(app, false);
#endif
    if (app->tree_focus == focus) return;
    if (focus) {
        end_composition(app);
        dismiss(app);
    }
    app->tree_focus = focus;
    if (app->input) wh_macos_input_set_text_client(app->input, focus ? NULL : app->text_client);
    if (app->ime) {
        if (focus) ime_context_blur(app->ime);
        else if (app->focused) ime_context_focus(app->ime);
    }
    editor_set_focused(app->tab->ed, app->focused && !focus);
    hold_caret(app, true);
    app->tree_dirty = true;
    frame(app);
}

/* Selects one path, or nothing, and makes it the one the keys start from. */
void sel_single(app_state *app, const char *path)
{
    char *copy = path ? strdup(path) : NULL; /* The path may be what is freed below. */
    free(app->tree_sel);
    free(app->tree_anchor);
    app->tree_sel = copy;
    app->tree_anchor = copy ? strdup(copy) : NULL;
    pathset_clear(&app->tree_set);
    if (copy) pathset_add(&app->tree_set, copy);
    app->tree_dirty = true;
}

static void toggle_folder(app_state *app, uic_item item)
{
    explorer_toggle(app->files, item);
    /* Reading a folder again gives its entries new ids. */
    select_in_tree(app);
    watch_tree(app);
    frame(app);
}

/* The row of the focused path, or -1. */
static long focus_row(app_state *app)
{
    if (!app->tree_sel) return -1;
    const uic_item item = explorer_find(app->files, app->tree_sel);
    return item ? (long)uic_tree_row_of(explorer_tree(app->files), item) : -1;
}

/* Moves the focus to a row, keeping it in view. With extend the selection is
 * every row from where the last plain move or click was to this one. */
static void tree_go(app_state *app, long row, bool extend)
{
    uic_tree *tree = explorer_tree(app->files);
    const long count = (long)uic_tree_row_count(tree);
    if (count <= 0) return;
    if (row < 0) row = 0;
    if (row >= count) row = count - 1;
    const uic_item item = uic_tree_row(tree, (size_t)row, NULL);
    char *path = explorer_path(app->files, item);
    if (!path) return;
    if (extend && app->tree_anchor) {
        const uic_item from = explorer_find(app->files, app->tree_anchor);
        const long start = from ? (long)uic_tree_row_of(tree, from) : row;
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
        sel_single(app, path);
        free(path);
    }
    show_tree_row(app, item);
    app->tree_dirty = true;
    frame(app);
}

void tree_select_all(app_state *app)
{
    uic_tree *tree = explorer_tree(app->files);
    pathset_clear(&app->tree_set);
    for (size_t r = 0, count = uic_tree_row_count(tree); r < count; ++r) {
        char *one = explorer_path(app->files, uic_tree_row(tree, r, NULL));
        if (one) pathset_add(&app->tree_set, one);
        free(one);
    }
    if (!app->tree_sel && app->tree_set.count) app->tree_sel = strdup(app->tree_set.items[0]);
    if (!app->tree_anchor && app->tree_sel) app->tree_anchor = strdup(app->tree_sel);
    app->tree_dirty = true;
    frame(app);
}

/* What a command acts on: the selected paths, without those inside another
 * selected folder, or else the focused one. The caller clears the result. */
static void tree_targets(app_state *app, pathset *roots) { tree_roots(&app->tree_set, app->tree_sel, roots); }

/* After files came or went: reads the folders again and selects a path. */

/* After files came or went: reads the folders again and selects some paths,
 * the last of which is where the keys start from. */
static void tree_changed_set(app_state *app, const pathset *select, const char *focus)
{
    char *keep = focus ? strdup(focus) : NULL; /* It may point into what is replaced. */
    explorer_refresh(app->files);
    if (select) pathset_assign(&app->tree_set, select);
    else pathset_clear(&app->tree_set);
    free(app->tree_sel);
    free(app->tree_anchor);
    app->tree_sel = keep;
    app->tree_anchor = keep ? strdup(keep) : NULL;
    if (keep) {
        const uic_item item = explorer_reveal(app->files, keep);
        select_in_tree(app);
        if (item) show_tree_row(app, item);
    } else {
        select_in_tree(app);
    }
    watch_tree(app);
    frame(app);
}

static void tree_changed(app_state *app, const char *select)
{
    pathset one = {0};
    if (select) pathset_add(&one, select);
    tree_changed_set(app, select ? &one : NULL, select);
    pathset_clear(&one);
}

/* The tabs showing a file that moved, or a file in a folder that moved, now
 * show it at its new place. Paths of tabs are resolved, so these are too. */
static void retarget_tabs(app_state *app, const char *from, const char *to)
{
    char old_real[PATH_MAX], new_real[PATH_MAX];
    if (!realpath(from, old_real)) snprintf(old_real, sizeof(old_real), "%s", from);
    if (!realpath(to, new_real)) snprintf(new_real, sizeof(new_real), "%s", to);
    bool changed = false, active = false;
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
        tab *one = tabs_at(app->tabs, i);
        if (!one->file.path) continue;
        /* The old path no longer exists, so a tab's path may be the old one or a resolved one. */
        const char *known = fileops_inside(one->file.path, from) ? from : fileops_inside(one->file.path, old_real) ? old_real : NULL;
        if (!known) continue;
        const char *rest = one->file.path + strlen(known);
        const size_t size = strlen(new_real) + strlen(rest) + 1;
        char *moved = malloc(size);
        if (!moved) continue;
        snprintf(moved, size, "%s%s", new_real, rest);
        free(one->file.path);
        one->file.path = moved;
        changed = true;
        if (one == app->tab) active = true;
    }
    if (!changed) return;
    if (active) show_document(app);
    relayout(app);
}

/* The folder new things go into: the selected one, the folder of a selected
 * file, or the top. The caller frees it. */
static char *tree_folder(app_state *app)
{
    const char *root = explorer_root(app->files);
    if (!root) return NULL;
    if (!app->tree_sel || !fileops_exists(app->tree_sel)) return strdup(root);
    if (fileops_is_folder(app->tree_sel)) return strdup(app->tree_sel);
    char folder[PATH_MAX];
    fileops_parent(app->tree_sel, folder, sizeof(folder));
    return strdup(folder);
}

static bool tree_has_selection(const app_state *app)
{
    return app->tree_sel && explorer_root(app->files) && fileops_exists(app->tree_sel);
}

const char *name_problem(const app_state *app, const char *name)
{
    const char *problem = fileops_name_problem(name);
    if (problem) return problem;
    char *path = join_path(app->name_folder, name);
    if (!path) return "メモリが足りません";
    const bool same = app->name_from && !strcmp(path, app->name_from);
    const bool taken = !same && fileops_exists(path);
    free(path);
    return taken ? "同じ名前が既にあります" : NULL;
}

void name_commit(app_state *app, int op, const char *folder, const char *from, const char *name)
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
        tree_error(app, op == NAME_RENAME ? "名前を変えられません" : op == NAME_NEW_FILE ? "ファイルを作れません"
                                                                                       : "フォルダを作れません",
                   path, error);
    } else {
        tree_changed(app, path);
        if (op == NAME_NEW_FILE) open_path(app, path);
    }
    free(path);
}

static void tree_new(app_state *app, int op)
{
    char *folder = tree_folder(app);
    if (!folder) {
        say(app, "フォルダを開いてから使います");
        frame(app);
        return;
    }
    box_open_name(app, op, folder, NULL, NULL);
    free(folder);
}

void menu_tree_new_file(void *context) { tree_new(context, NAME_NEW_FILE); }
void menu_tree_new_folder(void *context) { tree_new(context, NAME_NEW_FOLDER); }


void menu_tree_rename(void *context)
{
    app_state *app = context;
    if (!tree_has_selection(app)) return;
    char folder[PATH_MAX];
    fileops_parent(app->tree_sel, folder, sizeof(folder));
    box_open_name(app, NAME_RENAME, folder, app->tree_sel, base_name(app->tree_sel));
}


void tree_clip(app_state *app, bool cut)
{
    pathset roots = {0};
    tree_targets(app, &roots);
    if (!roots.count) {
        pathset_clear(&roots);
        return;
    }
    pathset_clear(&app->clip);
    app->clip = roots;
    app->clip_cut = cut;
}

void menu_tree_cut(void *context) { tree_clip(context, true); }
void menu_tree_copy(void *context) { tree_clip(context, false); }
bool can_tree_item(void *context) { return tree_has_selection(context); }

bool can_tree_paste(void *context)
{
    const app_state *app = context;
    return app->clip.count && explorer_root(app->files);
}

/* Moves a file or folder into a folder, as pasting after a cut or a drop does. */

/* Moves a file or folder into a folder, remembering where it went. */
static bool move_into(app_state *app, const char *from, const char *folder, pathset *moved)
{
    char parent[PATH_MAX];
    fileops_parent(from, parent, sizeof(parent));
    if (!strcmp(parent, folder)) return true;
    char *to = join_path(folder, base_name(from));
    if (!to) return false;
    const int error = fileops_move(from, to);
    if (error) {
        tree_error(app, "移動できません", to, error);
    } else {
        retarget_tabs(app, from, to);
        pathset_add(moved, to);
    }
    free(to);
    return !error;
}

static void move_all(app_state *app, const pathset *roots, const char *folder)
{
    pathset moved = {0};
    for (size_t i = 0; i < roots->count; ++i) {
        if (!move_into(app, roots->items[i], folder, &moved)) break;
    }
    if (moved.count) tree_changed_set(app, &moved, moved.items[moved.count - 1]);
    pathset_clear(&moved);
}


void menu_tree_paste(void *context)
{
    app_state *app = context;
    if (!can_tree_paste(app)) return;
    char *folder = tree_folder(app);
    if (!folder) return;
    if (app->clip_cut) {
        pathset roots = {0};
        pathset_assign(&roots, &app->clip);
        pathset_clear(&app->clip);
        move_all(app, &roots, folder);
        pathset_clear(&roots);
    } else {
        pathset made = {0};
        for (size_t i = 0; i < app->clip.count; ++i) {
            const char *from = app->clip.items[i];
            char to[PATH_MAX];
            if (!fileops_exists(from)) {
                tree_error(app, "貼り付けられません", from, ENOENT);
                continue;
            }
            fileops_unique(folder, base_name(from), to, sizeof(to));
            const int error = fileops_copy(from, to);
            if (error) {
                tree_error(app, "コピーできません", to, error);
                break;
            }
            pathset_add(&made, to);
        }
        if (made.count) tree_changed_set(app, &made, made.items[made.count - 1]);
        pathset_clear(&made);
    }
    free(folder);
}


void menu_tree_duplicate(void *context)
{
    app_state *app = context;
    pathset roots = {0}, made = {0};
    tree_targets(app, &roots);
    for (size_t i = 0; i < roots.count; ++i) {
        char folder[PATH_MAX], to[PATH_MAX];
        fileops_parent(roots.items[i], folder, sizeof(folder));
        fileops_unique(folder, base_name(roots.items[i]), to, sizeof(to));
        const int error = fileops_copy(roots.items[i], to);
        if (error) {
            tree_error(app, "複製できません", to, error);
            break;
        }
        pathset_add(&made, to);
    }
    if (made.count) tree_changed_set(app, &made, made.items[made.count - 1]);
    pathset_clear(&made);
    pathset_clear(&roots);
}


void menu_tree_delete(void *context)
{
    app_state *app = context;
    if (tabs_busy(app)) return;
    pathset roots = {0};
    tree_targets(app, &roots);
    if (!roots.count) return;
    char title[96], detail[PATH_MAX + 400];
    tree_delete_text(&roots, title, sizeof(title), detail, sizeof(detail));
    /* The first button is the default, so that Return does not delete. */
    static const char *const buttons[] = {"キャンセル", "ゴミ箱に入れる"};
    if (ask(app, title, detail, buttons, 2) == 1) {
        for (size_t i = 0; i < roots.count; ++i) {
            const char *path = roots.items[i];
            if (!libcocoa_workspace_trash_file_url(libcocoa_url_from_path(libcocoa_string_from_utf8(path)))) {
                tree_error(app, "ゴミ箱に入れられません", path, EACCES);
                break;
            }
            for (size_t k = app->clip.count; k-- > 0;) {
                if (fileops_inside(app->clip.items[k], path)) pathset_remove(&app->clip, app->clip.items[k]);
            }
        }
        tree_changed(app, NULL);
    }
    pathset_clear(&roots);
}


void menu_tree_copy_path(void *context)
{
    app_state *app = context;
    pathset roots = {0};
    tree_targets(app, &roots);
    size_t size = 1;
    for (size_t i = 0; i < roots.count; ++i) size += strlen(roots.items[i]) + 1;
    char *text = malloc(size);
    if (text) {
        size_t used = 0;
        text[0] = '\0';
        for (size_t i = 0; i < roots.count; ++i) {
            const char *one = roots.items[i];
            used += (size_t)snprintf(text + used, size - used, "%s%s", i ? "\n" : "", one);
        }
        if (used) copy_text(text);
    }
    free(text);
    pathset_clear(&roots);
}


void menu_tree_copy_relative(void *context)
{
    app_state *app = context;
    pathset roots = {0};
    tree_targets(app, &roots);
    size_t size = 1;
    for (size_t i = 0; i < roots.count; ++i) size += strlen(roots.items[i]) + 1;
    char *text = malloc(size);
    if (text) {
        size_t used = 0;
        text[0] = '\0';
        for (size_t i = 0; i < roots.count; ++i) {
            const char *one = fileops_relative(explorer_root(app->files), roots.items[i]);
            used += (size_t)snprintf(text + used, size - used, "%s%s", i ? "\n" : "", one);
        }
        if (used) copy_text(text);
    }
    free(text);
    pathset_clear(&roots);
}


void menu_tree_reveal(void *context)
{
    app_state *app = context;
    pathset roots = {0};
    tree_targets(app, &roots);
    libcocoa_ref *urls = roots.count ? malloc(roots.count * sizeof(*urls)) : NULL;
    size_t used = 0;
    for (size_t i = 0; urls && i < roots.count; ++i) {
        libcocoa_ref url = libcocoa_url_from_path(libcocoa_string_from_utf8(roots.items[i]));
        if (url) urls[used++] = url;
    }
    if (used) {
        libcocoa_ref list = libcocoa_array_create(urls, used);
        if (list) libcocoa_workspace_reveal_file_urls(list);
    }
    free(urls);
    pathset_clear(&roots);
}

void menu_focus_tree(void *context)
{
    app_state *app = context;
    if (!explorer_root(app->files)) return;
    if (!app->tree_shown) {
        app->tree_shown = true;
        relayout(app);
    }
    tree_focus_set(app, true);
    if (!app->tree_sel) {
        char *start = app->tab->file.path ? strdup(app->tab->file.path) : NULL;
        const uic_item first = uic_tree_row(explorer_tree(app->files), 0, NULL);
        if (!start && first) start = explorer_path(app->files, first);
        if (start) sel_single(app, start);
        free(start);
        app->tree_dirty = true;
        frame(app);
    }
}

void menu_tree_search(void *context)
{
    app_state *app = context;
    char *folder = tree_folder(app);
    if (!folder) return;
    box_open_in(app, BOX_TEXT, folder);
    free(folder);
}

/* Whether a path may go into a folder: not where it is, not into itself, and
 * not over something of the same name. */

/* What a drag carries: the selection when the pressed row is in it, else that row. */
static void drag_roots(app_state *app, pathset *roots)
{
    if (!app->drag_path) return;
    if (pathset_contains(&app->tree_set, app->drag_path)) {
        tree_targets(app, roots);
    } else {
        pathset one = {0};
        pathset_add(&one, app->drag_path);
        pathset_roots(&one, roots);
        pathset_clear(&one);
    }
}

/* What is under a dragged row: a folder, or the top of the list, and whether
 * the row may land there. */
static void update_drop(app_state *app, const wh_pointer *pointer, layout at)
{
    app->drop_item = UIC_ITEM_NONE;
    app->drop_root = false;
    app->drop_state = 0;
    app->drop_name[0] = '\0';
    app->drag_x = pointer->x;
    app->drag_y = pointer->y;
    if (!inside(at.tree, pointer->x, pointer->y)) return;
    uic_tree *tree = explorer_tree(app->files);
    const double row = (pointer->y + app->tree_scroll) / rows_height(app->list_painter);
    const uic_item item = uic_tree_row(tree, (size_t)row, NULL);
    char *target = NULL;
    if (!item && explorer_root(app->files)) {
        app->drop_root = true;
        target = strdup(explorer_root(app->files));
    } else if (item && uic_tree_is_container(tree, item)) {
        app->drop_item = item;
        target = explorer_path(app->files, item);
    }
    if (target) {
        pathset roots = {0};
        drag_roots(app, &roots);
        bool allowed = roots.count > 0;
        for (size_t i = 0; i < roots.count && allowed; ++i) allowed = tree_may_move_into(roots.items[i], target);
        pathset_clear(&roots);
        app->drop_state = allowed ? 1 : 2;
        snprintf(app->drop_name, sizeof(app->drop_name), "%s", base_name(target));
    }
    free(target);
}

/* A dragged row follows the pointer, and lands on the folder under it. */
void drag_tree_item(app_state *app, const wh_pointer *pointer, layout at)
{
    if (pointer->kind == WH_POINTER_DRAG) {
        if (!app->reordering && fabs(pointer->y - app->drag_y0) < DRAG_START) return;
        if (!app->drag_path) return;
        app->reordering = true;
        update_drop(app, pointer, at);
        app->tree_dirty = true;
        frame(app);
        return;
    }
    if (pointer->kind != WH_POINTER_UP) return;
    const bool dragged = app->reordering;
    char *target = NULL;
    if (dragged && app->drop_state == 1) {
        if (app->drop_item != UIC_ITEM_NONE) target = explorer_path(app->files, app->drop_item);
        else if (app->drop_root && explorer_root(app->files)) target = strdup(explorer_root(app->files));
    }
    app->drop_item = UIC_ITEM_NONE;
    app->drop_root = false;
    app->drop_state = 0;
    app->reordering = false;
    app->drag = IN_NOTHING;
    app->tree_dirty = true;
    if (!dragged) {
        if (app->press_collapse) sel_single(app, app->tree_sel);
        if (app->click_opens) click_tree(app, pointer->y);
    } else if (target && app->drag_path) {
        pathset roots = {0};
        drag_roots(app, &roots);
        move_all(app, &roots, target);
        pathset_clear(&roots);
    }
    free(target);
    free(app->drag_path);
    app->drag_path = NULL;
    frame(app);
}

/* Presses a row: it is selected, and opens if released without dragging. */

/* Presses a row. A plain press selects it, and opens it if released without
 * dragging. With Shift it extends the selection, with Command it toggles the
 * row, and neither opens anything. */
void press_tree_row(app_state *app, double y, unsigned modifiers)
{
    uic_tree *tree = explorer_tree(app->files);
    const size_t row = (size_t)((y + app->tree_scroll) / rows_height(app->list_painter));
    const uic_item item = uic_tree_row(tree, row, NULL);
    const bool extend = (modifiers & WH_MOD_SHIFT) != 0, toggle = (modifiers & WH_MOD_SUPER) != 0;
    tree_focus_set(app, true);
    char *path = item ? explorer_path(app->files, item) : NULL;
    app->press_collapse = app->click_opens = false;
    if (!path) {
        if (!extend && !toggle) sel_single(app, NULL);
    } else if (extend) {
        tree_go(app, (long)row, true);
    } else if (toggle) {
        if (pathset_contains(&app->tree_set, path)) pathset_remove(&app->tree_set, path);
        else pathset_add(&app->tree_set, path);
        free(app->tree_sel);
        free(app->tree_anchor);
        app->tree_sel = strdup(path);
        app->tree_anchor = strdup(path);
    } else {
        if (pathset_contains(&app->tree_set, path) && app->tree_set.count > 1) {
            /* It may start a drag of them all, so the others stay until release. */
            app->press_collapse = true;
            free(app->tree_sel);
            app->tree_sel = strdup(path);
        } else {
            sel_single(app, path);
        }
        app->click_opens = true;
    }
    free(app->drag_path);
    app->drag_path = path;
    app->drag = ON_TREE_ITEM;
    app->drag_y0 = y;
    app->reordering = false;
    app->drop_item = UIC_ITEM_NONE;
    app->tree_dirty = true;
    frame(app);
}

/* Keys while the file list has the focus. False leaves a key to the menus. */
bool tree_key(app_state *app, const wh_key *key)
{
    if (completion_open(app->suggest) || palette_shown(app->box)) return false;
    uic_tree *tree = explorer_tree(app->files);
    const uic_item item = app->tree_sel ? explorer_find(app->files, app->tree_sel) : UIC_ITEM_NONE;
    const uic_item parent = item ? uic_tree_parent(tree, item) : UIC_ITEM_NONE;
    const tree_cursor at = {
        .here = focus_row(app), .count = (long)uic_tree_row_count(tree),
        .page = (long)(app->tree_bars.view.height / rows_height(app->list_painter)) - 1,
        .has_item = item != UIC_ITEM_NONE,
        .is_folder = item && uic_tree_is_container(tree, item), .is_open = item && uic_tree_is_open(tree, item),
        .parent_row = parent != UIC_ITEM_NONE ? (long)uic_tree_row_of(tree, parent) : -1,
        .has_child = item && uic_tree_first_child(tree, item) != UIC_ITEM_NONE,
        .selected = app->tree_set.count};
    const unsigned other = WH_MOD_SUPER | WH_MOD_CONTROL | WH_MOD_ALT;
    const tree_action action = tree_key_action(key->native_code, (key->modifiers & WH_MOD_SHIFT) != 0,
                                               (key->modifiers & other) != 0,
                                               (key->modifiers & WH_MOD_SUPER) != 0, &at);
    switch (action.what) {
    case TREE_PASS: return false;
    case TREE_GO: tree_go(app, action.row, action.extend); break;
    case TREE_TOGGLE: toggle_folder(app, item); break;
    case TREE_OPEN_FILE:
        if (app->tree_sel) open_path(app, app->tree_sel);
        break;
    case TREE_RENAME: menu_tree_rename(app); break;
    case TREE_DELETE: menu_tree_delete(app); break;
    case TREE_UNSELECT:
        sel_single(app, app->tree_sel);
        frame(app);
        break;
    case TREE_LEAVE: tree_focus_set(app, false); break;
    case TREE_SWALLOW: break;
    }
    /* Every other key is left alone, so that it does not edit the document. */
    return true;
}

