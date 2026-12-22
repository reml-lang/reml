/* The menu bar, the context menus, and the editing commands and shortcuts that
 * only they and the keys reach. A menu item with a key does what the key does. */
#include "app.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { FIRST_ID = 1000, CTRL = WH_MOD_CONTROL, SHIFT = WH_MOD_SHIFT, ALT = WH_MOD_ALT };

static void change_lines(app_state *app, editor_line_action action)
{
    end_composition(app);
    dismiss(app);
    if (app->tree_focus) tree_focus_set(app, false);
    editor_lines(app->tab->ed, action);
    edited(app);
}

void next_problem(app_state *app)
{
    end_composition(app);
    dismiss(app);
    const document *doc = editor_document(app->tab->ed);
    size_t line, start;
    if (!problems_next(app->tab->found, doc_line_of(doc, (size_t)doc->selection.cursor), &line, &start)) return;
    /* Columns for editor_go_to count code points from one. */
    const size_t first = doc_line_start(doc, line);
    size_t column = 1;
    for (size_t i = 0; i < start; ++i) {
        char byte;
        doc_visible_copy(doc, first + i, first + i + 1, &byte);
        if (((unsigned char)byte & 0xc0) != 0x80) ++column;
    }
    editor_go_to(app->tab->ed, line + 1, column);
    edited(app);
}

void zoom(app_state *app, int direction)
{
    ide_settings settings = app->settings;
    settings.font_size = settings_font_step(settings.font_size, direction);
    apply_settings(app, settings);
    settings_refresh(app);
}

static void toggle_line_numbers(app_state *app)
{
    ide_settings settings = app->settings;
    settings.line_numbers = !settings.line_numbers;
    apply_settings(app, settings);
    settings_refresh(app);
}

bool commands_key(app_state *app, const wh_key *key)
{
    const unsigned mods = key->modifiers;
    const unsigned vk = key->native_code;
    if (editor_document(focused_editor(app))->composing) return false;
    if (vk == VK_F3 && !(mods & (CTRL | ALT))) find_step(app, (mods & SHIFT) != 0);
    else if (vk == VK_F8 && !mods) next_problem(app);
    else if (mods == ALT && (vk == VK_UP || vk == VK_DOWN))
        change_lines(app, vk == VK_UP ? EDITOR_MOVE_UP : EDITOR_MOVE_DOWN);
    else if (mods == (ALT | SHIFT) && (vk == VK_UP || vk == VK_DOWN))
        change_lines(app, vk == VK_UP ? EDITOR_COPY_UP : EDITOR_COPY_DOWN);
    else if (!(mods & CTRL) || (mods & ALT)) return false;
    else if (vk == VK_OEM_PLUS || vk == VK_ADD) zoom(app, 1);
    else if (vk == VK_OEM_MINUS || vk == VK_SUBTRACT) zoom(app, -1);
    else if (vk == '0') zoom(app, 0);
    else if (mods & SHIFT) return false;
    else if (vk == 'F') find_open(app, false);
    else if (vk == 'H') find_open(app, true);
    else if (vk == 'E') find_use_selection(app);
    else if (vk == 'G') box_open_line(app);
    else if (vk == 'D') {
        end_composition(app);
        dismiss(app);
        editor_add_occurrence(app->tab->ed);
        edited(app);
    } else if (vk == VK_OEM_2 || vk == VK_DIVIDE) {
        if (is_reml(app)) change_lines(app, EDITOR_COMMENT);
    } else if (vk == VK_OEM_6) change_lines(app, EDITOR_INDENT);
    else if (vk == VK_OEM_4) change_lines(app, EDITOR_OUTDENT);
    else if (vk == VK_OEM_COMMA) settings_show(app);
    else return false;
    return true;
}

/* ---- The menu bar. */

typedef enum { ITEM_END, ITEM_MENU, ITEM_SEPARATOR, ITEM_KEY, ITEM_COMMAND, ITEM_TREE, ITEM_DO } item_kind;

typedef struct {
    item_kind kind;
    const char *label, *keys;
    unsigned mods, vk;
    void (*run)(app_state *app);
} item;

static void do_reload(app_state *app) { reload_current(app); }
static void do_numbers(app_state *app) { toggle_line_numbers(app); }
static void do_refresh(app_state *app) { tree_refresh(app); }
static void do_comment(app_state *app) { if (is_reml(app)) change_lines(app, EDITOR_COMMENT); }

#define KEY(label, keys, mods, vk) {ITEM_KEY, label, keys, mods, vk, NULL}
#define CMD(label, keys, command) {ITEM_COMMAND, label, keys, 0, command, NULL}
#define TREE(label, keys, mods, vk) {ITEM_TREE, label, keys, mods, vk, NULL}
#define DO(label, keys, run) {ITEM_DO, label, keys, 0, 0, run}
#define MENU(label) {ITEM_MENU, label, NULL, 0, 0, NULL}
#define LINE {ITEM_SEPARATOR, NULL, NULL, 0, 0, NULL}

static const item items[] = {
    MENU("ファイル(&F)"),
    KEY("新しいタブ", "Ctrl+T", CTRL, 'T'),
    KEY("新しいファイル…", "Ctrl+N", CTRL, 'N'),
    KEY("新しいフォルダ…", "Ctrl+Shift+N", CTRL | SHIFT, 'N'),
    LINE,
    KEY("開く…", "Ctrl+O", CTRL, 'O'),
    KEY("フォルダを開く…", "Ctrl+Shift+O", CTRL | SHIFT, 'O'),
    KEY("フォルダ内のファイルを開く…", "Ctrl+P", CTRL, 'P'),
    LINE,
    KEY("保存", "Ctrl+S", CTRL, 'S'),
    KEY("名前を付けて保存…", "Ctrl+Shift+S", CTRL | SHIFT, 'S'),
    DO("ディスクから読み直す", NULL, do_reload),
    LINE,
    KEY("設定…", "Ctrl+,", CTRL, VK_OEM_COMMA),
    KEY("タブを閉じる", "Ctrl+W", CTRL, 'W'),

    MENU("編集(&E)"),
    CMD("元に戻す", "Ctrl+Z", WH_COMMAND_UNDO),
    CMD("やり直し", "Ctrl+Y", WH_COMMAND_REDO),
    LINE,
    CMD("切り取り", "Ctrl+X", WH_COMMAND_CUT),
    CMD("コピー", "Ctrl+C", WH_COMMAND_COPY),
    CMD("貼り付け", "Ctrl+V", WH_COMMAND_PASTE),
    CMD("すべて選択", "Ctrl+A", WH_COMMAND_SELECT_ALL),
    LINE,
    KEY("検索…", "Ctrl+F", CTRL, 'F'),
    KEY("置換…", "Ctrl+H", CTRL, 'H'),
    KEY("次を検索", "F3", 0, VK_F3),
    KEY("前を検索", "Shift+F3", SHIFT, VK_F3),
    KEY("選択部分を検索に使う", "Ctrl+E", CTRL, 'E'),
    KEY("フォルダ内を検索…", "Ctrl+Shift+F", CTRL | SHIFT, 'F'),
    LINE,
    KEY("行へ移動…", "Ctrl+G", CTRL, 'G'),
    KEY("定義へ移動", "F12", 0, VK_F12),
    KEY("移動前の位置に戻る", "Alt+←", ALT, VK_LEFT),
    LINE,
    KEY("補完候補", "Ctrl+I", CTRL, 'I'),
    KEY("文書を整形", "Shift+Alt+F", SHIFT | ALT, 'F'),
    KEY("型などの情報", "F1", 0, VK_F1),
    LINE,
    KEY("次の一致を選択に追加", "Ctrl+D", CTRL, 'D'),
    DO("行コメントの切り替え", "Ctrl+/", do_comment),
    KEY("字下げ", "Ctrl+]", CTRL, VK_OEM_6),
    KEY("字下げ解除", "Ctrl+[", CTRL, VK_OEM_4),
    KEY("行を上へ移動", "Alt+↑", ALT, VK_UP),
    KEY("行を下へ移動", "Alt+↓", ALT, VK_DOWN),
    KEY("行を上へ複製", "Shift+Alt+↑", SHIFT | ALT, VK_UP),
    KEY("行を下へ複製", "Shift+Alt+↓", SHIFT | ALT, VK_DOWN),

    MENU("表示(&V)"),
    KEY("ファイル一覧の表示／非表示", "Ctrl+B", CTRL, 'B'),
    KEY("ファイル一覧にフォーカス", "Ctrl+Shift+E", CTRL | SHIFT, 'E'),
    DO("ファイル一覧を更新", NULL, do_refresh),
    DO("行番号の表示／非表示", NULL, do_numbers),
    KEY("出力の表示／非表示", "Ctrl+J", CTRL, 'J'),
    LINE,
    KEY("文字を拡大", "Ctrl++", CTRL, VK_OEM_PLUS),
    KEY("文字を縮小", "Ctrl+-", CTRL, VK_OEM_MINUS),
    KEY("文字サイズを既定に戻す", "Ctrl+0", CTRL, '0'),
    LINE,
    KEY("次のタブ", "Ctrl+Tab", CTRL, VK_TAB),
    KEY("前のタブ", "Ctrl+Shift+Tab", CTRL | SHIFT, VK_TAB),

    MENU("ファイル一覧(&L)"),
    TREE("名前の変更…", "F2", 0, VK_F2),
    TREE("複製", "Ctrl+D", CTRL, 'D'),
    TREE("ゴミ箱に入れる…", "Delete", 0, VK_DELETE),
    LINE,
    TREE("切り取り", "Ctrl+X", CTRL, 'X'),
    TREE("コピー", "Ctrl+C", CTRL, 'C'),
    TREE("貼り付け", "Ctrl+V", CTRL, 'V'),
    LINE,
    TREE("パスをコピー", "Shift+Alt+C", SHIFT | ALT, 'C'),
    TREE("相対パスをコピー", "Shift+Alt+R", SHIFT | ALT, 'R'),
    TREE("エクスプローラーで表示", "Ctrl+Alt+R", CTRL | ALT, 'R'),

    MENU("実行(&R)"),
    KEY("実行", "F5", 0, VK_F5),
    KEY("チェック", "F6", 0, VK_F6),
    KEY("停止", "Shift+F5", SHIFT, VK_F5),
    LINE,
    KEY("次の問題へ", "F8", 0, VK_F8),
    {ITEM_END, NULL, NULL, 0, 0, NULL}};

static void append(HMENU menu, UINT flags, UINT_PTR id, const char *label, const char *keys)
{
    char text[256];
    snprintf(text, sizeof(text), keys ? "%s\t%s" : "%s", label, keys);
    wchar_t *wide = win_wide(text);
    if (wide) AppendMenuW(menu, flags, id, wide);
    free(wide);
}

void menus_install(app_state *app)
{
    app->menubar = CreateMenu();
    HMENU sub = NULL;
    for (size_t i = 0; items[i].kind != ITEM_END; ++i) {
        const item *one = &items[i];
        if (one->kind == ITEM_MENU) {
            sub = CreatePopupMenu();
            append(app->menubar, MF_POPUP, (UINT_PTR)sub, one->label, NULL);
        } else if (one->kind == ITEM_SEPARATOR) {
            AppendMenuW(sub, MF_SEPARATOR, 0, NULL);
        } else {
            append(sub, MF_STRING, FIRST_ID + i, one->label, one->keys);
        }
    }
    SetMenu(wh_win32_window(app->window), app->menubar);
}

static bool available(app_state *app, const item *one)
{
    if (one->kind == ITEM_TREE) return app->tree_focus && app->tree_set.count;
    if (one->run == do_comment) return is_reml(app);
    if (one->run == do_reload) return app->tab->file.path != NULL;
    if (one->kind == ITEM_KEY && one->vk == VK_F5 && one->mods == SHIFT) return app->job != NULL;
    return true;
}

void menus_update(app_state *app, HMENU menu)
{
    for (size_t i = 0; items[i].kind != ITEM_END; ++i) {
        if (items[i].kind == ITEM_MENU || items[i].kind == ITEM_SEPARATOR) continue;
        EnableMenuItem(menu, (UINT)(FIRST_ID + i),
                       MF_BYCOMMAND | (available(app, &items[i]) ? MF_ENABLED : MF_GRAYED));
    }
}

unsigned menu_find_id(const char *label)
{
    for (size_t i = 0; items[i].kind != ITEM_END; ++i) {
        if (items[i].label && items[i].kind != ITEM_MENU && !strcmp(items[i].label, label))
            return (unsigned)(FIRST_ID + i);
    }
    return 0;
}

void menu_invoke(app_state *app, unsigned id)
{
    size_t count = 0;
    while (items[count].kind != ITEM_END) ++count;
    if (id < FIRST_ID || id - FIRST_ID >= count || busy(app)) return;
    const item *one = &items[id - FIRST_ID];
    if (!available(app, one)) return;
    end_composition(app);
    if (one->kind != ITEM_COMMAND) box_close(app);
    switch (one->kind) {
    case ITEM_KEY:
        if (app->tree_focus && one->vk != 'B') tree_focus_set(app, false);
        app_key(app, one->mods, one->vk);
        break;
    case ITEM_COMMAND: app_command(app, (wh_command)one->vk); break;
    case ITEM_TREE: {
        const wh_key key = {.native_code = (uint16_t)one->vk, .modifiers = one->mods, .characters = ""};
        if (one->mods == CTRL && one->vk != 'D') {
            tree_command(app, one->vk == 'X' ? WH_COMMAND_CUT : one->vk == 'C' ? WH_COMMAND_COPY : WH_COMMAND_PASTE);
        } else {
            tree_on_key(app, &key);
        }
        break;
    }
    case ITEM_DO: one->run(app); break;
    default: break;
    }
}

/* ---- Context menus. */

enum { CONTEXT_LIMIT = 24 };

typedef struct {
    const char *labels[CONTEXT_LIMIT];
    int actions[CONTEXT_LIMIT];
    bool enabled[CONTEXT_LIMIT];
    size_t count;
} context;

enum { DO_LINE, DO_MENU_ID, DO_TREE_OPEN, DO_TAB_CLOSE, DO_TAB_OTHERS, DO_COPY_PATH, DO_REVEAL,
       DO_PANEL_COPY, DO_PANEL_ALL, DO_TREE_SEARCH };

static void add(context *menu, const char *label, int action, bool enabled)
{
    if (menu->count == CONTEXT_LIMIT) return;
    menu->labels[menu->count] = label;
    menu->actions[menu->count] = action;
    menu->enabled[menu->count++] = enabled;
}

static void separate(context *menu)
{
    if (menu->count && menu->labels[menu->count - 1]) add(menu, NULL, DO_LINE, true);
}

/* An item of the menu bar, shown here too. */
static void shared(app_state *app, context *menu, const char *label)
{
    const unsigned id = menu_find_id(label);
    if (id) add(menu, label, (int)id, available(app, &items[id - FIRST_ID]));
}

static void tree_shared(context *menu, const char *label, bool enabled)
{
    for (size_t i = 0; items[i].kind != ITEM_END; ++i) {
        if (items[i].kind == ITEM_TREE && !strcmp(items[i].label, label))
            add(menu, label, (int)(FIRST_ID + i), enabled);
    }
}

/* Unsaved tabs stay, so that nothing is lost or asked about in a row. */
static void close_others(app_state *app, tab *keep)
{
    for (size_t i = tabs_count(app->tabs); i-- > 0;) {
        tab *one = tabs_at(app->tabs, i);
        if (one != keep && !editor_modified(one->ed)) tabs_close(app->tabs, one);
    }
    paint(app);
}

static void perform(app_state *app, int action)
{
    if (action >= FIRST_ID) {
        menu_invoke(app, (unsigned)action);
        return;
    }
    const char *path = app->menu_path;
    if (action == DO_TREE_OPEN) {
        const wh_key space = {.native_code = VK_SPACE, .characters = ""};
        tree_on_key(app, &space);
    } else if (action == DO_TAB_CLOSE) {
        close_tab(app, app->menu_tab);
    } else if (action == DO_TAB_OTHERS) {
        close_others(app, app->menu_tab);
    } else if (action == DO_COPY_PATH && path) {
        platform_clipboard_write(path);
    } else if (action == DO_REVEAL && path) {
        platform_reveal(&path, 1);
    } else if (action == DO_PANEL_COPY) {
        char *text = editor_copy_selection(app->panel);
        if (text) platform_clipboard_write(text);
        free(text);
    } else if (action == DO_PANEL_ALL) {
        editor_command(app->panel, WH_COMMAND_SELECT_ALL, false);
        paint(app);
    } else if (action == DO_TREE_SEARCH) {
        box_open_text(app);
    }
}

/* Shows the menu and runs what is chosen. A scripted run chooses without one. */
static void popup(app_state *app, context *menu, double x, double y)
{
    while (menu->count && !menu->labels[menu->count - 1]) --menu->count;
    if (!menu->count) return;
    size_t used = 0;
    app->menu_shown[0] = '\0';
    for (size_t i = 0; i < menu->count; ++i) {
        const int n = snprintf(app->menu_shown + used, sizeof(app->menu_shown) - used, "%s%s | ",
                               menu->enabled[i] ? "" : "(灰) ", menu->labels[i] ? menu->labels[i] : "--");
        if (n < 0 || (size_t)n >= sizeof(app->menu_shown) - used) break;
        used += (size_t)n;
    }
    if (app->menu_pick >= 0) {
        const size_t pick = (size_t)app->menu_pick;
        app->menu_pick = -1;
        if (pick < menu->count && menu->labels[pick] && menu->enabled[pick]) perform(app, menu->actions[pick]);
        return;
    }
    HMENU native = CreatePopupMenu();
    if (!native) return;
    for (size_t i = 0; i < menu->count; ++i) {
        if (!menu->labels[i]) AppendMenuW(native, MF_SEPARATOR, 0, NULL);
        else append(native, MF_STRING | (menu->enabled[i] ? 0 : MF_GRAYED), i + 1, menu->labels[i], NULL);
    }
    HWND window = wh_win32_window(app->window);
    const double scale = GetDpiForWindow(window) / 96.0;
    POINT at = {(LONG)(x * scale), (LONG)(y * scale)};
    ClientToScreen(window, &at);
    ++app->asking; /* The system's loop runs while the menu is open. */
    const int chosen = TrackPopupMenu(native, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, 0,
                                      window, NULL);
    --app->asking;
    DestroyMenu(native);
    if (chosen > 0 && (size_t)chosen <= menu->count) perform(app, menu->actions[chosen - 1]);
}

static void set_menu_path(app_state *app, const char *path)
{
    free(app->menu_path);
    app->menu_path = path ? _strdup(path) : NULL;
}

/* A right click inside the selection keeps it, and elsewhere puts the caret
 * there, as a click would. */
static void aim_at(editor *ed, const wh_pointer *pointer)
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
        const uint64_t low = before.anchor < before.cursor ? before.anchor : before.cursor;
        const uint64_t high = before.anchor < before.cursor ? before.cursor : before.anchor;
        const uint64_t now = editor_document(ed)->selection.cursor;
        if (now >= low && now <= high) editor_select(ed, (size_t)low, (size_t)high);
    }
}

static bool has_selection(editor *ed)
{
    char *text = editor_copy_selection(ed);
    free(text);
    return text != NULL;
}

void context_menu(app_state *app, const wh_pointer *pointer)
{
    if (app->box.mode != BOX_NONE || busy(app)) return;
    const double x = pointer->x, y = pointer->y;
    const double bar = rows_height(app->list_painter) + 8;
    end_composition(app);
    dismiss(app);
    context menu = {0};
    if (x < app->left) {
        uic_tree *tree = explorer_tree(app->files);
        const uic_item hit = uic_tree_row(tree, (size_t)((y + app->tree_scroll) / rows_height(app->list_painter)),
                                          NULL);
        /* A click chooses the row, unless it is one of several already chosen. */
        char *path = hit ? explorer_path(app->files, hit) : NULL;
        tree_focus_set(app, true);
        if (!path) {
            pathset_clear(&app->tree_set);
            free(app->tree_sel);
            app->tree_sel = NULL;
        } else if (!pathset_contains(&app->tree_set, path)) {
            pathset_clear(&app->tree_set);
            pathset_add(&app->tree_set, path);
            free(app->tree_sel);
            app->tree_sel = _strdup(path);
        } else {
            free(app->tree_sel);
            app->tree_sel = _strdup(path);
        }
        free(path);
        paint(app);
        if (hit) {
            add(&menu, uic_tree_is_container(tree, hit) ? "フォルダを開閉" : "開く", DO_TREE_OPEN, true);
            separate(&menu);
        }
        shared(app, &menu, "新しいファイル…");
        shared(app, &menu, "新しいフォルダ…");
        separate(&menu);
        if (hit) {
            tree_shared(&menu, "切り取り", true);
            tree_shared(&menu, "コピー", true);
        }
        tree_shared(&menu, "貼り付け", app->clip.count > 0);
        if (hit) {
            tree_shared(&menu, "複製", true);
            separate(&menu);
            tree_shared(&menu, "名前の変更…", app->tree_set.count <= 1);
            tree_shared(&menu, "ゴミ箱に入れる…", true);
            separate(&menu);
            tree_shared(&menu, "パスをコピー", true);
            tree_shared(&menu, "相対パスをコピー", true);
            tree_shared(&menu, "エクスプローラーで表示", true);
            separate(&menu);
            add(&menu, "フォルダ内を検索…", DO_TREE_SEARCH, true);
        }
        separate(&menu);
        shared(app, &menu, "ファイル一覧を更新");
        if (!hit) shared(app, &menu, "フォルダを開く…");
    } else if (y < bar) {
        bool close;
        tab *hit = tabs_hit(app->tabs, x - app->left, &close);
        if (!hit || !activate(app, hit)) return;
        app->menu_tab = hit;
        set_menu_path(app, hit->file.path);
        add(&menu, "閉じる", DO_TAB_CLOSE, true);
        add(&menu, "他のタブを閉じる（未保存のものは残す）", DO_TAB_OTHERS, tabs_count(app->tabs) > 1);
        separate(&menu);
        add(&menu, "パスをコピー", DO_COPY_PATH, app->menu_path != NULL);
        add(&menu, "エクスプローラーで表示", DO_REVEAL, app->menu_path != NULL);
    } else if (app->panel_shown && y >= app->panel_top) {
        aim_at(app->panel, pointer);
        paint(app);
        add(&menu, "コピー", DO_PANEL_COPY, has_selection(app->panel));
        add(&menu, "すべて選択", DO_PANEL_ALL, true);
        separate(&menu);
        shared(app, &menu, "出力の表示／非表示");
    } else {
        if (app->tree_focus) tree_focus_set(app, false);
        if (app->find_focus) {
            app->find_focus = 0;
            focus_changed(app);
        }
        aim_at(app->tab->ed, pointer);
        if (app->ime) ime_context_notify_text_changed(app->ime);
        paint(app);
        const bool selected = has_selection(app->tab->ed);
        static const char *const clipboard[] = {"切り取り", "コピー", "貼り付け", "すべて選択"};
        for (int i = 0; i < 4; ++i) {
            const unsigned id = menu_find_id(clipboard[i]);
            add(&menu, clipboard[i], (int)id, i > 1 || selected);
        }
        separate(&menu);
        shared(app, &menu, "定義へ移動");
        shared(app, &menu, "文書を整形");
        separate(&menu);
        shared(app, &menu, "行コメントの切り替え");
        shared(app, &menu, "字下げ");
        shared(app, &menu, "字下げ解除");
    }
    popup(app, &menu, x, y);
}
