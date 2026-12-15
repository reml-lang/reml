#include <textbuffer/textbuffer.h>

#include <stdint.h>
#include <stdlib.h>
#include <string.h>

/* The text is a treap of small chunks, ordered by position. Each node keeps
 * the byte and line break totals of its subtree. Chunks may split inside a
 * code point because only whole-text offsets are validated. */

enum { CHUNK = 2048 };

typedef struct node {
    struct node *left, *right;
    uint32_t priority;
    size_t total_bytes, total_breaks;
    size_t length, breaks;
    char data[CHUNK];
} node;

typedef struct {
    size_t start;
    char *removed, *inserted;
    size_t removed_length, inserted_length;
} operation;

typedef struct {
    operation *operations;
    size_t count, capacity;
    uint64_t id;
} step;

typedef struct {
    step *steps;
    size_t count, capacity;
} stack;

struct tb_buffer {
    node *root;
    uint32_t seed;
    stack undo, redo;
    step group;
    bool grouping, mergeable;
    uint64_t next_id, saved_id;
};

static size_t bytes_of(const node *n) { return n ? n->total_bytes : 0; }
static size_t breaks_of(const node *n) { return n ? n->total_breaks : 0; }

static size_t count_breaks(const char *data, size_t length)
{
    size_t count = 0;
    for (size_t i = 0; i < length; ++i) count += data[i] == '\n';
    return count;
}

static void update(node *n)
{
    n->total_bytes = bytes_of(n->left) + n->length + bytes_of(n->right);
    n->total_breaks = breaks_of(n->left) + n->breaks + breaks_of(n->right);
}

static uint32_t random_priority(tb_buffer *buffer)
{
    uint32_t value = buffer->seed;
    value ^= value << 13;
    value ^= value >> 17;
    value ^= value << 5;
    return buffer->seed = value;
}

static node *new_node(tb_buffer *buffer, const char *data, size_t length)
{
    node *n = malloc(sizeof(*n));
    if (!n) return NULL;
    n->left = n->right = NULL;
    n->priority = random_priority(buffer);
    n->length = length;
    if (length) memcpy(n->data, data, length);
    n->breaks = count_breaks(n->data, length);
    update(n);
    return n;
}

static void free_tree(node *n)
{
    if (!n) return;
    free_tree(n->left);
    free_tree(n->right);
    free(n);
}

static node *merge(node *a, node *b)
{
    if (!a) return b;
    if (!b) return a;
    if (a->priority >= b->priority) {
        a->right = merge(a->right, b);
        update(a);
        return a;
    }
    b->left = merge(a, b->left);
    update(b);
    return b;
}

/* Splits before offset. Splitting inside a chunk consumes *spare. */
static void split(node *n, size_t offset, node **left, node **right, node **spare)
{
    if (!n) {
        *left = *right = NULL;
        return;
    }
    const size_t before = bytes_of(n->left);
    if (offset <= before) {
        split(n->left, offset, left, &n->left, spare);
        update(n);
        *right = n;
    } else if (offset >= before + n->length) {
        split(n->right, offset - before - n->length, &n->right, right, spare);
        update(n);
        *left = n;
    } else {
        const size_t keep = offset - before;
        node *tail = *spare;
        *spare = NULL;
        tail->length = n->length - keep;
        memcpy(tail->data, n->data + keep, tail->length);
        tail->breaks = count_breaks(tail->data, tail->length);
        update(tail);
        n->length = keep;
        n->breaks -= tail->breaks;
        *right = merge(tail, n->right);
        n->right = NULL;
        update(n);
        *left = n;
    }
}

static void append_to_last(node *n, const node *extra)
{
    if (n->right) {
        append_to_last(n->right, extra);
    } else {
        memcpy(n->data + n->length, extra->data, extra->length);
        n->length += extra->length;
        n->breaks += extra->breaks;
    }
    update(n);
}

/* Merges two trees, combining the chunks at the seam when they fit in one. */
static node *join(node *a, node *b)
{
    if (!a || !b) return merge(a, b);
    const node *last = a, *first = b;
    while (last->right) last = last->right;
    while (first->left) first = first->left;
    if (last->length + first->length <= CHUNK) {
        node *head, *rest, *unused = NULL;
        split(b, first->length, &head, &rest, &unused); /* A chunk boundary. */
        append_to_last(a, head);
        free(head);
        b = rest;
    }
    return merge(a, b);
}

bool tb_utf8_valid(const char *text, size_t length)
{
    const unsigned char *s = (const unsigned char *)text;
    for (size_t i = 0; i < length;) {
        const unsigned char lead = s[i];
        size_t width;
        uint32_t value, minimum;
        if (lead < 0x80) { ++i; continue; }
        if ((lead & 0xe0) == 0xc0) { width = 2; value = lead & 0x1f; minimum = 0x80; }
        else if ((lead & 0xf0) == 0xe0) { width = 3; value = lead & 0x0f; minimum = 0x800; }
        else if ((lead & 0xf8) == 0xf0) { width = 4; value = lead & 0x07; minimum = 0x10000; }
        else return false;
        if (width > length - i) return false;
        for (size_t k = 1; k < width; ++k) {
            if ((s[i + k] & 0xc0) != 0x80) return false;
            value = value << 6 | (s[i + k] & 0x3f);
        }
        if (value < minimum || value > 0x10ffff || (value >= 0xd800 && value <= 0xdfff)) return false;
        i += width;
    }
    return true;
}

/* Builds a tree holding a copy of the text, leaving room in each chunk. */
static bool build(tb_buffer *buffer, const char *text, size_t length, node **out)
{
    *out = NULL;
    for (size_t offset = 0; offset < length;) {
        size_t size = length - offset;
        if (size > CHUNK) size = CHUNK * 3 / 4;
        node *n = new_node(buffer, text + offset, size);
        if (!n) {
            free_tree(*out);
            *out = NULL;
            return false;
        }
        *out = merge(*out, n);
        offset += size;
    }
    return true;
}

tb_result tb_create(const char *text, size_t length, tb_buffer **out)
{
    if (!out) return TB_INVALID_ARGUMENT;
    *out = NULL;
    if (!text && length) return TB_INVALID_ARGUMENT;
    if (!tb_utf8_valid(text, length)) return TB_INVALID_UTF8;
    tb_buffer *buffer = calloc(1, sizeof(*buffer));
    if (!buffer) return TB_OUT_OF_MEMORY;
    buffer->seed = 0x9e3779b9;
    if (!build(buffer, text, length, &buffer->root)) {
        free(buffer);
        return TB_OUT_OF_MEMORY;
    }
    *out = buffer;
    return TB_OK;
}

static void free_step(step *s)
{
    for (size_t i = 0; i < s->count; ++i) {
        free(s->operations[i].removed);
        free(s->operations[i].inserted);
    }
    free(s->operations);
    *s = (step){0};
}

static void clear_stack(stack *s)
{
    for (size_t i = 0; i < s->count; ++i) free_step(&s->steps[i]);
    s->count = 0;
}

void tb_destroy(tb_buffer *buffer)
{
    if (!buffer) return;
    free_tree(buffer->root);
    clear_stack(&buffer->undo);
    clear_stack(&buffer->redo);
    free_step(&buffer->group);
    free(buffer->undo.steps);
    free(buffer->redo.steps);
    free(buffer);
}

size_t tb_length(const tb_buffer *buffer) { return bytes_of(buffer->root); }
size_t tb_line_count(const tb_buffer *buffer) { return breaks_of(buffer->root) + 1; }

size_t tb_line_start(const tb_buffer *buffer, size_t line)
{
    if (!line) return 0;
    if (line > breaks_of(buffer->root)) return tb_length(buffer);
    const node *n = buffer->root;
    size_t offset = 0;
    for (;;) {
        if (line <= breaks_of(n->left)) {
            n = n->left;
            continue;
        }
        line -= breaks_of(n->left);
        offset += bytes_of(n->left);
        if (line <= n->breaks) {
            for (size_t i = 0;; ++i) {
                if (n->data[i] == '\n' && --line == 0) return offset + i + 1;
            }
        }
        line -= n->breaks;
        offset += n->length;
        n = n->right;
    }
}

size_t tb_line_of(const tb_buffer *buffer, size_t offset)
{
    const node *n = buffer->root;
    size_t line = 0;
    while (n) {
        const size_t before = bytes_of(n->left);
        if (offset <= before) {
            n = n->left;
            continue;
        }
        line += breaks_of(n->left);
        offset -= before;
        if (offset <= n->length) return line + count_breaks(n->data, offset);
        line += n->breaks;
        offset -= n->length;
        n = n->right;
    }
    return line;
}

static void copy_tree(const node *n, size_t start, size_t end, char *out)
{
    if (!n || start >= end) return;
    const size_t before = bytes_of(n->left), after = before + n->length;
    if (start < before) copy_tree(n->left, start, end < before ? end : before, out);
    const size_t from = start > before ? start : before, to = end < after ? end : after;
    if (from < to) memcpy(out + (from - start), n->data + (from - before), to - from);
    if (end > after) {
        const size_t begin = start > after ? start : after;
        copy_tree(n->right, begin - after, end - after, out + (begin - start));
    }
}

void tb_copy(const tb_buffer *buffer, size_t start, size_t end, char *out)
{
    if (end > tb_length(buffer)) end = tb_length(buffer);
    copy_tree(buffer->root, start, end, out);
}

static unsigned char folded(unsigned char c) { return c >= 'A' && c <= 'Z' ? (unsigned char)(c + 32) : c; }

size_t tb_find_text(const char *text, size_t length, const char *needle, size_t needle_length, unsigned flags)
{
    if (!needle_length || needle_length > length) return SIZE_MAX;
    const bool fold = (flags & TB_FIND_IGNORE_CASE) != 0;
    const unsigned char first = fold ? folded((unsigned char)needle[0]) : (unsigned char)needle[0];
    /* A letter in either case has to be looked for byte by byte. */
    const bool either = fold && first >= 'a' && first <= 'z';
    const size_t last = length - needle_length;
    for (size_t i = 0; i <= last; ++i) {
        if (either) {
            if (folded((unsigned char)text[i]) != first) continue;
        } else {
            const char *found = memchr(text + i, first, last - i + 1);
            if (!found) break;
            i = (size_t)(found - text);
        }
        size_t k = 1;
        if (fold) {
            while (k < needle_length && folded((unsigned char)text[i + k]) == folded((unsigned char)needle[k])) ++k;
        } else {
            while (k < needle_length && text[i + k] == needle[k]) ++k;
        }
        if (k == needle_length) return i;
    }
    return SIZE_MAX;
}

/* A window onto the buffer, at least twice as long as the needle. It starts
 * small, so that nearby matches are cheap, and grows over text without any. */
enum { FIRST_WINDOW = 256, WINDOW = 8192 };

static bool search(const tb_buffer *buffer, size_t at, const char *needle, size_t needle_length,
                   unsigned flags, bool backward, size_t *start)
{
    const size_t length = tb_length(buffer);
    if (at > length) at = length;
    if (!needle_length || needle_length > length) return false;
    char local[WINDOW];
    const size_t size = needle_length > WINDOW / 2 ? needle_length * 2 : WINDOW;
    char *window = size > WINDOW ? malloc(size) : local;
    if (!window) return false;
    bool found = false;
    size_t span = needle_length > FIRST_WINDOW / 2 ? needle_length * 2 : FIRST_WINDOW;
    for (;; span = span < size / 4 ? span * 4 : size) {
        const size_t from = !backward ? at : at > span ? at - span : 0;
        const size_t to = backward ? at : length - at > span ? at + span : length;
        tb_copy(buffer, from, to, window);
        size_t match = tb_find_text(window, to - from, needle, needle_length, flags);
        /* Backward, the last one in the window. */
        while (backward && match != SIZE_MAX) {
            const size_t next = tb_find_text(window + match + 1, to - from - match - 1, needle,
                                             needle_length, flags);
            if (next == SIZE_MAX) break;
            match += next + 1;
        }
        if (match != SIZE_MAX) {
            *start = from + match;
            found = true;
            break;
        }
        /* The windows overlap by enough for a match across their edge. */
        if (backward) {
            if (!from) break;
            at = from + needle_length - 1;
        } else {
            if (to == length) break;
            at = to - needle_length + 1;
        }
    }
    if (window != local) free(window);
    return found;
}

bool tb_find(const tb_buffer *buffer, size_t from, const char *needle, size_t needle_length, unsigned flags,
             size_t *start)
{
    return search(buffer, from, needle, needle_length, flags, false, start);
}

bool tb_find_backward(const tb_buffer *buffer, size_t before, const char *needle, size_t needle_length,
                      unsigned flags, size_t *start)
{
    return search(buffer, before, needle, needle_length, flags, true, start);
}

static bool at_boundary(const tb_buffer *buffer, size_t offset)
{
    if (offset >= tb_length(buffer)) return offset == tb_length(buffer);
    char byte;
    tb_copy(buffer, offset, offset + 1, &byte);
    return ((unsigned char)byte & 0xc0) != 0x80;
}

/* Edits the tree only. Everything is allocated before the tree changes. */
static bool splice(tb_buffer *buffer, size_t start, size_t end, const char *text, size_t length)
{
    node *inserted, *spares[2] = {NULL, NULL};
    if (!build(buffer, text, length, &inserted)) return false;
    spares[0] = new_node(buffer, NULL, 0);
    spares[1] = new_node(buffer, NULL, 0);
    if (!spares[0] || !spares[1]) {
        free(spares[0]);
        free(spares[1]);
        free_tree(inserted);
        return false;
    }
    node *left, *rest, *removed, *right;
    split(buffer->root, start, &left, &rest, &spares[0]);
    split(rest, end - start, &removed, &right, &spares[1]);
    free_tree(removed);
    buffer->root = join(join(left, inserted), right);
    free(spares[0]);
    free(spares[1]);
    return true;
}

static char *duplicate(const char *text, size_t length)
{
    char *copy = malloc(length ? length : 1);
    if (copy && length) memcpy(copy, text, length);
    return copy;
}

static bool push(stack *s, step value)
{
    if (s->count == s->capacity) {
        const size_t capacity = s->capacity ? s->capacity * 2 : 32;
        step *steps = realloc(s->steps, capacity * sizeof(*steps));
        if (!steps) return false;
        s->steps = steps;
        s->capacity = capacity;
    }
    s->steps[s->count++] = value;
    return true;
}

static bool append_bytes(char **bytes, size_t *length, const char *extra, size_t extra_length, bool front)
{
    char *grown = realloc(*bytes, *length + extra_length);
    if (!grown) return false;
    if (front) memmove(grown + extra_length, grown, *length);
    memcpy(grown + (front ? 0 : *length), extra, extra_length);
    *bytes = grown;
    *length += extra_length;
    return true;
}

/* Extends the previous step with a continuation of the same typing run. */
static bool merge_step(tb_buffer *buffer, const step *next)
{
    if (!buffer->mergeable || !buffer->undo.count || next->count != 1) return false;
    step *top = &buffer->undo.steps[buffer->undo.count - 1];
    if (top->count != 1) return false;
    operation *a = &top->operations[0];
    const operation *b = &next->operations[0];
    if (!a->removed_length && !b->removed_length && b->inserted_length &&
        b->start == a->start + a->inserted_length &&
        !memchr(a->inserted, '\n', a->inserted_length) && !memchr(b->inserted, '\n', b->inserted_length)) {
        if (!append_bytes(&a->inserted, &a->inserted_length, b->inserted, b->inserted_length, false)) return false;
    } else if (!a->inserted_length && !b->inserted_length && b->start + b->removed_length == a->start) {
        if (!append_bytes(&a->removed, &a->removed_length, b->removed, b->removed_length, true)) return false;
        a->start = b->start;
    } else {
        return false;
    }
    top->id = next->id;
    return true;
}

static void commit_step(tb_buffer *buffer)
{
    step next = buffer->group;
    buffer->group = (step){0};
    if (!next.count) {
        free_step(&next);
        return;
    }
    clear_stack(&buffer->redo);
    next.id = ++buffer->next_id;
    if (merge_step(buffer, &next) || !push(&buffer->undo, next)) free_step(&next);
    buffer->mergeable = true;
}

tb_result tb_replace(tb_buffer *buffer, size_t start, size_t end, const char *text, size_t length)
{
    if (!buffer || start > end || end > tb_length(buffer) || (!text && length)) return TB_INVALID_ARGUMENT;
    if (!at_boundary(buffer, start) || !at_boundary(buffer, end)) return TB_INVALID_ARGUMENT;
    if (!tb_utf8_valid(text, length)) return TB_INVALID_UTF8;
    if (start == end && !length) return TB_OK;

    step *group = &buffer->group;
    if (group->count == group->capacity) {
        const size_t capacity = group->capacity ? group->capacity * 2 : 4;
        operation *operations = realloc(group->operations, capacity * sizeof(*operations));
        if (!operations) return TB_OUT_OF_MEMORY;
        group->operations = operations;
        group->capacity = capacity;
    }
    operation op = {.start = start, .removed_length = end - start, .inserted_length = length};
    op.removed = malloc(op.removed_length ? op.removed_length : 1);
    op.inserted = duplicate(text, length);
    if (op.removed) tb_copy(buffer, start, end, op.removed);
    if (!op.removed || !op.inserted || !splice(buffer, start, end, text, length)) {
        free(op.removed);
        free(op.inserted);
        return TB_OUT_OF_MEMORY;
    }
    group->operations[group->count++] = op;
    if (!buffer->grouping) commit_step(buffer);
    return TB_OK;
}

void tb_group_begin(tb_buffer *buffer) { buffer->grouping = true; }

void tb_group_end(tb_buffer *buffer)
{
    buffer->grouping = false;
    commit_step(buffer);
}

static bool revert(tb_buffer *buffer, const step *s)
{
    for (size_t i = s->count; i-- > 0;) {
        const operation *op = &s->operations[i];
        if (!splice(buffer, op->start, op->start + op->inserted_length, op->removed, op->removed_length)) {
            return false;
        }
    }
    return true;
}

void tb_group_abort(tb_buffer *buffer)
{
    buffer->grouping = false;
    revert(buffer, &buffer->group);
    free_step(&buffer->group);
}

void tb_break_undo(tb_buffer *buffer) { buffer->mergeable = false; }

void tb_clear_history(tb_buffer *buffer)
{
    clear_stack(&buffer->undo);
    clear_stack(&buffer->redo);
    buffer->saved_id = 0;
    buffer->mergeable = false;
}

bool tb_undo(tb_buffer *buffer, size_t *cursor)
{
    if (buffer->grouping || !buffer->undo.count) return false;
    step s = buffer->undo.steps[buffer->undo.count - 1];
    if (!revert(buffer, &s)) return false;
    --buffer->undo.count;
    if (cursor) *cursor = s.operations[0].start + s.operations[0].removed_length;
    if (!push(&buffer->redo, s)) free_step(&s);
    buffer->mergeable = false;
    return true;
}

bool tb_redo(tb_buffer *buffer, size_t *cursor)
{
    if (buffer->grouping || !buffer->redo.count) return false;
    step s = buffer->redo.steps[buffer->redo.count - 1];
    for (size_t i = 0; i < s.count; ++i) {
        const operation *op = &s.operations[i];
        if (!splice(buffer, op->start, op->start + op->removed_length, op->inserted, op->inserted_length)) {
            return false;
        }
    }
    --buffer->redo.count;
    const operation *last = &s.operations[s.count - 1];
    if (cursor) *cursor = last->start + last->inserted_length;
    if (!push(&buffer->undo, s)) free_step(&s);
    buffer->mergeable = false;
    return true;
}

static uint64_t state_id(const tb_buffer *buffer)
{
    return buffer->undo.count ? buffer->undo.steps[buffer->undo.count - 1].id : 0;
}

void tb_mark_saved(tb_buffer *buffer)
{
    buffer->saved_id = state_id(buffer);
    buffer->mergeable = false;
}

void tb_mark_unsaved(tb_buffer *buffer) { buffer->saved_id = UINT64_MAX; }

bool tb_modified(const tb_buffer *buffer) { return state_id(buffer) != buffer->saved_id; }
