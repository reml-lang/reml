#ifndef IDE_COMPLETE_H
#define IDE_COMPLETE_H

#include "document.h"
#include "editor.h"
#include "lsp.h"

/* The candidates of one completion: names found in the open text, followed by
 * what the language server offers, narrowed as more is typed. */

typedef struct completion completion;

completion *completion_create(void);
void completion_destroy(completion *list);
void completion_close(completion *list);
bool completion_open(const completion *list);

/* Opens at the caret, collecting the names in the document. Returns false
 * while composing or with a selection. */
bool completion_begin(completion *list, const document *doc);
/* Adds the server's items, which are copied. */
void completion_add(completion *list, const lsp_item *items, size_t count);
/* Narrows to what is typed now. Closes when the caret has left the word, or
 * when nothing matches and no server answer is awaited. */
void completion_update(completion *list, const document *doc, bool awaiting);

size_t completion_count(const completion *list);   /* Matching ones. */
size_t completion_selected(const completion *list);
void completion_move(completion *list, int step);  /* Wraps around. */
void completion_select(completion *list, size_t index);
const char *completion_label(const completion *list, size_t index);
const char *completion_source(const completion *list, size_t index);
/* Puts the selected candidate into the editor and closes. */
bool completion_accept(completion *list, editor *ed);

#endif
