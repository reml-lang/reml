#include "search.h"

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

enum {
    COUNT_LIMIT = 100000,            /* Matches remembered for the position. */
    TEXT_LIMIT = 16 * 1024 * 1024,   /* Larger documents are not counted. */
};

struct search {
    char *query;
    size_t length;
    unsigned flags;
    uint64_t serial;         /* Changes with the query. */
    size_t *matches;
    size_t count, capacity;
    bool capped;
    uint64_t counted_serial, counted_version;
};

search *search_create(void)
{
    search *find = calloc(1, sizeof(*find));
    if (find) find->serial = 1;
    return find;
}

void search_destroy(search *find)
{
    if (!find) return;
    free(find->query);
    free(find->matches);
    free(find);
}

static size_t line_length(const char *text) { return strcspn(text, "\r\n"); }

void search_set(search *find, const char *query, bool match_case)
{
    const size_t length = line_length(query);
    const unsigned flags = match_case ? 0 : TB_FIND_IGNORE_CASE;
    if (length == find->length && flags == find->flags && !memcmp(query, find->query ? find->query : "", length)) {
        return;
    }
    char *copy = malloc(length + 1);
    if (!copy) return;
    memcpy(copy, query, length);
    copy[length] = '\0';
    free(find->query);
    find->query = copy;
    find->length = length;
    find->flags = flags;
    ++find->serial;
}

const char *search_query(const search *find, size_t *length, unsigned *flags)
{
    *length = find->length;
    *flags = find->flags;
    return find->query ? find->query : "";
}

static bool next(const search *find, const document *doc, size_t from, size_t *start)
{
    return tb_find(doc->buffer, from, find->query, find->length, find->flags, start);
}

static bool remember(search *find, size_t start)
{
    if (find->count == find->capacity) {
        const size_t capacity = find->capacity ? find->capacity * 2 : 64;
        size_t *matches = realloc(find->matches, capacity * sizeof(*matches));
        if (!matches) return false;
        find->matches = matches;
        find->capacity = capacity;
    }
    find->matches[find->count++] = start;
    return true;
}

/* Collects up to the limit, reporting whether there were more. */
static bool collect(search *find, const document *doc, size_t limit)
{
    find->count = 0;
    find->counted_serial = 0; /* A partial list is not a count. */
    for (size_t at = 0, start; next(find, doc, at, &start); at = start + find->length) {
        if (find->count == limit || !remember(find, start)) return true;
    }
    return false;
}

void search_forget(search *find) { find->counted_serial = 0; }

search_status search_count(search *find, const document *doc)
{
    search_status status = {0};
    if (!find->length || doc_length(doc) > TEXT_LIMIT) return status;
    if (find->counted_serial != find->serial || find->counted_version != doc->text_version) {
        /* The buffer holds the committed text while composing. */
        find->capped = collect(find, doc, COUNT_LIMIT);
        find->counted_serial = find->serial;
        find->counted_version = doc->text_version;
    }
    status.counted = true;
    status.capped = find->capped;
    status.count = find->count;
    const size_t start = (size_t)doc->selection.anchor < (size_t)doc->selection.cursor
                             ? (size_t)doc->selection.anchor : (size_t)doc->selection.cursor;
    const size_t end = (size_t)(doc->selection.anchor + doc->selection.cursor) - start;
    if (end - start != find->length) return status;
    size_t low = 0, high = find->count;
    while (low < high) {
        const size_t middle = low + (high - low) / 2;
        if (find->matches[middle] < start) low = middle + 1;
        else high = middle;
    }
    if (low < find->count && find->matches[low] == start) status.current = low + 1;
    return status;
}

static size_t selection_start(const document *doc)
{
    return (size_t)(doc->selection.anchor < doc->selection.cursor ? doc->selection.anchor : doc->selection.cursor);
}

static size_t selection_end(const document *doc)
{
    return (size_t)(doc->selection.anchor < doc->selection.cursor ? doc->selection.cursor : doc->selection.anchor);
}

bool search_from(search *find, editor *ed, size_t offset)
{
    const document *doc = editor_document(ed);
    size_t start;
    if (!find->length || doc->composing) return false;
    if (!next(find, doc, offset, &start) && !next(find, doc, 0, &start)) return false;
    editor_select(ed, start, start + find->length);
    return true;
}

bool search_step(search *find, editor *ed, bool backward)
{
    const document *doc = editor_document(ed);
    if (!find->length || doc->composing) return false;
    if (!backward) return search_from(find, ed, selection_end(doc));
    size_t start;
    if (!tb_find_backward(doc->buffer, selection_start(doc), find->query, find->length, find->flags, &start) &&
        !tb_find_backward(doc->buffer, doc_length(doc), find->query, find->length, find->flags, &start)) {
        return false;
    }
    editor_select(ed, start, start + find->length);
    return true;
}

bool search_replace(search *find, editor *ed, const char *replacement)
{
    const document *doc = editor_document(ed);
    if (!find->length || doc->composing) return false;
    const size_t start = selection_start(doc);
    size_t match;
    const bool on_match = selection_end(doc) - start == find->length && next(find, doc, start, &match) &&
                          match == start;
    const editor_change change = {start, start + find->length, replacement, line_length(replacement)};
    const bool replaced = on_match && editor_apply(ed, &change, 1);
    search_from(find, ed, replaced ? start + change.length : selection_start(editor_document(ed)));
    return replaced;
}

size_t search_replace_all(search *find, editor *ed, const char *replacement)
{
    const document *doc = editor_document(ed);
    if (!find->length || doc->composing) return 0;
    if (collect(find, doc, SIZE_MAX) || !find->count) return 0; /* Only all of them. */
    editor_change *changes = malloc(find->count * sizeof(*changes));
    if (!changes) return 0;
    const size_t length = line_length(replacement), caret = selection_start(doc);
    size_t near = 0;
    while (near + 1 < find->count && find->matches[near] < caret) ++near;
    for (size_t i = 0; i < find->count; ++i) {
        changes[i] = (editor_change){find->matches[i], find->matches[i] + find->length, replacement, length};
    }
    /* The caret follows the first change, so put the nearest one there. */
    const editor_change first = changes[0];
    changes[0] = changes[near];
    changes[near] = first;
    const size_t count = find->count;
    const bool applied = editor_apply(ed, changes, count);
    free(changes);
    return applied ? count : 0;
}
