#include "complete.h"

#include <stdlib.h>
#include <string.h>

enum { WORD_LIMIT = 2000, SCAN_LIMIT = 1024 * 1024 };

typedef struct { lsp_range range; char *text; } extra;

typedef struct {
    char *label, *filter, *text;
    bool has_range, server;
    lsp_range range;
    extra *extras;
    size_t extra_count;
} candidate;

struct completion {
    candidate *items;
    size_t count, capacity;
    size_t *matches;
    size_t match_count, selected;
    size_t start, line;       /* Where the word being typed begins. */
    char *typed;
    bool open;
};

completion *completion_create(void) { return calloc(1, sizeof(completion)); }

static void clear(completion *list)
{
    for (size_t i = 0; i < list->count; ++i) {
        candidate *item = &list->items[i];
        for (size_t e = 0; e < item->extra_count; ++e) free(item->extras[e].text);
        free(item->extras);
        free(item->label);
        free(item->filter);
        free(item->text);
    }
    list->count = list->match_count = list->selected = 0;
    free(list->typed);
    list->typed = NULL;
}

void completion_close(completion *list)
{
    clear(list);
    list->open = false;
}

void completion_destroy(completion *list)
{
    if (!list) return;
    clear(list);
    free(list->items);
    free(list->matches);
    free(list);
}

bool completion_open(const completion *list) { return list && list->open; }

/* Letters, digits, '_' and anything outside ASCII except spaces and the
 * punctuation used in Japanese text. */
static size_t word_character(const char *text, size_t at, size_t length)
{
    const unsigned char *s = (const unsigned char *)text + at;
    if (s[0] < 0x80) {
        return (s[0] == '_' || (s[0] >= '0' && s[0] <= '9') || ((s[0] | 32) >= 'a' && (s[0] | 32) <= 'z')) ? 1 : 0;
    }
    const size_t size = s[0] < 0xe0 ? 2 : s[0] < 0xf0 ? 3 : 4;
    if (at + size > length) return 0;
    /* U+3000-303F and the full width punctuation block U+FF00-FF0F. */
    if (s[0] == 0xe3 && s[1] == 0x80) return 0;
    if (s[0] == 0xef && s[1] == 0xbc && s[2] <= 0x8f) return 0;
    return size;
}

static char *copy(const char *text, size_t length)
{
    char *out = malloc(length + 1);
    if (!out) return NULL;
    memcpy(out, text, length);
    out[length] = '\0';
    return out;
}

static candidate *add(completion *list)
{
    if (list->count == list->capacity) {
        const size_t capacity = list->capacity ? list->capacity * 2 : 64;
        candidate *items = realloc(list->items, capacity * sizeof(*items));
        if (!items) return NULL;
        list->items = items;
        size_t *matches = realloc(list->matches, capacity * sizeof(*matches));
        if (!matches) return NULL;
        list->matches = matches;
        list->capacity = capacity;
    }
    candidate *item = &list->items[list->count++];
    memset(item, 0, sizeof(*item));
    return item;
}

static void add_word(completion *list, const char *word, size_t length)
{
    if (list->count >= WORD_LIMIT) return;
    for (size_t i = 0; i < list->count; ++i) {
        if (strlen(list->items[i].label) == length && !memcmp(list->items[i].label, word, length)) return;
    }
    candidate *item = add(list);
    if (!item) return;
    item->label = copy(word, length);
    item->filter = copy(word, length);
    item->text = copy(word, length);
    if (!item->label || !item->filter || !item->text) {
        free(item->label);
        free(item->filter);
        free(item->text);
        --list->count;
    }
}

static int by_label(const void *left, const void *right)
{
    return strcmp(((const candidate *)left)->label, ((const candidate *)right)->label);
}

static void collect_words(completion *list, const document *doc, size_t caret)
{
    size_t length = doc_visible_length(doc);
    if (length > SCAN_LIMIT) length = SCAN_LIMIT;
    char *text = malloc(length + 1);
    if (!text) return;
    doc_visible_copy(doc, 0, length, text);
    for (size_t at = 0; at < length;) {
        size_t size = word_character(text, at, length);
        if (!size) {
            ++at;
            continue;
        }
        const size_t start = at;
        while (at < length && (size = word_character(text, at, length))) at += size;
        const bool number = text[start] >= '0' && text[start] <= '9';
        const bool typing = caret > start && caret <= at; /* The word itself. */
        if (!number && !typing && at - start > 1 && at - start < 100) add_word(list, text + start, at - start);
    }
    free(text);
    qsort(list->items, list->count, sizeof(*list->items), by_label);
}

/* The start of the word ending at the caret. */
static size_t word_start(const document *doc, size_t caret, size_t line)
{
    const size_t first = doc_line_start(doc, line);
    const size_t length = caret - first;
    char *text = malloc(length + 1);
    if (!text) return caret;
    doc_visible_copy(doc, first, caret, text);
    size_t start = length;
    while (start > 0) {
        size_t before = start - 1;
        while (before > 0 && ((unsigned char)text[before] & 0xc0) == 0x80) --before;
        if (!word_character(text, before, length)) break;
        start = before;
    }
    free(text);
    return first + start;
}

bool completion_begin(completion *list, const document *doc)
{
    completion_close(list);
    if (doc->composing || doc->selection.anchor != doc->selection.cursor) return false;
    const size_t caret = (size_t)doc->selection.cursor;
    list->line = doc_line_of(doc, caret);
    list->start = word_start(doc, caret, list->line);
    list->open = true;
    collect_words(list, doc, caret);
    return true;
}

void completion_add(completion *list, const lsp_item *items, size_t count)
{
    if (!list->open) return;
    for (size_t i = 0; i < count; ++i) {
        const lsp_item *from = &items[i];
        candidate *item = add(list);
        if (!item) return;
        item->server = true;
        item->label = copy(from->label, strlen(from->label));
        item->filter = copy(from->filter, strlen(from->filter));
        item->text = copy(from->text, strlen(from->text));
        item->has_range = from->has_range;
        item->range = from->range;
        item->extras = from->extra_count ? calloc(from->extra_count, sizeof(*item->extras)) : NULL;
        for (size_t e = 0; item->extras && e < from->extra_count; ++e) {
            item->extras[e].range = from->extra[e].range;
            item->extras[e].text = copy(from->extra[e].text, strlen(from->extra[e].text));
            if (item->extras[e].text) item->extra_count = e + 1;
            else break;
        }
        if (!item->label || !item->filter || !item->text) {
            free(item->label);
            free(item->filter);
            free(item->text);
            --list->count;
            return;
        }
    }
}

static int lower(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }

static bool starts_with(const char *text, const char *prefix)
{
    for (; *prefix; ++text, ++prefix) {
        if (lower((unsigned char)*text) != lower((unsigned char)*prefix)) return false;
    }
    return true;
}

/* The typed text may begin the label, the filter or any part of a path. */
static bool matches(const candidate *item, const char *typed)
{
    if (!*typed) return true;
    if (starts_with(item->filter, typed) || starts_with(item->label, typed)) return true;
    if (!item->server) return false;
    for (const char *at = item->label; *at; ++at) {
        if ((*at == '.' || *at == '_') && starts_with(at + 1, typed)) return true;
    }
    return false;
}

void completion_update(completion *list, const document *doc, bool awaiting)
{
    if (!list->open) return;
    const size_t caret = (size_t)doc->selection.cursor;
    if (doc->composing || doc->selection.anchor != doc->selection.cursor || caret < list->start ||
        caret > doc_visible_length(doc) || doc_line_of(doc, caret) != list->line ||
        word_start(doc, caret, list->line) != (caret == list->start ? caret : list->start)) {
        completion_close(list);
        return;
    }
    free(list->typed);
    list->typed = malloc(caret - list->start + 1);
    if (!list->typed) {
        completion_close(list);
        return;
    }
    doc_visible_copy(doc, list->start, caret, list->typed);
    list->typed[caret - list->start] = '\0';
    list->match_count = 0;
    for (size_t i = 0; i < list->count; ++i) {
        if (matches(&list->items[i], list->typed)) list->matches[list->match_count++] = i;
    }
    if (list->selected >= list->match_count) list->selected = 0;
    if (!list->match_count && !awaiting) completion_close(list);
}

size_t completion_count(const completion *list) { return list->open ? list->match_count : 0; }
size_t completion_selected(const completion *list) { return list->selected; }

void completion_move(completion *list, int step)
{
    if (!list->match_count) return;
    const long count = (long)list->match_count;
    list->selected = (size_t)((((long)list->selected + step) % count + count) % count);
}

void completion_select(completion *list, size_t index)
{
    if (index < list->match_count) list->selected = index;
}

const char *completion_label(const completion *list, size_t index)
{
    return index < completion_count(list) ? list->items[list->matches[index]].label : NULL;
}

const char *completion_source(const completion *list, size_t index)
{
    if (index >= completion_count(list)) return NULL;
    const candidate *item = &list->items[list->matches[index]];
    if (!item->server) return "このファイル";
    return item->extra_count ? "LSP・use を追加" : "LSP";
}

static size_t offset_of(const document *doc, lsp_position position)
{
    const size_t lines = doc_line_count(doc);
    if (position.line >= lines) return doc_visible_length(doc);
    const size_t start = doc_line_start(doc, position.line);
    const size_t length = doc_line_end(doc, position.line) - start;
    char *text = malloc(length + 1);
    if (!text) return start;
    doc_visible_copy(doc, start, start + length, text);
    const size_t offset = start + lsp_byte_of(text, length, position.character);
    free(text);
    return offset;
}

bool completion_accept(completion *list, editor *ed)
{
    if (!completion_count(list)) return false;
    const document *doc = editor_document(ed);
    const candidate *item = &list->items[list->matches[list->selected]];
    const size_t caret = (size_t)doc->selection.cursor;
    editor_change *changes = calloc(item->extra_count + 1, sizeof(*changes));
    bool applied = false;
    if (changes) {
        size_t start = list->start;
        /* The server may replace more than the word, such as a path. */
        if (item->has_range && item->range.start.line == list->line) {
            const size_t from = offset_of(doc, item->range.start);
            if (from <= start) start = from;
        }
        changes[0] = (editor_change){start, caret, item->text, strlen(item->text)};
        size_t count = 1;
        for (size_t e = 0; e < item->extra_count; ++e) {
            const size_t from = offset_of(doc, item->extras[e].range.start);
            const size_t to = offset_of(doc, item->extras[e].range.end);
            if (to > start) continue; /* Imports go above the caret. */
            changes[count++] = (editor_change){from, to, item->extras[e].text, strlen(item->extras[e].text)};
        }
        applied = editor_apply(ed, changes, count);
        free(changes);
    }
    completion_close(list);
    return applied;
}
