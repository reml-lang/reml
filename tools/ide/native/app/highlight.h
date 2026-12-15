#ifndef IDE_HIGHLIGHT_H
#define IDE_HIGHLIGHT_H

#include "editor.h"

/* Colours an editor's Reml source with the compiler's lexer. */

typedef struct highlight highlight;

/* Returns NULL when built without the lexer. */
highlight *highlight_create(editor *ed);
void highlight_destroy(highlight *state);
void highlight_set_enabled(highlight *state, bool enabled);
/* One colour for each kind of token, in the lexer's order: unused, keyword,
 * string, number, name of a type and comment. Copied. */
enum { HIGHLIGHT_COLORS = 6 };
void highlight_set_colors(highlight *state, const uint32_t colors[HIGHLIGHT_COLORS]);
/* Whether an offset of the visible text is in a string or a comment, for
 * editor_set_quoted. False while colouring is off. */
bool highlight_quoted(void *context, size_t offset);
/* An editor_highlighter taking a highlight as its context. */
size_t highlight_line(void *context, size_t line_start, const char *text, size_t length,
                      dr_span *spans, size_t capacity);

#endif
