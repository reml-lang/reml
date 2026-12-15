#ifndef IDE_SEARCH_H
#define IDE_SEARCH_H

#include "editor.h"

/* A query, its matches in a document and the replacing of them. It has no
 * window dependency. Matches do not overlap, and a query is part of one line. */

typedef struct search search;

search *search_create(void);
void search_destroy(search *find);
/* Copies the query up to its first line break. */
void search_set(search *find, const char *query, bool match_case);
/* The query and the tb_find flags. */
const char *search_query(const search *find, size_t *length, unsigned *flags);

typedef struct {
    bool counted;   /* False without a query, or in a very large document. */
    bool capped;    /* There are more matches than were counted. */
    size_t count;
    size_t current; /* Which match is selected, from 1, or 0. */
} search_status;
/* Counts anew next time, once another document is searched. */
void search_forget(search *find);
/* Counts again only after the text or the query changed. */
search_status search_count(search *find, const document *doc);

/* Selects the match starting at or after the offset, going round to the start.
 * False when there is none. */
bool search_from(search *find, editor *ed, size_t offset);
/* Selects the match after the selection, or before it, going round. */
bool search_step(search *find, editor *ed, bool backward);
/* Replaces the selection if it is a match, then selects the next one. Returns
 * whether text was replaced. The replacement stops at a line break. */
bool search_replace(search *find, editor *ed, const char *replacement);
/* Replaces every match as one undo step. Returns how many. */
size_t search_replace_all(search *find, editor *ed, const char *replacement);

#endif
