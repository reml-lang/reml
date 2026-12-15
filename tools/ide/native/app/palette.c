#include "palette.h"

#include <stdlib.h>
#include <string.h>

#include <libcocoa/entry.h>
#include <libcocoa/interface.h>
#include <libcocoa/views.h>

enum { MAX_ROWS = 10 };
static const double PADDING = 8, FIELD_HEIGHT = 24, MAX_WIDTH = 720, MIN_WIDTH = 280;

struct palette {
    palette_actions actions;
    void *context;
    libcocoa_ref view, back, field;
    bool shown;
    char **rows;
    size_t count, selected, first;
    char status[160];
    double row_height;
    double x, y, width;      /* The part of the window it is centred in. */
    double left, top, span;  /* Where it ended up. */
};

static double head_height(void) { return PADDING + FIELD_HEIGHT + PADDING / 2; }

static void lay_out(palette *box)
{
    double width = box->width - 2 * PADDING;
    if (width > MAX_WIDTH) width = MAX_WIDTH;
    if (width < MIN_WIDTH) width = MIN_WIDTH;
    box->span = width;
    box->left = box->x + (box->width - width) / 2;
    box->top = box->y + PADDING;
    libcocoa_view_place(box->view, box->left, box->top, width, head_height());
    libcocoa_view_place(box->back, 0, 0, width, head_height());
    libcocoa_view_place(box->field, PADDING, PADDING, width - 2 * PADDING, FIELD_HEIGHT);
}

static void forget_rows(palette *box)
{
    for (size_t i = 0; i < box->count; ++i) free(box->rows[i]);
    free(box->rows);
    box->rows = NULL;
    box->count = box->selected = box->first = 0;
}

size_t palette_visible(const palette *box) { return box->count < MAX_ROWS ? box->count : MAX_ROWS; }

void palette_select(palette *box, size_t row)
{
    if (!box->count) return;
    if (row >= box->count) row = box->count - 1;
    box->selected = row;
    const size_t shown = palette_visible(box);
    if (row < box->first) box->first = row;
    if (row >= box->first + shown) box->first = row + 1 - shown;
    box->actions.moved(box->context);
}

static bool field_command(void *context, const char *selector, unsigned modifiers)
{
    palette *box = context;
    (void)modifiers;
    if (!strcmp(selector, "cancelOperation:")) {
        box->actions.close(box->context);
    } else if (!strcmp(selector, "moveUp:")) {
        palette_select(box, box->selected ? box->selected - 1 : 0);
    } else if (!strcmp(selector, "moveDown:")) {
        palette_select(box, box->selected + 1);
    } else if (!strcmp(selector, "movePageUp:") || !strcmp(selector, "pageUp:")) {
        palette_select(box, box->selected > MAX_ROWS ? box->selected - MAX_ROWS : 0);
    } else if (!strcmp(selector, "movePageDown:") || !strcmp(selector, "pageDown:")) {
        palette_select(box, box->selected + MAX_ROWS);
    } else if (!strncmp(selector, "insertNewline", 13)) {
        box->actions.accept(box->context, box->count ? (ptrdiff_t)box->selected : -1);
    } else {
        return false;
    }
    return true;
}

static void changed(void *context)
{
    palette *box = context;
    box->actions.changed(box->context);
}

palette *palette_create(libcocoa_ref parent, const palette_actions *actions, void *context)
{
    palette *box = calloc(1, sizeof(*box));
    if (!box) return NULL;
    box->actions = *actions;
    box->context = context;
    box->row_height = 20;
    box->view = libcocoa_view_create(0, 0, 0, 0);
    box->back = libcocoa_control_label("");
    box->field = libcocoa_control_entry("", 0);
    const libcocoa_ref children[] = {box->back, box->field};
    bool made = box->view != NULL;
    for (size_t i = 0; made && i < sizeof(children) / sizeof(children[0]); ++i) {
        made = children[i] != NULL;
        if (made) libcocoa_view_attach(children[i], box->view);
    }
    if (!made || !libcocoa_entry_set_change_callback(box->field, changed, box) ||
        !libcocoa_entry_set_command_callback(box->field, field_command, box)) {
        palette_destroy(box);
        return NULL;
    }
    libcocoa_view_set_accessibility_label(box->field, "入力");
    libcocoa_view_set_hidden(box->view, true);
    libcocoa_view_attach(box->view, parent);
    return box;
}

void palette_destroy(palette *box)
{
    if (!box) return;
    if (box->field) {
        libcocoa_entry_set_change_callback(box->field, NULL, NULL);
        libcocoa_entry_set_command_callback(box->field, NULL, NULL);
    }
    if (box->view) libcocoa_view_detach(box->view);
    const libcocoa_ref owned[] = {box->back, box->field, box->view};
    for (size_t i = 0; i < sizeof(owned) / sizeof(owned[0]); ++i) {
        if (owned[i]) libcocoa_release(owned[i]);
    }
    forget_rows(box);
    free(box);
}

void palette_set_background(palette *box, uint32_t argb)
{
    const libcocoa_rgba color = {((argb >> 16) & 255) / 255.0, ((argb >> 8) & 255) / 255.0, (argb & 255) / 255.0,
                                 ((argb >> 24) & 255) / 255.0};
    libcocoa_label_set_background_color(box->back, &color);
}

void palette_set_row_height(palette *box, double height) { if (box && height > 0) box->row_height = height; }

bool palette_shown(const palette *box) { return box && box->shown; }

void palette_show(palette *box, const char *placeholder)
{
    box->shown = true;
    libcocoa_entry_set_text(box->field, "");
    libcocoa_entry_set_placeholder(box->field, placeholder);
    forget_rows(box);
    box->status[0] = '\0';
    libcocoa_view_set_hidden(box->view, false);
    if (box->width > 0) lay_out(box);
    libcocoa_entry_select_all(box->field);
}

void palette_hide(palette *box)
{
    box->shown = false;
    forget_rows(box);
    libcocoa_view_set_hidden(box->view, true);
}

void palette_place(palette *box, double x, double y, double width)
{
    if (!box || (x == box->x && y == box->y && width == box->width)) return;
    box->x = x;
    box->y = y;
    box->width = width;
    if (box->shown) lay_out(box);
}

char *palette_copy_text(const palette *box)
{
    libcocoa_ref text = libcocoa_entry_copy_text(box->field);
    const char *bytes = text ? libcocoa_string_utf8(text) : NULL;
    char *copy = strdup(bytes ? bytes : "");
    if (text) libcocoa_release(text);
    return copy;
}

void palette_set_text(palette *box, const char *text) { libcocoa_entry_set_text(box->field, text); }

void palette_set_rows(palette *box, const char *const *rows, size_t count, const char *status)
{
    /* The caller may pass the rows it got from this palette, so copy before freeing. */
    char **copy = count ? calloc(count, sizeof(*copy)) : NULL;
    size_t made = 0;
    for (; copy && made < count; ++made) {
        copy[made] = strdup(rows[made]);
        if (!copy[made]) break;
    }
    forget_rows(box);
    box->rows = copy;
    box->count = made;
    strncpy(box->status, status, sizeof(box->status) - 1);
    box->status[sizeof(box->status) - 1] = '\0';
    box->actions.moved(box->context);
}

ptrdiff_t palette_selected(const palette *box) { return box->count ? (ptrdiff_t)box->selected : -1; }

palette_rect palette_list_area(const palette *box)
{
    if (!box || !box->shown || box->span <= 0) return (palette_rect){0};
    const double lines = (double)palette_visible(box) + (box->status[0] ? 1 : 0);
    return (palette_rect){box->left, box->top + head_height(), box->span, lines * box->row_height};
}

size_t palette_first(const palette *box) { return box->first; }

const char *palette_row(const palette *box, size_t index) { return index < box->count ? box->rows[index] : NULL; }

const char *palette_status(const palette *box) { return box->status; }

ptrdiff_t palette_row_at(const palette *box, double x, double y)
{
    const palette_rect area = palette_list_area(box);
    if (area.height <= 0 || x < area.x || x >= area.x + area.width || y < area.y) return -1;
    const size_t line = (size_t)((y - area.y) / box->row_height);
    return line < palette_visible(box) ? (ptrdiff_t)(box->first + line) : -1;
}
