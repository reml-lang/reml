#include "problems.h"

#include "output.h"

#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#include "platform_win32.h"
#else
#include <limits.h>
#endif

#ifdef _WIN32
static bool resolve(const char *path, char out[PATH_MAX]) { return win_resolve(path, out); }
#else
static bool resolve(const char *path, char out[PATH_MAX]) { return realpath(path, out) != NULL; }
#endif

static const uint32_t ERROR_MARK = 0xffff6b6b, WARNING_MARK = 0xffe8c06a;

enum { LIMIT = 500 };

typedef struct {
    size_t line, start, end;
    bool error;
    char *message;
} problem;

typedef struct { problem *items; size_t count; } group;

struct problems {
    group server, check;
    editor_mark *marks;
    size_t mark_count;
    uint32_t error_color, warning_color;
};

problems *problems_create(void)
{
    problems *list = calloc(1, sizeof(*list));
    if (list) problems_set_colors(list, ERROR_MARK, WARNING_MARK);
    return list;
}

void problems_set_colors(problems *list, uint32_t error, uint32_t warning)
{
    list->error_color = error;
    list->warning_color = warning;
}

static void empty(group *from)
{
    for (size_t i = 0; i < from->count; ++i) free(from->items[i].message);
    free(from->items);
    *from = (group){0};
}

void problems_clear(problems *list)
{
    empty(&list->server);
    empty(&list->check);
}

void problems_clear_check(problems *list) { empty(&list->check); }

void problems_destroy(problems *list)
{
    if (!list) return;
    problems_clear(list);
    free(list->marks);
    free(list);
}

static bool add(group *into, size_t line, size_t start, size_t end, bool error, const char *message,
                size_t length)
{
    if (into->count >= LIMIT) return false;
    problem *items = realloc(into->items, (into->count + 1) * sizeof(*items));
    if (!items) return false;
    into->items = items;
    char *copy = malloc(length + 1);
    if (!copy) return false;
    memcpy(copy, message, length);
    copy[length] = '\0';
    items[into->count++] = (problem){line, start, end, error, copy};
    return true;
}

/* A line's bytes, which the caller frees. */
static char *line_of(const document *doc, size_t line, size_t *length)
{
    const size_t start = doc_line_start(doc, line);
    *length = doc_line_end(doc, line) - start;
    char *text = malloc(*length + 1);
    if (text) doc_visible_copy(doc, start, start + *length, text);
    return text;
}

void problems_set_server(problems *list, const lsp_diagnostic *found, size_t count, const document *doc)
{
    empty(&list->server);
    for (size_t i = 0; i < count; ++i) {
        const lsp_diagnostic *next = &found[i];
        size_t line = next->range.start.line, length;
        if (line >= doc_line_count(doc)) line = doc_line_count(doc) - 1;
        char *text = line_of(doc, line, &length);
        if (!text) return;
        const size_t start = lsp_byte_of(text, length, next->range.start.character);
        const size_t end = next->range.end.line == line
            ? lsp_byte_of(text, length, next->range.end.character) : length;
        free(text);
        add(&list->server, line, start, end, next->severity <= 1, next->message, strlen(next->message));
    }
}

/* The end of the word at a position, or one character. */
static size_t word_end(const char *text, size_t length, size_t at)
{
    size_t end = at;
    while (end < length) {
        const unsigned char c = (unsigned char)text[end];
        if (c < 0x80 && !(c == '_' || (c >= '0' && c <= '9') || ((c | 32) >= 'a' && (c | 32) <= 'z'))) break;
        ++end;
    }
    if (end == at && at < length) {
        do ++end; while (end < length && ((unsigned char)text[end] & 0xc0) == 0x80);
    }
    return end;
}

void problems_set_check(problems *list, const char *output, const char *path, const document *doc)
{
    empty(&list->check);
    const char *message = NULL;
    size_t message_length = 0;
    bool error = true;
    for (const char *at = output; *at;) {
        const char *end = strchr(at, '\n');
        const size_t length = end ? (size_t)(end - at) : strlen(at);
        if (!strncmp(at, "error: ", 7) || !strncmp(at, "warning: ", 9)) {
            error = at[0] == 'e';
            message = at + (error ? 7 : 9);
            message_length = length - (error ? 7 : 9);
        } else if (message && length < PATH_MAX + 64) {
            char line[PATH_MAX + 64], found[PATH_MAX], resolved[PATH_MAX];
            memcpy(line, at, length);
            line[length] = '\0';
            size_t row, column;
            if (output_location(line, found, sizeof(found), &row, &column) &&
                (!strcmp(found, path) || (resolve(found, resolved) && !strcmp(resolved, path))) &&
                row && row <= doc_line_count(doc)) {
                size_t size, offset = 0;
                char *text = line_of(doc, row - 1, &size);
                if (text) {
                    /* Columns count code points from one. */
                    for (size_t points = 1; points < column && offset < size; ++points) {
                        do ++offset; while (offset < size && ((unsigned char)text[offset] & 0xc0) == 0x80);
                    }
                    add(&list->check, row - 1, offset, word_end(text, size, offset), error,
                        message, message_length);
                    free(text);
                }
                message = NULL;
            }
        }
        at += length + (end ? 1 : 0);
    }
}

/* The server and the check can both report a syntax error. */
static bool repeated(const problems *list, const problem *candidate)
{
    for (size_t i = 0; i < list->server.count; ++i) {
        const problem *other = &list->server.items[i];
        if (other->line == candidate->line && other->start == candidate->start) return true;
    }
    return false;
}

static const problem *at_index(const problems *list, size_t index)
{
    if (index < list->server.count) return &list->server.items[index];
    index -= list->server.count;
    return index < list->check.count ? &list->check.items[index] : NULL;
}

static bool counted(const problems *list, size_t index, const problem *item)
{
    return index < list->server.count || !repeated(list, item);
}

size_t problems_count(const problems *list, bool errors)
{
    size_t count = 0;
    const problem *item;
    for (size_t i = 0; (item = at_index(list, i)); ++i) {
        if (item->error == errors && counted(list, i, item)) ++count;
    }
    return count;
}

const char *problems_on_line(const problems *list, size_t line)
{
    const problem *item;
    for (size_t i = 0; (item = at_index(list, i)); ++i) {
        if (item->line == line) return item->message;
    }
    return NULL;
}

bool problems_next(const problems *list, size_t after, size_t *line, size_t *start)
{
    const problem *item, *first = NULL, *next = NULL;
    for (size_t i = 0; (item = at_index(list, i)); ++i) {
        if (!first || item->line < first->line) first = item;
        if (item->line > after && (!next || item->line < next->line)) next = item;
    }
    if (!next) next = first;
    if (!next) return false;
    *line = next->line;
    *start = next->start;
    return true;
}

const editor_mark *problems_marks(problems *list, size_t *count)
{
    const size_t total = list->server.count + list->check.count;
    editor_mark *marks = realloc(list->marks, (total ? total : 1) * sizeof(*marks));
    *count = 0;
    if (!marks) return list->marks;
    list->marks = marks;
    const problem *item;
    for (size_t i = 0; (item = at_index(list, i)); ++i) {
        if (!counted(list, i, item)) continue;
        marks[(*count)++] = (editor_mark){item->line, item->start, item->end,
                                          item->error ? list->error_color : list->warning_color};
    }
    return marks;
}
