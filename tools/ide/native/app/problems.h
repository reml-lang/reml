#ifndef IDE_PROBLEMS_H
#define IDE_PROBLEMS_H

#include "document.h"
#include "editor.h"
#include "lsp.h"

/* The problems of the open document, from two sources: the language server,
 * which follows typing, and `reml check`, which finds type errors in the saved
 * file. */

typedef struct problems problems;

problems *problems_create(void);
void problems_destroy(problems *list);
/* The colours of the underlines. */
void problems_set_colors(problems *list, uint32_t error, uint32_t warning);
void problems_clear(problems *list);
void problems_set_server(problems *list, const lsp_diagnostic *found, size_t count, const document *doc);
/* Reads the human readable output of `reml check`, keeping what points into
 * the given file. */
void problems_set_check(problems *list, const char *output, const char *path, const document *doc);
/* Drops what the check found, once the text has changed. */
void problems_clear_check(problems *list);

size_t problems_count(const problems *list, bool errors); /* Errors or warnings. */
/* The first message on a line, or NULL. */
const char *problems_on_line(const problems *list, size_t line);
/* The line of the next problem after one, wrapping around. False without any. */
bool problems_next(const problems *list, size_t after, size_t *line, size_t *start);
/* Underlines for the editor, owned by the list until it changes. */
const editor_mark *problems_marks(problems *list, size_t *count);

#endif
