#ifndef IDE_EDITOR_H
#define IDE_EDITOR_H

#include <draw/draw.h>
#include <ime/ime.h>
#include <uisurface/uisurface.h>
#include <windowhost/input.h>

#include "document.h"

#include <textlayout/textlayout.h>

/* Document, layout and painting for one editor filling a surface. It has no
 * window dependency, so tests drive it headlessly. */

typedef struct editor editor;

/* Fills sorted, non-overlapping colour spans for one line, in line bytes. */
typedef size_t (*editor_highlighter)(void *context, size_t line_start, const char *text, size_t length,
                                     dr_span *spans, size_t capacity);

/* The text is copied and must be valid UTF-8 with '\n' line breaks. */
editor *editor_create(const char *text, size_t length);
void editor_destroy(editor *ed);
const document *editor_document(const editor *ed);
/* The first visible offset changed since the previous call, or SIZE_MAX. */
size_t editor_take_change(editor *ed);
/* Replaces the whole document and drops its history. */
bool editor_load(editor *ed, const char *text, size_t length);

/* Fonts and colours. The initial ones are the system's fixed pitch font at 15
 * and a dark scheme. */
typedef struct {
    tl_style font;
    uint32_t background, foreground, selection, caret;
    uint32_t numbers; /* Line numbers other than the caret's. */
    uint32_t found;   /* Behind the matches of editor_set_search. */
} editor_style;
/* Reshapes the text, keeping the top line in view, and paints everything on the
 * next render. The family name is only read during the call. */
bool editor_set_style(editor *ed, const editor_style *style);

/* The part of the surface this editor occupies. A width or height of zero
 * reaches the edge. Pointer positions stay surface coordinates. */
void editor_set_frame(editor *ed, double left, double top, double width, double height);
/* Underlines part of a line, in line bytes. An empty part marks one column. */
typedef struct { size_t line, start, end; uint32_t color; } editor_mark;
/* Replaces all marks with a copy of these. */
void editor_set_marks(editor *ed, const editor_mark *marks, size_t count);
/* Paints everything on the next render, after something drew over it. */
void editor_invalidate(editor *ed);
/* Where the caret is on the surface. False before the first render. */
bool editor_caret_rect(editor *ed, double *x, double *y, double *height);

/* A replacement in document offsets. */
typedef struct { size_t start, end; const char *text; size_t length; } editor_change;
/* Applies edits that do not overlap as one undo step, leaving the caret after
 * the first one. */
bool editor_apply(editor *ed, const editor_change *changes, size_t count);
/* Changes the document into this text as one undo step, keeping the caret by
 * its surroundings and leaving the view where it is. */
bool editor_replace_text(editor *ed, const char *text, size_t length);
/* The same, for a text that differs mainly in its spaces and line breaks: only
 * those are changed, so that every caret and selection stays with its words. */
bool editor_reformat(editor *ed, const char *text, size_t length);
/* A read-only editor can be scrolled, selected and appended to. */
void editor_set_read_only(editor *ed, uint32_t background);
void editor_set_highlighter(editor *ed, editor_highlighter highlighter, void *context);
/* Adds text at the end without history, following if the caret was there. */
void editor_append(editor *ed, const char *text, size_t length);
/* Moves to a one based line and column of code points, and shows it. */
void editor_go_to(editor *ed, size_t line, size_t column);
/* Selects [start, end) in document offsets and shows it. */
void editor_select(editor *ed, size_t start, size_t end);
/* Highlights the matches of a copy of this on the shown lines. The flags are
 * tb_find's, and a length of zero removes the highlights. */
void editor_set_search(editor *ed, const char *needle, size_t length, unsigned flags);
/* A terminated copy of the line holding the caret, which the caller frees. */
char *editor_copy_line(const editor *ed);

/* The IME client for this editor. The callback runs after each IME edit. */
ime_client editor_ime_client(editor *ed);
void editor_on_ime_edit(editor *ed, void (*callback)(void *context), void *context);

/* Editing calls do nothing while composing, so end the composition first. */
bool editor_command(editor *ed, wh_command command, bool extend);
/* How many lines the editor shows, at least one. */
size_t editor_page_lines(const editor *ed);
void editor_insert(editor *ed, const char *text, size_t length);
/* Inserts text from elsewhere, converting its line breaks to '\n'. */
void editor_paste(editor *ed, const char *text);
/* A terminated copy that the caller frees, or NULL without a selection. Several
 * selections are joined with line breaks. */
char *editor_copy_selection(const editor *ed);
/* Removes what is selected, for cutting. */
void editor_delete_selection(editor *ed);
/* Whether there is more than one caret. Editing commands, text and pasting
 * apply to all of them, and WH_COMMAND_CANCEL keeps only the primary one. Any
 * other change to the document does the same. */
bool editor_multiple(const editor *ed);
/* The spaces, 1 to 8, that Tab and indenting put in and outdenting takes out.
 * Four at first. */
void editor_set_indent(editor *ed, int spaces);
/* Whether a line break indents by the brackets around it (the default), or only
 * keeps the indentation of the line it breaks. */
void editor_set_auto_indent(editor *ed, bool on);
/* Changes the lines the selections touch, as one undo step. Moving and copying
 * take the block from the first to the last of those lines. */
typedef enum {
    EDITOR_INDENT, EDITOR_OUTDENT, EDITOR_COMMENT, /* With "//". */
    EDITOR_MOVE_UP, EDITOR_MOVE_DOWN, EDITOR_COPY_UP, EDITOR_COPY_DOWN
} editor_line_action;
void editor_lines(editor *ed, editor_line_action action);
/* Selects the word at the caret, or with a selection adds a caret selecting the
 * next place with the same text. A selection made this way matches whole words
 * only. */
void editor_add_occurrence(editor *ed);

/* Brackets next to the caret are boxed together with their partners. quoted
 * tells which offsets are in strings or comments, whose brackets do not count. */
void editor_set_quoted(editor *ed, bool (*quoted)(void *context, size_t offset), void *context);
/* The offsets of the boxed pair. False without one. */
bool editor_bracket_pair(editor *ed, size_t *first, size_t *second);

bool editor_undo(editor *ed);
bool editor_redo(editor *ed);

/* The selection and scroll position, for keeping them between starts. Setting
 * clips offsets to the text and to whole characters. */
typedef struct { size_t anchor, cursor; double scroll, scroll_x; } editor_view;
editor_view editor_get_view(const editor *ed);
void editor_set_view(editor *ed, editor_view view);

bool editor_modified(const editor *ed);
void editor_mark_saved(editor *ed);
/* The text is no longer what is on disk, whatever was edited. */
void editor_mark_unsaved(editor *ed);
/* A terminated copy of the committed text that the caller frees. */
char *editor_copy_text(const editor *ed, size_t *length);

/* Dragging with the middle button, or with the Alt modifier, selects a
 * rectangle with a caret on each line. Two clicks select a word and three a
 * line, and dragging then extends by those. */
void editor_pointer(editor *ed, const wh_pointer *pointer);
void editor_scroll(editor *ed, const wh_scroll *scroll);
void editor_set_focused(editor *ed, bool focused);
/* Hides or shows the caret of a focused editor, for blinking. */
void editor_set_caret_visible(editor *ed, bool visible);
/* The caret as a bar, or as a block or underline over the character it is on. */
typedef enum { EDITOR_CARET_BAR, EDITOR_CARET_BLOCK, EDITOR_CARET_UNDERLINE } editor_caret_shape;
void editor_set_caret_shape(editor *ed, editor_caret_shape shape);
/* Edits until the hold ends undo as one step. Undo and redo end it. */
void editor_hold_undo(editor *ed, bool on);
/* Moves the selection, keeping the scroll position but showing the caret. */
void editor_set_selection(editor *ed, size_t anchor, size_t cursor);
/* A column of line numbers left of the text. It is hidden at first. */
void editor_set_line_numbers(editor *ed, bool shown);
/* The width of that column as last rendered. */
double editor_gutter_width(const editor *ed);

/* The editor puts scroll bars inside its frame when the text does not fit, and
 * editor_pointer drags them. These report where they were last rendered; an
 * area is empty while its bar is not shown. */
bool editor_over_scrollbar(const editor *ed, double x, double y);
void editor_scrollbar_areas(const editor *ed, uisurface_rect *vertical, uisurface_rect *horizontal);

/* Repaints the rows that changed since the previous call into the surface.
 * Returns the number of rows painted. */
size_t editor_render(editor *ed, uisurface *surface);

#endif
