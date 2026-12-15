#include "emacs.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { RING_MAX = 60 };
typedef enum { P_NONE, P_CTRL_X, P_ESCAPE, P_META_G, P_ARGUMENT } prefix_kind;

struct emacs {
    emacs_host host;
    emacs_options options;
    size_t mark;
    bool mark_valid, mark_active;
    char *ring[RING_MAX];
    size_t ring_count;
    bool chain, after_yank, last_kill, last_yank; /* Whether the previous key killed / yanked. */
    bool was_vertical, last_vertical;
    size_t yank_start, yank_end, yank_index;
    size_t goal;
    prefix_kind prefix;
    long arg;
    bool arg_given, arg_digits;
    char message[96], pending[40];
};

/* ---- Text access. -------------------------------------------------------- */

static size_t text_length(const emacs *e) { return e->host.length(e->host.context); }
static size_t line_count(const emacs *e) { return e->host.line_count(e->host.context); }
static size_t line_start(const emacs *e, size_t line) { return e->host.line_start(e->host.context, line); }
static size_t line_end(const emacs *e, size_t line) { return e->host.line_end(e->host.context, line); }
static size_t line_of(const emacs *e, size_t offset) { return e->host.line_of(e->host.context, offset); }

static char *grab(const emacs *e, size_t start, size_t end)
{
    char *text = malloc(end - start + 1);
    if (!text) return NULL;
    if (end > start) e->host.copy(e->host.context, start, end, text);
    text[end - start] = '\0';
    return text;
}

static uint32_t decode(const unsigned char *text, size_t available, size_t *size)
{
    uint32_t code = text[0];
    size_t need = code >= 0xf0 ? 4 : code >= 0xe0 ? 3 : code >= 0xc0 ? 2 : 1;
    if (need > available || (need > 1 && code < 0xc0)) need = 1;
    if (need == 4) code = (code & 0x07u) << 18 | (text[1] & 0x3fu) << 12 | (text[2] & 0x3fu) << 6 | (text[3] & 0x3fu);
    else if (need == 3) code = (code & 0x0fu) << 12 | (text[1] & 0x3fu) << 6 | (text[2] & 0x3fu);
    else if (need == 2) code = (code & 0x1fu) << 6 | (text[1] & 0x3fu);
    *size = need;
    return code;
}

static size_t encode(uint32_t code, char *out)
{
    if (code < 0x80) { out[0] = (char)code; return 1; }
    if (code < 0x800) {
        out[0] = (char)(0xc0 | code >> 6);
        out[1] = (char)(0x80 | (code & 0x3f));
        return 2;
    }
    if (code < 0x10000) {
        out[0] = (char)(0xe0 | code >> 12);
        out[1] = (char)(0x80 | (code >> 6 & 0x3f));
        out[2] = (char)(0x80 | (code & 0x3f));
        return 3;
    }
    out[0] = (char)(0xf0 | code >> 18);
    out[1] = (char)(0x80 | (code >> 12 & 0x3f));
    out[2] = (char)(0x80 | (code >> 6 & 0x3f));
    out[3] = (char)(0x80 | (code & 0x3f));
    return 4;
}

/* The character at the offset (0 at the end) and where the next one starts. */
static uint32_t char_after(const emacs *e, size_t offset, size_t *next)
{
    const size_t length = text_length(e);
    if (offset >= length) { *next = length; return 0; }
    unsigned char bytes[4];
    const size_t available = length - offset < 4 ? length - offset : 4;
    e->host.copy(e->host.context, offset, offset + available, (char *)bytes);
    size_t size;
    const uint32_t code = decode(bytes, available, &size);
    *next = offset + size;
    return code;
}

static uint32_t char_before(const emacs *e, size_t offset, size_t *previous)
{
    if (offset == 0) { *previous = 0; return 0; }
    unsigned char bytes[4];
    const size_t available = offset < 4 ? offset : 4;
    e->host.copy(e->host.context, offset - available, offset, (char *)bytes);
    size_t back = 1;
    while (back < available && back < 4 && (bytes[available - back] & 0xc0u) == 0x80u) ++back;
    size_t size;
    uint32_t code = decode(bytes + available - back, back, &size);
    if (size != back) {
        back = 1;
        code = bytes[available - 1];
    }
    *previous = offset - back;
    return code;
}

/* How wide the character is in columns. */
static size_t width_of(uint32_t code)
{
    if ((code >= 0x1100 && code <= 0x115f) || (code >= 0x2e80 && code <= 0xa4cf) || (code >= 0xac00 && code <= 0xd7a3) ||
        (code >= 0xf900 && code <= 0xfaff) || (code >= 0xfe30 && code <= 0xfe6f) || (code >= 0xff00 && code <= 0xff60) ||
        (code >= 0xffe0 && code <= 0xffe6) || (code >= 0x1f300 && code <= 0x1faff) || (code >= 0x20000 && code <= 0x3fffd))
        return 2;
    return 1;
}

/* 0: not part of a word. A word ends where the kind of character changes, so
 * that kanji, hiragana, katakana and Latin letters each make their own word. */
static int word_class(uint32_t code)
{
    if (code < 0x80) return (code >= '0' && code <= '9') || (code >= 'a' && code <= 'z') || (code >= 'A' && code <= 'Z') ? 1 : 0;
    if (code >= 0x3041 && code <= 0x309f) return code == 0x309b || code == 0x309c ? 0 : 2;
    if (code == 0x30fb) return 0;
    if (code >= 0x30a0 && code <= 0x30ff) return 3;
    if (code >= 0xff66 && code <= 0xff9f) return 3;
    if (code == 0x3005 || (code >= 0x3400 && code <= 0x4dbf) || (code >= 0x4e00 && code <= 0x9fff) ||
        (code >= 0xf900 && code <= 0xfaff) || (code >= 0x20000 && code <= 0x3fffd))
        return 4;
    if ((code >= 0xff10 && code <= 0xff19) || (code >= 0xff21 && code <= 0xff3a) || (code >= 0xff41 && code <= 0xff5a)) return 1;
    if (code >= 0x3000 && code <= 0x303f) return 0;
    if (code >= 0xff00 && code <= 0xffef) return 0;
    if (code >= 0x2000 && code <= 0x2bff) return 0;
    if (code >= 0x1f000) return 0;
    if (code == 0xd7 || code == 0xf7 || (code >= 0x80 && code <= 0xbf)) return 0;
    return 1;
}

static size_t forward_word(const emacs *e, size_t offset)
{
    size_t next;
    const size_t length = text_length(e);
    while (offset < length && !word_class(char_after(e, offset, &next))) offset = next;
    if (offset >= length) return length;
    const int kind = word_class(char_after(e, offset, &next));
    while (offset < length && word_class(char_after(e, offset, &next)) == kind) offset = next;
    return offset;
}

static size_t backward_word(const emacs *e, size_t offset)
{
    size_t previous;
    while (offset > 0 && !word_class(char_before(e, offset, &previous))) offset = previous;
    if (offset == 0) return 0;
    const int kind = word_class(char_before(e, offset, &previous));
    while (offset > 0 && word_class(char_before(e, offset, &previous)) == kind) offset = previous;
    return offset;
}

static size_t column_of(const emacs *e, size_t offset)
{
    const size_t first = line_start(e, line_of(e, offset));
    const size_t tab = e->options.tab_width ? e->options.tab_width : 8;
    size_t column = 0, at = first;
    while (at < offset) {
        size_t next;
        const uint32_t code = char_after(e, at, &next);
        column += code == '\t' ? tab - column % tab : width_of(code);
        at = next;
    }
    return column;
}

static size_t offset_at_column(const emacs *e, size_t line, size_t column)
{
    const size_t end = line_end(e, line), tab = e->options.tab_width ? e->options.tab_width : 8;
    size_t current = 0, at = line_start(e, line);
    while (at < end && current < column) {
        size_t next;
        const uint32_t code = char_after(e, at, &next);
        current += code == '\t' ? tab - current % tab : width_of(code);
        at = next;
    }
    return at;
}

/* ---- Point, mark and edits. --------------------------------------------- */

static size_t point_of(const emacs *e)
{
    size_t anchor, cursor;
    e->host.get_selection(e->host.context, &anchor, &cursor);
    return cursor;
}

static void say(emacs *e, const char *message) { snprintf(e->message, sizeof(e->message), "%s", message); }

static void set_point(emacs *e, size_t to)
{
    if (e->mark_active) e->host.select(e->host.context, e->mark, to);
    else e->host.select(e->host.context, to, to);
}

static void deactivate(emacs *e)
{
    if (!e->mark_active) return;
    e->mark_active = false;
    const size_t point = point_of(e);
    e->host.select(e->host.context, point, point);
}

/* Replaces the text and leaves point at the offset, with no region. */
static void edit(emacs *e, size_t start, size_t end, const char *text, size_t length, size_t point)
{
    e->host.replace(e->host.context, start, end, text, length);
    if (e->mark_valid) {
        if (e->mark >= end) e->mark = e->mark - (end - start) + length;
        else if (e->mark > start) e->mark = start;
    }
    e->mark_active = false;
    e->host.select(e->host.context, point, point);
}

static void set_mark(emacs *e, size_t offset)
{
    e->mark = offset;
    e->mark_valid = true;
}

/* ---- Kill ring. ---------------------------------------------------------- */

static void push_ring(emacs *e, const char *text, size_t length)
{
    char *copy = malloc(length + 1);
    if (!copy) return;
    memcpy(copy, text, length);
    copy[length] = '\0';
    if (e->ring_count == RING_MAX) free(e->ring[--e->ring_count]);
    memmove(e->ring + 1, e->ring, e->ring_count * sizeof(e->ring[0]));
    e->ring[0] = copy;
    ++e->ring_count;
}

static void add_to_ring(emacs *e, const char *text, size_t length, bool before)
{
    if (e->chain && e->ring_count) {
        const size_t old = strlen(e->ring[0]);
        char *joined = malloc(old + length + 1);
        if (!joined) return;
        if (before) {
            memcpy(joined, text, length);
            memcpy(joined + length, e->ring[0], old);
        } else {
            memcpy(joined, e->ring[0], old);
            memcpy(joined + old, text, length);
        }
        joined[old + length] = '\0';
        free(e->ring[0]);
        e->ring[0] = joined;
    } else {
        push_ring(e, text, length);
    }
    if (e->options.clipboard && e->host.clipboard_set) e->host.clipboard_set(e->host.context, e->ring[0], strlen(e->ring[0]));
}

static void kill_range(emacs *e, size_t start, size_t end, bool before)
{
    if (start >= end) return;
    char *text = grab(e, start, end);
    if (!text) return;
    add_to_ring(e, text, end - start, before);
    free(text);
    edit(e, start, end, "", 0, start);
    e->last_kill = true;
}

static void copy_range(emacs *e, size_t start, size_t end)
{
    char *text = grab(e, start, end);
    if (!text) return;
    e->chain = false;
    add_to_ring(e, text, end - start, false);
    free(text);
}

/* The region: the selection, or else the text between the mark and point. */
static bool region(emacs *e, size_t *start, size_t *end)
{
    size_t anchor, cursor;
    e->host.get_selection(e->host.context, &anchor, &cursor);
    if (anchor == cursor) {
        if (!e->mark_valid) return false;
        anchor = e->mark;
    }
    *start = anchor < cursor ? anchor : cursor;
    *end = anchor < cursor ? cursor : anchor;
    return true;
}

/* ---- Commands. ------------------------------------------------------------ */

static void forward_chars(emacs *e, long count)
{
    const size_t point = point_of(e);
    const long wanted = count;
    size_t at = point;
    for (; count > 0; --count) {
        size_t next;
        if (at >= text_length(e)) break;
        char_after(e, at, &next);
        at = next;
    }
    for (; count < 0; ++count) {
        size_t previous;
        if (at == 0) break;
        char_before(e, at, &previous);
        at = previous;
    }
    if (at == point) say(e, wanted > 0 ? "バッファの終端です" : "バッファの先頭です");
    set_point(e, at);
}

static void vertical(emacs *e, long delta)
{
    const size_t point = point_of(e), line = line_of(e, point), lines = line_count(e);
    if (!e->was_vertical) e->goal = column_of(e, point);
    long target = (long)line + delta;
    if (target < 0) target = 0;
    if (target >= (long)lines) target = (long)lines - 1;
    e->last_vertical = true;
    if ((size_t)target == line) {
        const size_t to = delta < 0 ? line_start(e, line) : line_end(e, line);
        if (to == point) say(e, delta < 0 ? "バッファの先頭です" : "バッファの終端です");
        set_point(e, to);
        return;
    }
    set_point(e, offset_at_column(e, (size_t)target, e->goal));
}

static void forward_words(emacs *e, long count)
{
    size_t at = point_of(e);
    for (; count > 0; --count) at = forward_word(e, at);
    for (; count < 0; ++count) at = backward_word(e, at);
    set_point(e, at);
}

static void kill_line(emacs *e, long count, bool given)
{
    const size_t point = point_of(e), line = line_of(e, point), lines = line_count(e);
    if (given && count == 0) {
        kill_range(e, line_start(e, line), point, true);
        return;
    }
    if (point >= text_length(e)) {
        say(e, "バッファの終端です");
        return;
    }
    size_t end;
    if (given && count > 0) {
        const size_t target = line + (size_t)count;
        end = target >= lines ? text_length(e) : line_start(e, target);
    } else {
        const size_t eol = line_end(e, line);
        bool blank = true;
        for (size_t at = point; at < eol && blank; ++at) {
            size_t next;
            const uint32_t code = char_after(e, at, &next);
            if (code != ' ' && code != '\t') blank = false;
        }
        end = blank ? (line + 1 < lines ? line_start(e, line + 1) : text_length(e)) : eol;
    }
    kill_range(e, point, end, false);
}

static void yank(emacs *e)
{
    if (e->options.clipboard && e->host.clipboard_get) {
        char *clip = e->host.clipboard_get(e->host.context);
        if (clip && *clip && (!e->ring_count || strcmp(clip, e->ring[0]))) push_ring(e, clip, strlen(clip));
        free(clip);
    }
    if (!e->ring_count) {
        say(e, "キルリングが空です");
        return;
    }
    const size_t point = point_of(e), length = strlen(e->ring[0]);
    edit(e, point, point, e->ring[0], length, point + length);
    set_mark(e, point);
    e->yank_start = point;
    e->yank_end = point + length;
    e->yank_index = 0;
    e->last_yank = true;
}

static void yank_pop(emacs *e)
{
    if (!e->after_yank || !e->ring_count) {
        say(e, "直前の操作が貼り付けではありません");
        return;
    }
    e->yank_index = (e->yank_index + 1) % e->ring_count;
    const char *text = e->ring[e->yank_index];
    const size_t length = strlen(text), start = e->yank_start;
    edit(e, start, e->yank_end, text, length, start + length);
    set_mark(e, start);
    e->yank_end = start + length;
    e->last_yank = true;
}

/* Swaps the text in [a, b) with the text in [b, c) and puts point after both. */
static void swap_ranges(emacs *e, size_t a, size_t b, size_t c)
{
    char *two = grab(e, a, c);
    char *swapped = two ? malloc(c - a + 1) : NULL;
    if (swapped) {
        memcpy(swapped, two + (b - a), c - b);
        memcpy(swapped + (c - b), two, b - a);
        edit(e, a, c, swapped, c - a, c);
    }
    free(two);
    free(swapped);
}

static void transpose_chars(emacs *e)
{
    const size_t point = point_of(e);
    if (point == 0) {
        say(e, "バッファの先頭です");
        return;
    }
    size_t a, b, c, next;
    if (point >= text_length(e) || char_after(e, point, &next) == '\n') {
        char_before(e, point, &b); /* The two characters before the end of the line. */
        if (b == 0) {
            say(e, "入れ替える文字がありません");
            return;
        }
        char_before(e, b, &a);
        c = point;
    } else {
        char_before(e, point, &a);
        b = point;
        char_after(e, point, &c);
    }
    swap_ranges(e, a, b, c);
}

static void transpose_words(emacs *e)
{
    const size_t point = point_of(e);
    const size_t start1 = backward_word(e, point), end1 = forward_word(e, start1);
    const size_t end2 = forward_word(e, end1), start2 = backward_word(e, end2);
    if (end2 <= end1 || start2 < end1 || end1 <= start1) {
        say(e, "入れ替える単語がありません");
        return;
    }
    char *first = grab(e, start1, end1), *between = grab(e, end1, start2), *second = grab(e, start2, end2);
    if (first && between && second) {
        const size_t a = end1 - start1, b = start2 - end1, c = end2 - start2;
        char *swapped = malloc(a + b + c + 1);
        if (swapped) {
            memcpy(swapped, second, c);
            memcpy(swapped + c, between, b);
            memcpy(swapped + c + b, first, a);
            edit(e, start1, end2, swapped, a + b + c, end2);
            free(swapped);
        }
    }
    free(first);
    free(between);
    free(second);
}

typedef enum { CASE_UPPER, CASE_LOWER, CASE_CAPITAL } case_kind;

static uint32_t change_case(uint32_t code, bool upper)
{
    if (upper) {
        if (code >= 'a' && code <= 'z') return code - 32;
        if (code >= 0xff41 && code <= 0xff5a) return code - 32;
    } else {
        if (code >= 'A' && code <= 'Z') return code + 32;
        if (code >= 0xff21 && code <= 0xff3a) return code + 32;
    }
    return code;
}

static void case_words(emacs *e, long count, case_kind kind)
{
    const size_t point = point_of(e);
    size_t end = point;
    for (long i = 0; i < count; ++i) end = forward_word(e, end);
    if (end == point) return;
    char *text = grab(e, point, end);
    char *out = text ? malloc((end - point) * 2 + 4) : NULL;
    if (out) {
        size_t used = 0, at = 0;
        bool in_word = false;
        while (at < end - point) {
            size_t size;
            uint32_t code = decode((const unsigned char *)text + at, end - point - at, &size);
            const bool word = word_class(code) != 0;
            const bool upper = kind == CASE_UPPER || (kind == CASE_CAPITAL && word && !in_word);
            if (word) code = change_case(code, upper);
            in_word = word;
            used += encode(code, out + used);
            at += size;
        }
        edit(e, point, end, out, used, point + used);
    }
    free(text);
    free(out);
}

static size_t skip_blanks_forward(const emacs *e, size_t at)
{
    size_t next;
    while (at < text_length(e)) {
        const uint32_t code = char_after(e, at, &next);
        if (code != ' ' && code != '\t') break;
        at = next;
    }
    return at;
}

static size_t skip_blanks_backward(const emacs *e, size_t at)
{
    size_t previous;
    while (at > 0) {
        const uint32_t code = char_before(e, at, &previous);
        if (code != ' ' && code != '\t') break;
        at = previous;
    }
    return at;
}

static void join_line(emacs *e)
{
    const size_t line = line_of(e, point_of(e));
    if (!line) {
        say(e, "バッファの先頭です");
        return;
    }
    const size_t previous_start = line_start(e, line - 1);
    const size_t start = skip_blanks_backward(e, line_end(e, line - 1));
    const size_t end = skip_blanks_forward(e, line_start(e, line));
    size_t next;
    const bool close = char_after(e, end, &next) == ')';
    const bool space = start > previous_start && !close && end < line_end(e, line);
    edit(e, start, end, " ", space ? 1 : 0, start);
}

static void open_line(emacs *e, long count)
{
    const size_t point = point_of(e);
    char *text = malloc((size_t)count + 1);
    if (!text) return;
    memset(text, '\n', (size_t)count);
    edit(e, point, point, text, (size_t)count, point);
    free(text);
}

static void newline_and_indent(emacs *e)
{
    const size_t point = point_of(e), line = line_of(e, point), first = line_start(e, line);
    size_t end = skip_blanks_forward(e, first);
    if (end > point) end = point;
    char *indent = grab(e, first, end);
    if (!indent) return;
    const size_t length = strlen(indent);
    char *text = malloc(length + 2);
    if (text) {
        text[0] = '\n';
        memcpy(text + 1, indent, length);
        edit(e, point, point, text, length + 1, point + length + 1);
        free(text);
    }
    free(indent);
}

static void insert_repeated(emacs *e, uint32_t code, long count)
{
    char one[4];
    const size_t size = encode(code, one);
    char *text = malloc(size * (size_t)count + 1);
    if (!text) return;
    for (long i = 0; i < count; ++i) memcpy(text + size * (size_t)i, one, size);
    const size_t point = point_of(e);
    edit(e, point, point, text, size * (size_t)count, point + size * (size_t)count);
    free(text);
}

static void undo_times(emacs *e, long count, bool redo)
{
    bool any = false;
    for (long i = 0; i < count; ++i) {
        if (!(redo ? e->host.redo(e->host.context) : e->host.undo(e->host.context))) break;
        any = true;
    }
    e->mark_valid = e->mark_active = false;
    if (!any) say(e, redo ? "これ以上やり直せません" : "これ以上元に戻せません");
}

static void set_mark_command(emacs *e)
{
    const size_t point = point_of(e);
    set_mark(e, point);
    e->mark_active = true;
    e->host.select(e->host.context, point, point);
    say(e, "マークをセットしました");
}

static void exchange_point_and_mark(emacs *e)
{
    if (!e->mark_valid) {
        say(e, "マークが設定されていません");
        return;
    }
    const size_t point = point_of(e), mark = e->mark;
    set_mark(e, point);
    e->mark_active = true;
    e->host.select(e->host.context, point, mark);
}

static void push_mark(emacs *e)
{
    if (!e->mark_active) set_mark(e, point_of(e));
}

static void kill_region(emacs *e, bool copy_only)
{
    size_t start, end;
    if (!region(e, &start, &end)) {
        say(e, "マークが設定されていません");
        return;
    }
    if (copy_only) {
        copy_range(e, start, end);
        e->mark_active = false;
        e->host.select(e->host.context, point_of(e), point_of(e));
    } else {
        kill_range(e, start, end, false);
    }
}

static void horizontal_space(emacs *e, bool one)
{
    const size_t point = point_of(e);
    const size_t start = skip_blanks_backward(e, point), end = skip_blanks_forward(e, point);
    edit(e, start, end, " ", one ? 1 : 0, start + (one ? 1 : 0));
}

static bool command(emacs *e, emacs_command which)
{
    return e->host.command && e->host.command(e->host.context, which);
}

static void keyboard_quit(emacs *e)
{
    deactivate(e);
    command(e, EMACS_CMD_CANCEL);
    say(e, "中断しました");
}

/* ---- Keys. ---------------------------------------------------------------- */

static void describe(const emacs_event *event, char *out, size_t capacity)
{
    char name[16] = "";
    size_t used = 0;
    if (event->mods & EMACS_CTRL) used += (size_t)snprintf(name + used, sizeof(name) - used, "C-");
    if (event->mods & EMACS_META) used += (size_t)snprintf(name + used, sizeof(name) - used, "M-");
    char base[8] = "?";
    if (event->code == ' ') snprintf(base, sizeof(base), "SPC");
    else if (event->code == EMACS_KEY_ESCAPE) snprintf(base, sizeof(base), "ESC");
    else if (event->code == EMACS_KEY_RETURN) snprintf(base, sizeof(base), "RET");
    else if (event->code == EMACS_KEY_BACKSPACE) snprintf(base, sizeof(base), "DEL");
    else if (event->code < 0x110000) base[encode(event->code, base)] = '\0';
    snprintf(out, capacity, "%s%s", name, base);
}

static void unbound(emacs *e, const char *prefix, const emacs_event *event)
{
    char key[24];
    describe(event, key, sizeof(key));
    snprintf(e->message, sizeof(e->message), "%s%s%s は割り当てられていません", prefix, *prefix ? " " : "", key);
}

static bool control_x(emacs *e, emacs_event event)
{
    const bool ctrl = event.mods & EMACS_CTRL, meta = event.mods & EMACS_META;
    if (meta) goto unknown;
    if (ctrl) {
        switch (event.code) {
        case 's': command(e, EMACS_CMD_SAVE); return true;
        case 'w': command(e, EMACS_CMD_SAVE_AS); return true;
        case 'f': command(e, EMACS_CMD_OPEN_FILE); return true;
        case 'x': exchange_point_and_mark(e); return true;
        case 'g': keyboard_quit(e); return true;
        default: goto unknown;
        }
    }
    switch (event.code) {
    case 'k': command(e, EMACS_CMD_CLOSE_TAB); return true;
    case 'b': command(e, EMACS_CMD_OPEN_FILE); return true;
    case 's': command(e, EMACS_CMD_SAVE); return true;
    case 'u': undo_times(e, 1, false); return true;
    case 'h': {
        set_mark(e, 0);
        e->mark_active = true;
        e->host.select(e->host.context, 0, text_length(e));
        return true;
    }
    case EMACS_KEY_RIGHT: command(e, EMACS_CMD_NEXT_TAB); return true;
    case EMACS_KEY_LEFT: command(e, EMACS_CMD_PREVIOUS_TAB); return true;
    default: break;
    }
unknown:
    unbound(e, "C-x", &event);
    return true;
}

/* Keys with Control. False for those that are not ours. */
static bool control_key(emacs *e, emacs_event event, long count)
{
    switch (event.code) {
    case 'f': forward_chars(e, count); return true;
    case 'b': forward_chars(e, -count); return true;
    case 'n': vertical(e, count); return true;
    case 'p': vertical(e, -count); return true;
    case 'a': set_point(e, line_start(e, line_of(e, point_of(e)))); return true;
    case 'e': set_point(e, line_end(e, line_of(e, point_of(e)))); return true;
    case 'v': {
        const size_t page = e->host.page_lines ? e->host.page_lines(e->host.context) : 20;
        vertical(e, (long)(page > 3 ? page - 2 : 1));
        return true;
    }
    case 'd': {
        deactivate(e);
        size_t point = point_of(e), next;
        if (point >= text_length(e)) { say(e, "バッファの終端です"); return true; }
        long remaining = count;
        size_t end = point;
        for (; remaining > 0 && end < text_length(e); --remaining) {
            char_after(e, end, &next);
            end = next;
        }
        edit(e, point, end, "", 0, point);
        return true;
    }
    case 'k': kill_line(e, count, e->arg_given); return true;
    case 'w': kill_region(e, false); return true;
    case 'y': yank(e); return true;
    case 't': deactivate(e); transpose_chars(e); return true;
    case 'o': deactivate(e); open_line(e, count); return true;
    case 'j': deactivate(e); newline_and_indent(e); return true;
    case 'g': keyboard_quit(e); return true;
    case 's': command(e, EMACS_CMD_FIND_FORWARD); return true;
    case 'r': command(e, EMACS_CMD_FIND_BACKWARD); return true;
    case ' ': case '@': set_mark_command(e); return true;
    case '/': case '_': undo_times(e, count, false); return true;
    case '?': undo_times(e, count, true); return true;
    case 'x': e->prefix = P_CTRL_X; snprintf(e->pending, sizeof(e->pending), "C-x"); return true;
    case 'u':
        e->prefix = P_ARGUMENT;
        e->arg = 4;
        e->arg_given = true;
        e->arg_digits = false;
        snprintf(e->pending, sizeof(e->pending), "C-u");
        return true;
    default: return false;
    }
}

static bool meta_key(emacs *e, emacs_event event, long count)
{
    if (event.code >= '0' && event.code <= '9') {
        e->prefix = P_ARGUMENT;
        e->arg = (long)(event.code - '0');
        e->arg_given = e->arg_digits = true;
        snprintf(e->pending, sizeof(e->pending), "C-u %ld", e->arg);
        return true;
    }
    switch (event.code) {
    case 'f': case EMACS_KEY_RIGHT: forward_words(e, count); return true;
    case 'b': case EMACS_KEY_LEFT: forward_words(e, -count); return true;
    case 'd': {
        const size_t point = point_of(e);
        size_t end = point;
        for (long i = 0; i < count; ++i) end = forward_word(e, end);
        kill_range(e, point, end, false);
        return true;
    }
    case EMACS_KEY_BACKSPACE: {
        const size_t point = point_of(e);
        size_t start = point;
        for (long i = 0; i < count; ++i) start = backward_word(e, start);
        kill_range(e, start, point, true);
        return true;
    }
    case 'w': kill_region(e, true); return true;
    case 'y': yank_pop(e); return true;
    case 'v': {
        const size_t page = e->host.page_lines ? e->host.page_lines(e->host.context) : 20;
        vertical(e, -(long)(page > 3 ? page - 2 : 1));
        return true;
    }
    case '<': push_mark(e); set_point(e, 0); return true;
    case '>': push_mark(e); set_point(e, text_length(e)); return true;
    case 'u': deactivate(e); case_words(e, count, CASE_UPPER); return true;
    case 'l': deactivate(e); case_words(e, count, CASE_LOWER); return true;
    case 'c': deactivate(e); case_words(e, count, CASE_CAPITAL); return true;
    case 't': deactivate(e); transpose_words(e); return true;
    case '%': command(e, EMACS_CMD_REPLACE); return true;
    case ';': command(e, EMACS_CMD_COMMENT); return true;
    case '\\': deactivate(e); horizontal_space(e, false); return true;
    case ' ': deactivate(e); horizontal_space(e, true); return true;
    case '^': deactivate(e); join_line(e); return true;
    case 'm': {
        const size_t line = line_of(e, point_of(e));
        set_point(e, skip_blanks_forward(e, line_start(e, line)));
        return true;
    }
    case 'g': e->prefix = P_META_G; snprintf(e->pending, sizeof(e->pending), "M-g"); return true;
    case 'x': say(e, "M-x は未対応です"); return true;
    default: return false;
    }
}

bool emacs_key(emacs *e, emacs_event event)
{
    e->message[0] = '\0';
    {
        size_t anchor, cursor;
        e->host.get_selection(e->host.context, &anchor, &cursor);
        if (e->mark_active && anchor != e->mark) e->mark_active = false; /* Moved by something else. */
    }
    e->was_vertical = e->last_vertical;
    e->last_vertical = false;
    const bool previous_kill = e->last_kill, previous_yank = e->last_yank;
    e->last_kill = e->last_yank = false;
    e->chain = previous_kill; /* A kill right after a kill joins it. */
    e->after_yank = previous_yank;

    long count = e->arg_given ? e->arg : 1;
    const prefix_kind prefix = e->prefix;
    bool taken = true;

    if (prefix == P_ARGUMENT) {
        const bool digit = event.code >= '0' && event.code <= '9' && !(event.mods & EMACS_CTRL);
        if (digit) {
            e->arg = e->arg_digits ? e->arg * 10 + (long)(event.code - '0') : (long)(event.code - '0');
            e->arg_digits = true;
            snprintf(e->pending, sizeof(e->pending), "C-u %ld", e->arg);
            e->last_kill = previous_kill;
            e->last_yank = previous_yank;
            return true;
        }
        if (event.code == 'u' && (event.mods & EMACS_CTRL) && !e->arg_digits) {
            e->arg *= 4;
            snprintf(e->pending, sizeof(e->pending), "C-u %ld", e->arg);
            e->last_kill = previous_kill;
            e->last_yank = previous_yank;
            return true;
        }
        e->prefix = P_NONE;
        count = e->arg;
    } else if (prefix != P_NONE) {
        e->prefix = P_NONE;
    }
    e->pending[0] = '\0';

    if (prefix == P_CTRL_X) {
        taken = control_x(e, event);
    } else if (prefix == P_META_G) {
        if (event.code == 'g' || event.code == EMACS_KEY_RETURN || (event.code >= '0' && event.code <= '9')) command(e, EMACS_CMD_GO_TO_LINE);
        else unbound(e, "M-g", &event);
    } else {
        if (prefix == P_ESCAPE) {
            if (event.code == EMACS_KEY_ESCAPE && !event.mods) {
                keyboard_quit(e);
                goto done;
            }
            event.mods |= EMACS_META;
        }
        const unsigned mods = event.mods & (EMACS_CTRL | EMACS_META);
        if (event.code == EMACS_KEY_ESCAPE && !mods) {
            if (!e->options.escape_is_meta) { taken = false; goto done; }
            e->prefix = P_ESCAPE;
            snprintf(e->pending, sizeof(e->pending), "ESC");
            goto done;
        }
        if (!mods) {
            switch (event.code) {
            case EMACS_KEY_LEFT: forward_chars(e, -count); break;
            case EMACS_KEY_RIGHT: forward_chars(e, count); break;
            case EMACS_KEY_UP: vertical(e, -count); break;
            case EMACS_KEY_DOWN: vertical(e, count); break;
            case EMACS_KEY_HOME: set_point(e, line_start(e, line_of(e, point_of(e)))); break;
            case EMACS_KEY_END: set_point(e, line_end(e, line_of(e, point_of(e)))); break;
            case EMACS_KEY_PAGE_UP: meta_key(e, (emacs_event){'v', EMACS_META}, 1); break;
            case EMACS_KEY_PAGE_DOWN: control_key(e, (emacs_event){'v', EMACS_CTRL}, 1); break;
            case EMACS_KEY_DELETE: control_key(e, (emacs_event){'d', EMACS_CTRL}, count); break;
            default:
                deactivate(e);
                if (event.code < 0x110000 && event.code >= 0x20 && e->arg_given) insert_repeated(e, event.code, count);
                else taken = false;
                break;
            }
        } else if (mods == EMACS_CTRL) {
            taken = control_key(e, event, count);
        } else if (mods == EMACS_META) {
            taken = meta_key(e, event, count);
        } else if (mods == (EMACS_CTRL | EMACS_META)) {
            if (event.code == '_' || event.code == '/') undo_times(e, count, true);
            else taken = false;
        }
        if (!taken && prefix == P_ESCAPE) unbound(e, "ESC", &event), taken = true;
    }
done:
    if (e->prefix == P_NONE) {
        e->arg_given = false;
        e->arg_digits = false;
        e->arg = 1;
    }
    return taken;
}

/* ---- Lifetime and status. ------------------------------------------------ */

emacs *emacs_create(const emacs_host *host)
{
    emacs *e = calloc(1, sizeof(*e));
    if (!e) return NULL;
    e->host = *host;
    e->options.clipboard = true;
    e->options.escape_is_meta = true;
    e->options.tab_width = 4;
    e->arg = 1;
    return e;
}

void emacs_destroy(emacs *e)
{
    if (!e) return;
    for (size_t i = 0; i < e->ring_count; ++i) free(e->ring[i]);
    free(e);
}

void emacs_reset(emacs *e)
{
    e->prefix = P_NONE;
    e->arg = 1;
    e->arg_given = e->arg_digits = false;
    e->mark_valid = e->mark_active = false;
    e->last_kill = e->last_yank = e->last_vertical = false;
    e->message[0] = e->pending[0] = '\0';
}

emacs_options *emacs_options_of(emacs *e) { return &e->options; }

size_t emacs_status(const emacs *e, char *out, size_t capacity)
{
    if (!capacity) return 0;
    if (e->prefix != P_NONE) snprintf(out, capacity, "%s-", e->pending);
    else snprintf(out, capacity, "%s", e->message);
    return strlen(out);
}

bool emacs_mark(const emacs *e, size_t *offset, bool *active)
{
    if (offset) *offset = e->mark;
    if (active) *active = e->mark_active;
    return e->mark_valid;
}
