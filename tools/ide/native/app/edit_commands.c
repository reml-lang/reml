#include "app_state.h"
#include "app_services.h"

/* Commands that change the text of the document: comments, indenting, moving and copying lines, more occurrences, and the walk through the problems. */

bool copy_selection(editor *from)
{
    char *text = editor_copy_selection(from);
    if (text) libcocoa_pasteboard_write_text(libcocoa_pasteboard_general(), text);
    free(text);
    return text != NULL;
}

void menu_next_problem(void *context)
{
    app_state *app = context;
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

/* The editing commands of the menu, which the focused document takes. */
void change_lines(app_state *app, editor_line_action action)
{
    end_composition(app);
    dismiss(app);
    app->panel_active = false;
    editor_lines(app->tab->ed, action);
    edited(app);
}

void menu_comment(void *context) { change_lines(context, EDITOR_COMMENT); }

void menu_indent(void *context) { change_lines(context, EDITOR_INDENT); }

void menu_outdent(void *context) { change_lines(context, EDITOR_OUTDENT); }

void menu_move_up(void *context) { change_lines(context, EDITOR_MOVE_UP); }

void menu_move_down(void *context) { change_lines(context, EDITOR_MOVE_DOWN); }

void menu_copy_up(void *context) { change_lines(context, EDITOR_COPY_UP); }

void menu_copy_down(void *context) { change_lines(context, EDITOR_COPY_DOWN); }

bool can_comment(void *context) { return is_reml(context); }

void menu_add_occurrence(void *context)
{
    app_state *app = context;
    end_composition(app);
    dismiss(app);
    app->panel_active = false;
    editor_add_occurrence(app->tab->ed);
    edited(app);
}
