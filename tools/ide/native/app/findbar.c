#include "findbar.h"

#include <stdlib.h>
#include <string.h>

#include <libcocoa/entry.h>
#include <libcocoa/input_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/views.h>

static const double ROW = 30, PADDING = 8, GAP = 6, FIELD_HEIGHT = 22, BUTTON_HEIGHT = 24,
                    STEP_WIDTH = 34, STATUS_WIDTH = 84, CASE_WIDTH = 96, CLOSE_WIDTH = 34,
                    REPLACE_WIDTH = 64, ALL_WIDTH = 96, MIN_FIELD = 80, MAX_FIELD = 320;

struct findbar {
    findbar_actions actions;
    void *context;
    libcocoa_ref view, query, previous, next, status, match_case, close;
    libcocoa_ref replacement, replace, replace_all;
    bool shown, replacing;
    double x, y, width;
    char status_text[64];
};

static void previous_pressed(void *context)
{
    findbar *bar = context;
    bar->actions.step(bar->context, true);
}

static void next_pressed(void *context)
{
    findbar *bar = context;
    bar->actions.step(bar->context, false);
}

static void replace_pressed(void *context)
{
    findbar *bar = context;
    bar->actions.replace(bar->context);
}

static void all_pressed(void *context)
{
    findbar *bar = context;
    bar->actions.replace_all(bar->context);
}

static void close_pressed(void *context)
{
    findbar *bar = context;
    bar->actions.close(bar->context);
}

static void changed(void *context)
{
    findbar *bar = context;
    bar->actions.changed(bar->context);
}

static bool field_command(findbar *bar, bool in_query, const char *selector, unsigned modifiers)
{
    if (!strcmp(selector, "cancelOperation:")) {
        bar->actions.close(bar->context);
    } else if (!strncmp(selector, "insertNewline", 13)) {
        if (in_query) bar->actions.step(bar->context, (modifiers & LIBCOCOA_MODIFIER_SHIFT) != 0);
        else bar->actions.replace(bar->context);
    } else if (!strcmp(selector, "insertTab:") || !strcmp(selector, "insertBacktab:")) {
        /* Tab goes between the two fields. */
        libcocoa_entry_select_all(in_query && bar->replacing ? bar->replacement : bar->query);
    } else {
        return false;
    }
    return true;
}

static bool query_command(void *context, const char *selector, unsigned modifiers)
{
    return field_command(context, true, selector, modifiers);
}

static bool replacement_command(void *context, const char *selector, unsigned modifiers)
{
    return field_command(context, false, selector, modifiers);
}

findbar *findbar_create(libcocoa_ref parent, const findbar_actions *actions, void *context)
{
    findbar *bar = calloc(1, sizeof(*bar));
    if (!bar) return NULL;
    bar->actions = *actions;
    bar->context = context;
    bar->view = libcocoa_view_create(0, 0, 0, 0);
    bar->query = libcocoa_control_entry("検索", 0);
    bar->previous = libcocoa_control_button("‹", previous_pressed, bar);
    bar->next = libcocoa_control_button("›", next_pressed, bar);
    bar->status = libcocoa_control_label("");
    bar->match_case = libcocoa_control_checkbox("大小を区別", false, changed, bar);
    bar->close = libcocoa_control_button("×", close_pressed, bar);
    bar->replacement = libcocoa_control_entry("置換後の文字列", 0);
    bar->replace = libcocoa_control_button("置換", replace_pressed, bar);
    bar->replace_all = libcocoa_control_button("すべて置換", all_pressed, bar);
    const libcocoa_ref children[] = {bar->query, bar->previous, bar->next, bar->status, bar->match_case,
                                     bar->close, bar->replacement, bar->replace, bar->replace_all};
    bool made = bar->view != NULL;
    for (size_t i = 0; made && i < sizeof(children) / sizeof(children[0]); ++i) {
        made = children[i] != NULL;
        if (made) libcocoa_view_attach(children[i], bar->view);
    }
    if (!made || !libcocoa_entry_set_change_callback(bar->query, changed, bar) ||
        !libcocoa_entry_set_command_callback(bar->query, query_command, bar) ||
        !libcocoa_entry_set_command_callback(bar->replacement, replacement_command, bar)) {
        findbar_destroy(bar);
        return NULL;
    }
    libcocoa_view_set_accessibility_label(bar->query, "検索する文字列");
    libcocoa_view_set_accessibility_label(bar->replacement, "置換後の文字列");
    libcocoa_view_set_accessibility_label(bar->previous, "前を検索");
    libcocoa_view_set_accessibility_label(bar->next, "次を検索");
    libcocoa_view_set_accessibility_label(bar->close, "検索を閉じる");
    libcocoa_view_set_hidden(bar->view, true);
    libcocoa_view_attach(bar->view, parent);
    return bar;
}

void findbar_destroy(findbar *bar)
{
    if (!bar) return;
    if (bar->query) {
        libcocoa_entry_set_change_callback(bar->query, NULL, NULL);
        libcocoa_entry_set_command_callback(bar->query, NULL, NULL);
    }
    if (bar->replacement) libcocoa_entry_set_command_callback(bar->replacement, NULL, NULL);
    if (bar->view) libcocoa_view_detach(bar->view);
    const libcocoa_ref owned[] = {bar->query, bar->previous, bar->next, bar->status, bar->match_case,
                                  bar->close, bar->replacement, bar->replace, bar->replace_all, bar->view};
    for (size_t i = 0; i < sizeof(owned) / sizeof(owned[0]); ++i) {
        if (owned[i]) libcocoa_release(owned[i]);
    }
    free(bar);
}

double findbar_height(const findbar *bar)
{
    return !bar || !bar->shown ? 0 : (bar->replacing ? 2 : 1) * ROW + PADDING;
}

bool findbar_shown(const findbar *bar) { return bar && bar->shown; }

static void lay_out(findbar *bar)
{
    const double fixed = 2 * PADDING + 5 * GAP + 2 * STEP_WIDTH + STATUS_WIDTH + CASE_WIDTH + CLOSE_WIDTH;
    double field = bar->width - fixed;
    if (field > MAX_FIELD) field = MAX_FIELD;
    if (field < MIN_FIELD) field = MIN_FIELD;
    libcocoa_view_place(bar->view, bar->x, bar->y, bar->width, findbar_height(bar));
    const double top = PADDING / 2, text = top + (ROW - FIELD_HEIGHT) / 2, button = top + (ROW - BUTTON_HEIGHT) / 2;
    double x = PADDING;
    libcocoa_view_place(bar->query, x, text, field, FIELD_HEIGHT);
    x += field + GAP;
    libcocoa_view_place(bar->previous, x, button, STEP_WIDTH, BUTTON_HEIGHT);
    x += STEP_WIDTH;
    libcocoa_view_place(bar->next, x, button, STEP_WIDTH, BUTTON_HEIGHT);
    x += STEP_WIDTH + GAP;
    libcocoa_view_place(bar->status, x, text + 3, STATUS_WIDTH, FIELD_HEIGHT - 4);
    x += STATUS_WIDTH + GAP;
    libcocoa_view_place(bar->match_case, x, button, CASE_WIDTH, BUTTON_HEIGHT);
    x += CASE_WIDTH + GAP;
    libcocoa_view_place(bar->close, x, button, CLOSE_WIDTH, BUTTON_HEIGHT);
    x = PADDING;
    libcocoa_view_place(bar->replacement, x, text + ROW, field, FIELD_HEIGHT);
    x += field + GAP;
    libcocoa_view_place(bar->replace, x, button + ROW, REPLACE_WIDTH, BUTTON_HEIGHT);
    x += REPLACE_WIDTH + GAP;
    libcocoa_view_place(bar->replace_all, x, button + ROW, ALL_WIDTH, BUTTON_HEIGHT);
}

void findbar_place(findbar *bar, double x, double y, double width)
{
    if (!findbar_shown(bar) || (x == bar->x && y == bar->y && width == bar->width)) return;
    bar->x = x;
    bar->y = y;
    bar->width = width;
    lay_out(bar);
}

void findbar_show(findbar *bar, bool replacing)
{
    bar->shown = true;
    bar->replacing = replacing;
    libcocoa_view_set_hidden(bar->replacement, !replacing);
    libcocoa_view_set_hidden(bar->replace, !replacing);
    libcocoa_view_set_hidden(bar->replace_all, !replacing);
    libcocoa_view_set_hidden(bar->view, false);
    if (bar->width > 0) lay_out(bar);
    libcocoa_entry_select_all(bar->query);
}

void findbar_hide(findbar *bar)
{
    bar->shown = false;
    libcocoa_view_set_hidden(bar->view, true);
}

void findbar_set_query(findbar *bar, const char *query) { libcocoa_entry_set_text(bar->query, query); }

static char *copy_text(libcocoa_ref field)
{
    libcocoa_ref text = libcocoa_entry_copy_text(field);
    const char *bytes = text ? libcocoa_string_utf8(text) : NULL;
    char *copy = strdup(bytes ? bytes : "");
    if (text) libcocoa_release(text);
    return copy;
}

char *findbar_copy_query(const findbar *bar) { return copy_text(bar->query); }
char *findbar_copy_replacement(const findbar *bar) { return copy_text(bar->replacement); }
bool findbar_match_case(const findbar *bar) { return libcocoa_checkbox_checked(bar->match_case); }

void findbar_set_status(findbar *bar, const char *status)
{
    if (!strncmp(status, bar->status_text, sizeof(bar->status_text) - 1)) return;
    strncpy(bar->status_text, status, sizeof(bar->status_text) - 1);
    libcocoa_control_text(bar->status, bar->status_text);
}
