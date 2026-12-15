#include "app_state.h"
#include "app_services.h"

/* The search bar and the commands that search and replace in the document. */

/* The query as typed becomes the one searched for. */
static void take_query(app_state *app)
{
    char *query = findbar_copy_query(app->bar);
    if (!query) return;
    search_set(app->find, query, findbar_match_case(app->bar));
    free(query);
    app->find_message[0] = '\0';
    if (findbar_shown(app->bar)) {
        size_t length;
        unsigned flags;
        const char *needle = search_query(app->find, &length, &flags);
        editor_set_search(app->tab->ed, needle, length, flags);
    }
}

/* Shows where a search or replacement left the selection. */
static void found(app_state *app)
{
    app->panel_active = false;
    edited(app);
}

/* Searching goes on from the selection as the query is typed. */
void find_changed(void *context)
{
    app_state *app = context;
    end_composition(app);
    take_query(app);
    const document *doc = editor_document(app->tab->ed);
    const uint64_t anchor = doc->selection.anchor, cursor = doc->selection.cursor;
    search_from(app->find, app->tab->ed, (size_t)(anchor < cursor ? anchor : cursor));
    found(app);
}

void find_close(void *context)
{
    app_state *app = context;
    if (!findbar_shown(app->bar)) return;
    findbar_hide(app->bar);
    editor_set_search(app->tab->ed, NULL, 0, 0);
    wh_input_take_focus(app->input);
    relayout(app);
}

/* The selected part of one line, which the caller frees, or NULL. */
char *selected_phrase(app_state *app)
{
    char *text = editor_copy_selection(app->tab->ed);
    if (text && !strchr(text, '\n')) return text;
    free(text);
    return NULL;
}

void find_open(app_state *app, bool replacing)
{
    end_composition(app);
    dismiss(app);
    char *selected = selected_phrase(app);
    if (selected) findbar_set_query(app->bar, selected);
    free(selected);
    findbar_show(app->bar, replacing);
    take_query(app);
    relayout(app);
}

void find_step(void *context, bool backward)
{
    app_state *app = context;
    end_composition(app);
    size_t length;
    unsigned flags;
    search_query(app->find, &length, &flags);
    if (!length) {
        find_open(app, false);
        return;
    }
    dismiss(app);
    app->find_message[0] = '\0';
    search_step(app->find, app->tab->ed, backward);
    found(app);
}

void find_replace(void *context)
{
    app_state *app = context;
    end_composition(app);
    take_query(app);
    char *replacement = findbar_copy_replacement(app->bar);
    if (replacement) search_replace(app->find, app->tab->ed, replacement);
    free(replacement);
    found(app);
}

void find_replace_all(void *context)
{
    app_state *app = context;
    end_composition(app);
    take_query(app);
    char *replacement = findbar_copy_replacement(app->bar);
    if (!replacement) return;
    const size_t count = search_replace_all(app->find, app->tab->ed, replacement);
    free(replacement);
    snprintf(app->find_message, sizeof(app->find_message), "%zu 件置換", count);
    app->find_message_revision = editor_document(app->tab->ed)->revision;
    /* Back to the text, where undo takes the whole replacement back. */
    if (count) wh_input_take_focus(app->input);
    found(app);
}

void menu_find(void *context)
{
    tree_focus_set(context, false);
    find_open(context, false);
}

void menu_replace(void *context)
{
    tree_focus_set(context, false);
    find_open(context, true);
}

void menu_find_next(void *context) { find_step(context, false); }

void menu_find_previous(void *context) { find_step(context, true); }

void menu_use_selection(void *context)
{
    app_state *app = context;
    end_composition(app);
    char *selected = selected_phrase(app);
    if (!selected) return;
    findbar_set_query(app->bar, selected);
    free(selected);
    take_query(app);
    frame(app);
}

/* The input box's rows and status line, under its field. */
/* The count beside the query, and the bar's background. */
void paint_find(app_state *app, uisurface_rect area)
{
    if (area.height <= 0) return;
    findbar_place(app->bar, area.x, area.y, area.width);
    const uint64_t generation = uisurface_get_metrics(app->surface).generation;
    if (app->bar_painted != generation) {
        rows_paint(app->list_painter, app->surface, area, 0, NULL, 0, app->theme->status);
        const uisurface_rect line = {area.x, area.y + area.height - 1, area.width, 1};
        rows_paint(app->list_painter, app->surface, line, 0, NULL, 0, app->theme->separator);
        app->bar_painted = generation;
    }
    const document *doc = editor_document(app->tab->ed);
    if (doc->composing) return;
    size_t length;
    unsigned flags;
    search_query(app->find, &length, &flags);
    const search_status status = search_count(app->find, doc);
    char text[48] = "";
    if (app->find_message[0] && app->find_message_revision == doc->revision) {
        snprintf(text, sizeof(text), "%s", app->find_message);
    } else if (!status.counted) {
        app->find_message[0] = '\0';
    } else if (!status.count) {
        snprintf(text, sizeof(text), "なし");
    } else if (status.current) {
        snprintf(text, sizeof(text), "%zu / %zu%s", status.current, status.count, status.capped ? "+" : "");
    } else {
        snprintf(text, sizeof(text), "%zu%s 件", status.count, status.capped ? "+" : "");
    }
    findbar_set_status(app->bar, text);
}
