#include "app_state.h"
#include "app_services.h"

/* ---- Context menus ---- */

typedef struct {
    libcocoa_context_menu_item items[24];
    bool enabled[24];
    size_t count;
} menu_builder;

static void menu_add(menu_builder *menu, const char *title, libcocoa_callback invoke, void *context, bool enabled)
{
    if (menu->count == sizeof(menu->items) / sizeof(menu->items[0])) return;
    menu->items[menu->count] = (libcocoa_context_menu_item){title, invoke, context};
    menu->enabled[menu->count++] = enabled;
}

/* Only between two items, so a menu never starts or ends with one. */
static void menu_separate(menu_builder *menu)
{
    if (menu->count && menu->count < sizeof(menu->items) / sizeof(menu->items[0]) && menu->items[menu->count - 1].title) {
        menu->items[menu->count] = (libcocoa_context_menu_item){NULL, NULL, NULL};
        menu->enabled[menu->count++] = true;
    }
}

static void menu_popup(app_state *app, menu_builder *menu, double x, double y)
{
    if (menu->count && !menu->items[menu->count - 1].title) --menu->count;
    if (!menu->count) return;
    libcocoa_ref native = libcocoa_context_menu_create(menu->items, menu->count);
    if (!native) return;
    for (size_t i = 0; i < menu->count; ++i) {
        if (menu->items[i].title && !menu->enabled[i]) libcocoa_context_menu_set_item_enabled(native, i, false);
    }
    app->drag = IN_NOTHING;
    /* Returns when the menu closes, after running the chosen item. */
    libcocoa_context_menu_popup(native, (libcocoa_ref)wh_macos_input_view(app->input), x, y);
    libcocoa_release(native);
    free(app->menu_path);
    app->menu_path = NULL;
    frame(app);
}

static void menu_cut_text(void *context) { on_command(context, WH_COMMAND_CUT, false); }
static void menu_copy_text(void *context) { on_command(context, WH_COMMAND_COPY, false); }
static void menu_paste_text(void *context) { on_command(context, WH_COMMAND_PASTE, false); }
static void menu_select_everything(void *context) { on_command(context, WH_COMMAND_SELECT_ALL, false); }
static void menu_copy_path(void *context) { copy_text(((app_state *)context)->menu_path); }
static void menu_reveal(void *context) { reveal_in_finder(((app_state *)context)->menu_path); }

static void menu_tab_close(void *context)
{
    app_state *app = context;
    close_tab(app, app->menu_tab);
}

/* Unsaved tabs stay, so that nothing is lost or asked about in a row. */
static void menu_tab_close_others(void *context)
{
    app_state *app = context;
    if (tabs_busy(app) || !activate(app, app->menu_tab)) return;
    const size_t count = tabs_count(app->tabs);
    tab **others = malloc(count * sizeof(*others));
    if (!others) return;
    size_t used = 0;
    for (size_t i = 0; i < count; ++i) {
        tab *one = tabs_at(app->tabs, i);
        if (one != app->menu_tab && !editor_modified(one->ed)) others[used++] = one;
    }
    for (size_t i = 0; i < used; ++i) close_tab(app, others[i]);
    free(others);
}

static void menu_tree_open(void *context)
{
    app_state *app = context;
    click_tree(app, app->menu_y);
}

static bool has_selection(editor *ed)
{
    char *text = editor_copy_selection(ed);
    free(text);
    return text != NULL;
}

/* A right click inside the selection keeps it, and elsewhere puts the caret
 * there, as a click would. */
static void aim_at(app_state *app, editor *ed, const wh_pointer *pointer)
{
    const ime_selection before = editor_document(ed)->selection;
    wh_pointer press = *pointer;
    press.kind = WH_POINTER_DOWN;
    press.button = WH_BUTTON_PRIMARY;
    press.click_count = 1;
    press.modifiers = 0;
    editor_pointer(ed, &press);
    press.kind = WH_POINTER_UP;
    editor_pointer(ed, &press);
    if (before.anchor != before.cursor) {
        const long long low = before.anchor < before.cursor ? before.anchor : before.cursor;
        const long long high = before.anchor < before.cursor ? before.cursor : before.anchor;
        const long long now = editor_document(ed)->selection.cursor;
        if (now >= low && now <= high) editor_select(ed, (size_t)low, (size_t)high);
    }
    (void)app;
}

void context_menu(app_state *app, layout at, const wh_pointer *pointer)
{
    if (palette_shown(app->box) || tabs_busy(app)) return;
    if (!inside(at.tree, pointer->x, pointer->y)) tree_focus_set(app, false);
    dismiss(app);
    end_composition(app);
    menu_builder menu = {0};
    const double x = pointer->x, y = pointer->y;
    if (inside(at.tabs, x, y)) {
        bool close;
        tab *hit = tabs_hit(app->tabs, x - at.tabs.x, &close);
        if (!hit || !activate(app, hit)) return;
        app->menu_tab = hit;
        const bool named = hit->file.path != NULL;
        app->menu_path = named ? strdup(hit->file.path) : NULL;
        menu_add(&menu, "閉じる", menu_tab_close, app, true);
        menu_add(&menu, "他のタブを閉じる（未保存のものは残す）", menu_tab_close_others, app, tabs_count(app->tabs) > 1);
        menu_separate(&menu);
        menu_add(&menu, "パスをコピー", menu_copy_path, app, app->menu_path != NULL);
        menu_add(&menu, "Finder で表示", menu_reveal, app, app->menu_path != NULL);
    } else if (inside(at.tree, x, y)) {
        uic_tree *tree = explorer_tree(app->files);
        const uic_item item = uic_tree_row(tree, (size_t)((y + app->tree_scroll) / rows_height(app->list_painter)),
                                           NULL);
        app->menu_y = y;
        tree_focus_set(app, true);
        char *hit = item ? explorer_path(app->files, item) : NULL;
        if (!hit) {
            sel_single(app, NULL);
        } else if (!pathset_contains(&app->tree_set, hit)) {
            sel_single(app, hit);
        } else {
            free(app->tree_sel);
            app->tree_sel = strdup(hit);
        }
        free(hit);
        app->tree_dirty = true;
        const bool rooted = explorer_root(app->files) != NULL;
        const bool single = app->tree_set.count <= 1;
        if (item) {
            menu_add(&menu, uic_tree_is_container(tree, item) ? "フォルダを開閉" : "開く", menu_tree_open, app, true);
            menu_separate(&menu);
        }
        menu_add(&menu, "新しいファイル…", menu_tree_new_file, app, rooted);
        menu_add(&menu, "新しいフォルダ…", menu_tree_new_folder, app, rooted);
        menu_separate(&menu);
        if (item) {
            menu_add(&menu, "切り取り", menu_tree_cut, app, true);
            menu_add(&menu, "コピー", menu_tree_copy, app, true);
        }
        menu_add(&menu, "貼り付け", menu_tree_paste, app, can_tree_paste(app));
        if (item) {
            menu_add(&menu, "複製", menu_tree_duplicate, app, true);
            menu_separate(&menu);
            menu_add(&menu, "名前の変更…", menu_tree_rename, app, single);
            menu_add(&menu, "削除…", menu_tree_delete, app, true);
            menu_separate(&menu);
            menu_add(&menu, "パスをコピー", menu_tree_copy_path, app, true);
            menu_add(&menu, "相対パスをコピー", menu_tree_copy_relative, app, true);
            menu_add(&menu, "Finder で表示", menu_tree_reveal, app, true);
            menu_separate(&menu);
            menu_add(&menu, item && uic_tree_is_container(tree, item) ? "フォルダ内を検索…" : "同じフォルダ内を検索…",
                     menu_tree_search, app, true);
        }
        menu_separate(&menu);
        menu_add(&menu, "ファイル一覧を更新", menu_refresh_tree, app, true);
        if (!item) menu_add(&menu, "フォルダを開く…", menu_open_folder, app, true);
        frame(app);
    } else if (app->panel_shown && inside(at.panel, x, y)) {
        if (!editor_over_scrollbar(app->panel, x, y)) aim_at(app, app->panel, pointer);
        app->panel_active = true;
        menu_add(&menu, "コピー", menu_copy_text, app, has_selection(app->panel));
        menu_add(&menu, "すべてを選択", menu_select_everything, app, true);
        menu_separate(&menu);
        menu_add(&menu, "出力を隠す", menu_toggle_panel, app, true);
    } else if (inside(at.status, x, y)) {
        menu_add(&menu, "次の問題へ", menu_next_problem, app, analysing(app));
    } else if (inside(at.editor, x, y) && !editor_over_scrollbar(app->tab->ed, x, y)) {
        aim_at(app, app->tab->ed, pointer);
        ime_context_notify_text_changed(app->ime);
        app->panel_active = false;
        const bool selected = has_selection(app->tab->ed);
        menu_add(&menu, "カット", menu_cut_text, app, selected);
        menu_add(&menu, "コピー", menu_copy_text, app, selected);
        menu_add(&menu, "ペースト", menu_paste_text, app, true);
        menu_add(&menu, "すべてを選択", menu_select_everything, app, true);
        menu_separate(&menu);
        menu_add(&menu, "定義へ移動", menu_definition, app, can_ask(app));
        menu_add(&menu, "文書を整形", menu_format, app, can_ask(app));
        menu_separate(&menu);
        menu_add(&menu, "行コメントの切り替え", menu_comment, app, can_comment(app));
        menu_add(&menu, "字下げ", menu_indent, app, true);
        menu_add(&menu, "字下げ解除", menu_outdent, app, true);
        frame(app);
    }
    menu_popup(app, &menu, x, y);
}

