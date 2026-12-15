#include "app_state.h"
#include "app_services.h"

/* What the window sends in: commands, keys, the pointer, scrolling and focus, and what the input method asks of the editor. */

static ime_client active_client(const void *context)
{
    return editor_ime_client(((const app_state *)context)->tab->ed);
}

ime_result input_document(void *context, ime_document_info *out)
{
    const ime_client client = active_client(context);
    return client.get_document_info(client.userdata, out);
}

ime_result input_text(void *context, uint64_t revision, ime_range range, char *out)
{
    const ime_client client = active_client(context);
    return client.get_text(client.userdata, revision, range, out);
}

ime_result input_apply(void *context, const ime_transaction *transaction, uint64_t *revision)
{
    const ime_client client = active_client(context);
    return client.apply_transaction(client.userdata, transaction, revision);
}

ime_result input_rect(void *context, ime_range range, ime_range *actual, ime_rect *out)
{
    const ime_client client = active_client(context);
    return client.get_text_rect(client.userdata, range, actual, out);
}

ime_result input_hit(void *context, ime_point point, uint64_t *out)
{
    const ime_client client = active_client(context);
    return client.hit_test(client.userdata, point, out);
}

void redraw(void *context, uisurface *surface, uisurface_result result)
{
    app_state *app = context;
    (void)surface;
    if (result != UISURFACE_OK) return;
    frame(app);
    if (app->ime) ime_context_notify_layout_changed(app->ime);
}

/* Moving the caret or leaving the editor keeps the composed text. */
void end_composition(app_state *app)
{
    if (app->ime && editor_document(app->tab->ed)->composing) ime_context_commit(app->ime);
}

bool on_command(void *context, wh_command command, bool extend)
{
    app_state *app = context;
#ifdef IDE_GAME_PREVIEW
    if (app->preview_focus) preview_focus(app, false);
#endif
    if (app->tree_focus && !palette_shown(app->box)) {
        /* The edit commands of the menu act on the file list while it has the keys. */
        if (command == WH_COMMAND_COPY) tree_clip(app, false);
        else if (command == WH_COMMAND_CUT) tree_clip(app, true);
        else if (command == WH_COMMAND_PASTE) menu_tree_paste(app);
        else if (command == WH_COMMAND_SELECT_ALL) tree_select_all(app);
        return true;
    }
    if (command == WH_COMMAND_CANCEL) {
        if (editor_document(app->tab->ed)->composing) ime_context_reset(app->ime);
        else if (completion_open(app->suggest)) {
            dismiss(app);
            frame(app);
        } else if (editor_multiple(app->tab->ed)) {
            editor_command(app->tab->ed, WH_COMMAND_CANCEL, false);
            frame(app);
        } else if (palette_shown(app->box)) {
            box_close(app);
        } else if (findbar_shown(app->bar)) {
            find_close(app);
        } else suggest(app);
        return true;
    }
    end_composition(app);
    if (completion_count(app->suggest)) {
        if (command == WH_COMMAND_MOVE_UP || command == WH_COMMAND_MOVE_DOWN) {
            completion_move(app->suggest, command == WH_COMMAND_MOVE_UP ? -1 : 1);
            frame(app);
            return true;
        }
        if (command == WH_COMMAND_NEWLINE || command == WH_COMMAND_TAB) {
            accept_suggestion(app);
            return true;
        }
    }
    /* Deleting narrows the list; anything else leaves it. */
    if (command != WH_COMMAND_DELETE_BACKWARD) dismiss(app);
    /* Copying works in the output panel after clicking there. */
    if (app->panel_active && (command == WH_COMMAND_COPY || command == WH_COMMAND_SELECT_ALL)) {
        if (command == WH_COMMAND_COPY) copy_selection(app->panel);
        else editor_command(app->panel, command, false);
        frame(app);
        return true;
    }
    app->panel_active = false;
    switch (command) {
    case WH_COMMAND_COPY:
        copy_selection(app->tab->ed);
        return true;
    case WH_COMMAND_CUT:
        if (!copy_selection(app->tab->ed)) return true;
        editor_delete_selection(app->tab->ed);
        break;
    case WH_COMMAND_PASTE: {
        libcocoa_ref string = libcocoa_pasteboard_read_text(libcocoa_pasteboard_general());
        const char *text = string ? libcocoa_string_utf8(string) : NULL;
        if (text) editor_paste(app->tab->ed, text);
        break;
    }
    case WH_COMMAND_UNDO: editor_undo(app->tab->ed); break;
    case WH_COMMAND_REDO: editor_redo(app->tab->ed); break;
    default:
        if (!editor_command(app->tab->ed, command, extend)) return false;
    }
    if (completion_open(app->suggest)) {
        completion_update(app->suggest, editor_document(app->tab->ed), app->suggest_waiting);
    }
    edited(app);
    return true;
}

/* Option with the up and down arrows moves lines, and with Shift copies them.
 * F12 goes to a definition and Shift+Option+F formats. */
bool on_key(void *context, const wh_key *key)
{
    app_state *app = context;
    enum { ARROW_DOWN = 125, ARROW_UP = 126, KEY_F = 3, KEY_F1 = 122, KEY_F12 = 111 };
#ifdef IDE_GAME_PREVIEW
    if (app->preview_focus && preview_key(app, key)) return true;
#endif
    if (app->tree_focus && tree_key(app, key)) return true;
    if (keys_handle(app, key)) return true;
    if (key->native_code == KEY_F1 && !key->modifiers && !editor_document(app->tab->ed)->composing) {
        show_type_info(app);
        return true;
    }
    if (key->native_code == KEY_F12 && !key->modifiers && !editor_document(app->tab->ed)->composing) {
        go_to_definition(app);
        return true;
    }
    if (key->native_code == KEY_F && key->modifiers == (WH_MOD_ALT | WH_MOD_SHIFT) &&
        !editor_document(app->tab->ed)->composing) {
        format_document(app);
        return true;
    }
    if ((key->native_code != ARROW_UP && key->native_code != ARROW_DOWN) ||
        (key->modifiers & ~(unsigned)WH_MOD_SHIFT) != WH_MOD_ALT ||
        editor_document(app->tab->ed)->composing || completion_open(app->suggest)) return false;
    const bool up = key->native_code == ARROW_UP;
    if (key->modifiers & WH_MOD_SHIFT) change_lines(app, up ? EDITOR_COPY_UP : EDITOR_COPY_DOWN);
    else change_lines(app, up ? EDITOR_MOVE_UP : EDITOR_MOVE_DOWN);
    return true;
}

/* Clicking a location in the output moves to it. */
static void follow_location(app_state *app)
{
    char *selected = editor_copy_selection(app->panel);
    free(selected);
    if (selected) return; /* A drag selects text instead. */
    char *line = editor_copy_line(app->panel);
    char path[PATH_MAX], resolved[PATH_MAX];
    size_t row, column;
    tab *named = line && output_location(line, path, sizeof(path), &row, &column) && realpath(path, resolved)
                     ? tabs_find(app->tabs, resolved) : NULL;
    if (named && activate(app, named)) {
        editor_go_to(app->tab->ed, row, column);
        app->panel_active = false;
        ime_context_notify_text_changed(app->ime);
    }
    free(line);
}

/* Opens or closes a folder, or opens a file. */
void click_tree(app_state *app, double y)
{
    uic_tree *tree = explorer_tree(app->files);
    const uic_item item = uic_tree_row(tree, (size_t)((y + app->tree_scroll) / rows_height(app->list_painter)),
                                       NULL);
    if (!item) return;
    if (uic_tree_is_container(tree, item)) {
        explorer_toggle(app->files, item);
        /* Reading a folder again gives its entries new ids. */
        select_in_tree(app);
        watch_tree(app);
        frame(app);
        return;
    }
    char *path = explorer_path(app->files, item);
    if (!path) return;
    open_path(app, path);
    free(path);
}

/* Moves the dragged edge with the pointer, and remembers it on release. */
static void drag_edge(app_state *app, const wh_pointer *pointer)
{
    const bool tree = app->drag == ON_TREE_EDGE;
    const double height = uisurface_get_metrics(app->surface).height;
    if (pointer->kind == WH_POINTER_DRAG) {
        const double wanted = tree ? pointer->x - app->grabbed : height - (pointer->y - app->grabbed);
        const double size = tree ? tree_width_for(app, wanted) : panel_height_for(app, wanted);
        double *chosen = tree ? &app->tree_width : &app->panel_height;
        if (size == *chosen) return;
        *chosen = size;
        relayout(app);
    } else if (pointer->kind == WH_POINTER_UP && app->settings_domain) {
        settings_save_length(app->settings_domain, tree ? "tree_width" : "panel_height",
                             tree ? app->tree_width : app->panel_height);
    }
}

/* The held tab follows the pointer. Moving past an end of the bar scrolls it. */
static void drag_tab(app_state *app, const wh_pointer *pointer, uisurface_rect area)
{
    if (pointer->kind == WH_POINTER_UP) {
        app->reordering = false;
        app->drag = IN_NOTHING;
        app->tabs_painted = 0;
        frame(app);
        return;
    }
    if (pointer->kind != WH_POINTER_DRAG) return;
    if (!app->reordering && fabs(pointer->x - app->dragged_from) < DRAG_START) return;
    app->reordering = true;
    const double x = pointer->x - area.x;
    if (x < 0) tabs_scroll(app->tabs, x);
    else if (x > area.width) tabs_scroll(app->tabs, x - area.width);
    tabs_drag(app->tabs, app->dragged, x + tabs_offset(app->tabs) - app->grabbed);
    /* The tab is drawn where the pointer holds it, inside the bar. */
    double left = x - app->grabbed;
    if (left > area.width - app->dragged->width) left = area.width - app->dragged->width;
    if (left < 0) left = 0;
    app->tab_float = left;
    app->tabs_painted = 0;
    frame(app);
}

/* The middle button only selects text. False when it was pressed elsewhere. */
static bool press_middle(app_state *app, layout at, const wh_pointer *pointer)
{
    const bool in_panel = app->panel_shown && inside(at.panel, pointer->x, pointer->y) &&
                          !editor_over_scrollbar(app->panel, pointer->x, pointer->y);
    const bool in_editor = inside(at.editor, pointer->x, pointer->y) &&
                           !editor_over_scrollbar(app->tab->ed, pointer->x, pointer->y) &&
                           !inside(panel_grip(app, at), pointer->x, pointer->y);
    app->drag = in_panel ? IN_PANEL : in_editor ? IN_EDITOR : IN_NOTHING;
    if (app->drag == IN_NOTHING) return false;
    dismiss(app);
    app->bar_held = false;
    end_composition(app);
    app->panel_active = in_panel;
    return true;
}

void on_pointer(void *context, const wh_pointer *pointer)
{
    app_state *app = context;
    const layout at = arrange(app);
#ifdef IDE_GAME_PREVIEW
    if (app->preview && pointer->kind == WH_POINTER_DOWN) {
        bool game = app->panel_shown && !palette_shown(app->box) &&
                    inside(at.panel, pointer->x, pointer->y) && !inside(panel_grip(app, at), pointer->x, pointer->y);
        preview_focus(app, game);
        if (game) { app->drag = IN_NOTHING; return; }
    }
#endif
    /* The right button, or a control-click, shows a menu for what is under it. */
    if (pointer->button == WH_BUTTON_SECONDARY) {
        if (pointer->kind == WH_POINTER_DOWN) context_menu(app, at, pointer);
        return;
    }
    if (pointer->kind == WH_POINTER_DOWN && !palette_shown(app->box) && !inside(at.tree, pointer->x, pointer->y)) {
        tree_focus_set(app, false);
    }
    if (pointer->kind == WH_POINTER_DOWN && pointer->button == WH_BUTTON_MIDDLE) {
        if (!press_middle(app, at, pointer)) return;
    } else if (pointer->kind == WH_POINTER_DOWN) {
        if (palette_shown(app->box)) {
            app->drag = IN_NOTHING;
            const ptrdiff_t row = palette_row_at(app->box, pointer->x, pointer->y);
            if (row >= 0) {
                palette_select(app->box, (size_t)row);
                box_accept(app, row);
                return;
            }
        }
        if (completion_open(app->suggest)) {
            app->drag = IN_NOTHING;
            if (inside(app->popup, pointer->x, pointer->y)) {
                completion_select(app->suggest, app->popup_first +
                    (size_t)((pointer->y - app->popup.y) / rows_height(app->list_painter)));
                accept_suggestion(app);
                return;
            }
            dismiss(app);
        }
        if (inside(at.tabs, pointer->x, pointer->y)) {
            app->drag = IN_NOTHING;
            bool close;
            tab *hit = tabs_hit(app->tabs, pointer->x - at.tabs.x, &close);
            if (hit && close) {
                close_tab(app, hit);
            } else if (hit && activate(app, hit)) {
                app->drag = ON_TAB;
                app->dragged = hit;
                app->dragged_from = pointer->x;
                app->reordering = false;
                /* After activating, which may have scrolled it into view. */
                app->grabbed = pointer->x - at.tabs.x + tabs_offset(app->tabs) - hit->x;
            }
            return;
        }
        /* Dragging an edge leaves any composition as it is. */
        if (inside(tree_grip(app, at), pointer->x, pointer->y)) {
            app->drag = ON_TREE_EDGE;
            app->grabbed = pointer->x - at.tree.width;
            frame(app);
            return;
        }
        if (inside(panel_grip(app, at), pointer->x, pointer->y)) {
            app->drag = ON_PANEL_EDGE;
            app->grabbed = pointer->y - at.panel.y;
            frame(app);
            return;
        }
        /* So does using a scroll bar. */
        const bool tree_vertical = scrollbar_contains(&app->tree_bars.vertical, pointer->x, pointer->y);
        if (tree_vertical || scrollbar_contains(&app->tree_bars.horizontal, pointer->x, pointer->y)) {
            app->drag = ON_TREE_BAR;
            app->tree_dragged = tree_vertical ? app->tree_bars.vertical : app->tree_bars.horizontal;
            double *offset = tree_vertical ? &app->tree_scroll : &app->tree_scroll_x;
            *offset = scrollbar_press(&app->tree_dragged, pointer->x, pointer->y, &app->tree_grab);
            app->tree_dirty = true;
            frame(app);
            return;
        }
        const bool editor_bar = editor_over_scrollbar(app->tab->ed, pointer->x, pointer->y);
        if (editor_bar || (app->panel_shown && editor_over_scrollbar(app->panel, pointer->x, pointer->y))) {
            app->drag = editor_bar ? IN_EDITOR : IN_PANEL;
            app->bar_held = true;
        } else {
            app->bar_held = false;
            end_composition(app);
            app->drag = inside(at.tree, pointer->x, pointer->y) ? IN_TREE
                      : app->panel_shown && inside(at.panel, pointer->x, pointer->y) ? IN_PANEL
                      : inside(at.editor, pointer->x, pointer->y) ? IN_EDITOR : IN_NOTHING;
            app->panel_active = app->drag == IN_PANEL;
            if (app->drag == IN_TREE) {
                press_tree_row(app, pointer->y, pointer->modifiers);
                return;
            }
        }
    }
    if (app->drag == ON_TAB) {
        drag_tab(app, pointer, at.tabs);
        return;
    }
    if (app->drag == ON_TREE_ITEM) {
        drag_tree_item(app, pointer, at);
        return;
    }
    if (app->drag == ON_TREE_BAR) {
        if (pointer->kind == WH_POINTER_DRAG && app->tree_grab >= 0) {
            double *offset = app->tree_dragged.vertical ? &app->tree_scroll : &app->tree_scroll_x;
            *offset = scrollbar_drag(&app->tree_dragged, pointer->x, pointer->y, app->tree_grab);
            app->tree_dirty = true;
            frame(app);
        }
        return;
    }
    if (app->drag == ON_TREE_EDGE || app->drag == ON_PANEL_EDGE) {
        drag_edge(app, pointer);
        return;
    }
    if (app->drag == IN_EDITOR) {
        editor_pointer(app->tab->ed, pointer);
        if (app->bar_held) ime_context_notify_layout_changed(app->ime);
        else ime_context_notify_text_changed(app->ime);
        /* A Command click that did not drag goes to the definition. */
        const ime_selection selected = editor_document(app->tab->ed)->selection;
        if (pointer->kind == WH_POINTER_UP && !app->bar_held && pointer->button == WH_BUTTON_PRIMARY &&
            (pointer->modifiers & WH_MOD_SUPER) && selected.anchor == selected.cursor) {
            go_to_definition(app);
            return;
        }
    } else if (app->drag == IN_PANEL) {
        editor_pointer(app->panel, pointer);
        if (pointer->kind == WH_POINTER_UP && !app->bar_held && pointer->button == WH_BUTTON_PRIMARY &&
            !(pointer->modifiers & WH_MOD_ALT)) follow_location(app);
    }
    frame(app);
}

void on_scroll(void *context, const wh_scroll *scroll)
{
    app_state *app = context;
    const layout at = arrange(app);
    if (completion_open(app->suggest)) {
        if (inside(app->popup, scroll->x, scroll->y)) {
            if (scroll->delta_y) completion_move(app->suggest, scroll->delta_y > 0 ? -1 : 1);
            frame(app);
            return;
        }
        dismiss(app);
    }
    if (inside(at.tabs, scroll->x, scroll->y)) {
        const double delta = scroll->delta_x ? scroll->delta_x : scroll->delta_y;
        tabs_scroll(app->tabs, -delta * (scroll->precise ? 1 : 40));
    } else if (inside(at.tree, scroll->x, scroll->y)) {
        const double step = scroll->precise ? 1 : rows_height(app->list_painter);
        app->tree_scroll -= scroll->delta_y * step;
        app->tree_scroll_x -= scroll->delta_x * step;
        app->tree_dirty = true;
    } else {
        const bool panel = app->panel_shown && inside(at.panel, scroll->x, scroll->y);
        editor_scroll(panel ? app->panel : app->tab->ed, scroll);
        ime_context_notify_layout_changed(app->ime);
    }
    frame(app);
}

void on_focus(void *context, bool focused)
{
    app_state *app = context;
    if (!app->ime) return;
    app->focused = focused;
#ifdef IDE_GAME_PREVIEW
    if (!focused && app->preview_focus) preview_focus(app, false);
#endif
    keys_focus(app, focused);
    if (focused) ime_context_focus(app->ime);
    else {
        end_composition(app);
        dismiss(app);
        ime_context_blur(app->ime);
    }
    editor_set_focused(app->tab->ed, focused && !app->tree_focus);
    hold_caret(app, true); /* Starts blinking, or stops it. */
    frame(app);
    if (!focused) keep_now(app, false);
}
