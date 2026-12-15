#include <textbuffer/textbuffer.h>

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

static bool text_is(const tb_buffer *buffer, const char *expected, size_t length)
{
    if (tb_length(buffer) != length) return false;
    char *copy = malloc(length + 1);
    tb_copy(buffer, 0, length, copy);
    const bool same = !length || !memcmp(copy, expected, length);
    free(copy);
    return same;
}

static void basics(void)
{
    tb_buffer *buffer;
    CHECK(tb_create("\xff", 1, &buffer) == TB_INVALID_UTF8 && !buffer);
    CHECK(tb_create("ab\n日本\n", 10, &buffer) == TB_OK);
    CHECK(tb_line_count(buffer) == 3 && !tb_modified(buffer));
    CHECK(tb_line_start(buffer, 1) == 3 && tb_line_start(buffer, 2) == 10 && tb_line_start(buffer, 9) == 10);
    CHECK(tb_line_of(buffer, 2) == 0 && tb_line_of(buffer, 3) == 1 && tb_line_of(buffer, 10) == 2);
    CHECK(tb_replace(buffer, 4, 4, "x", 1) == TB_INVALID_ARGUMENT); /* Inside a code point. */
    CHECK(tb_replace(buffer, 0, 11, "", 0) == TB_INVALID_ARGUMENT);
    CHECK(tb_replace(buffer, 0, 0, "\xc0\x80", 2) == TB_INVALID_UTF8);

    /* Typing merges into one step and so does a run of backspaces. */
    CHECK(tb_replace(buffer, 2, 2, "c", 1) == TB_OK && tb_replace(buffer, 3, 3, "d", 1) == TB_OK);
    CHECK(tb_modified(buffer) && text_is(buffer, "abcd\n日本\n", 12));
    size_t cursor;
    CHECK(tb_undo(buffer, &cursor) && cursor == 2 && !tb_modified(buffer));
    CHECK(!tb_undo(buffer, &cursor));
    CHECK(tb_redo(buffer, &cursor) && cursor == 4 && tb_modified(buffer));
    tb_mark_saved(buffer);
    CHECK(tb_replace(buffer, 3, 4, "", 0) == TB_OK && tb_replace(buffer, 2, 3, "", 0) == TB_OK);
    CHECK(tb_modified(buffer));
    CHECK(tb_undo(buffer, &cursor) && cursor == 4 && !tb_modified(buffer));
    CHECK(text_is(buffer, "abcd\n日本\n", 12));
    tb_mark_unsaved(buffer);
    CHECK(tb_modified(buffer));
    tb_mark_saved(buffer);
    CHECK(!tb_modified(buffer));

    /* A new edit drops the redo history. */
    CHECK(tb_replace(buffer, 0, 0, "z", 1) == TB_OK && !tb_redo(buffer, &cursor));

    /* Groups undo as one step, and abort leaves no trace. */
    tb_group_begin(buffer);
    CHECK(tb_replace(buffer, 0, 1, "", 0) == TB_OK && tb_replace(buffer, 0, 4, "q", 1) == TB_OK);
    tb_group_end(buffer);
    CHECK(text_is(buffer, "q\n日本\n", 9));
    CHECK(tb_undo(buffer, &cursor) && text_is(buffer, "zabcd\n日本\n", 13));
    tb_group_begin(buffer);
    CHECK(tb_replace(buffer, 0, 5, "", 0) == TB_OK);
    tb_group_abort(buffer);
    CHECK(text_is(buffer, "zabcd\n日本\n", 13));
    tb_clear_history(buffer);
    CHECK(!tb_modified(buffer) && !tb_undo(buffer, NULL) && !tb_redo(buffer, NULL));
    tb_destroy(buffer);
}

/* Compares random edits, history and line lookups against a flat string. */
typedef struct { char *bytes; size_t length; } flat;

static flat flat_splice(flat source, size_t start, size_t end, const char *text, size_t length)
{
    flat out = {malloc(source.length - (end - start) + length + 1), source.length - (end - start) + length};
    memcpy(out.bytes, source.bytes, start);
    memcpy(out.bytes + start, text, length);
    memcpy(out.bytes + start + length, source.bytes + end, source.length - end);
    return out;
}

static size_t boundary(flat text, size_t offset)
{
    while (offset < text.length && ((unsigned char)text.bytes[offset] & 0xc0) == 0x80) ++offset;
    return offset;
}

static void compare(const tb_buffer *buffer, flat expected)
{
    CHECK(text_is(buffer, expected.bytes, expected.length));
    size_t lines = 1;
    for (size_t i = 0; i < expected.length; ++i) lines += expected.bytes[i] == '\n';
    CHECK(tb_line_count(buffer) == lines);
    const size_t offset = expected.length ? (size_t)rand() % (expected.length + 1) : 0;
    size_t line = 0, start = 0;
    for (size_t i = 0; i < offset; ++i) {
        if (expected.bytes[i] == '\n') {
            ++line;
            start = i + 1;
        }
    }
    CHECK(tb_line_of(buffer, offset) == line && tb_line_start(buffer, line) == start);
    char slice[64];
    const size_t size = expected.length - offset < sizeof(slice) ? expected.length - offset : sizeof(slice);
    tb_copy(buffer, offset, offset + size, slice);
    CHECK(!size || !memcmp(slice, expected.bytes + offset, size));
}

static void random_edits(void)
{
    static const char *pieces[] = {"", "a", "\n", "日本語", "😀", "let x = 1\n", "     "};
    static char large[9000];
    for (size_t i = 0; i < sizeof(large); ++i) large[i] = i % 71 == 70 ? '\n' : 'x';
    srand(1);
    flat states[401];
    states[0] = (flat){malloc(sizeof(large)), sizeof(large)};
    memcpy(states[0].bytes, large, sizeof(large));
    tb_buffer *buffer;
    CHECK(tb_create(large, sizeof(large), &buffer) == TB_OK);
    size_t count = 0;
    for (int i = 0; i < 400; ++i) {
        const flat now = states[count];
        size_t start = boundary(now, (size_t)rand() % (now.length + 1));
        size_t span = (size_t)rand() % (i % 17 == 0 ? 5000 : 6);
        size_t end = boundary(now, start + span > now.length ? now.length : start + span);
        const char *text = i % 23 == 0 ? large : pieces[rand() % 7];
        const size_t length = i % 23 == 0 ? (size_t)rand() % sizeof(large) : strlen(text);
        if (start == end && !length) continue;
        tb_break_undo(buffer);
        CHECK(tb_replace(buffer, start, end, text, length) == TB_OK);
        states[count + 1] = flat_splice(now, start, end, text, length);
        compare(buffer, states[++count]);
    }
    for (size_t i = count; i > 0; --i) {
        CHECK(tb_undo(buffer, NULL));
        compare(buffer, states[i - 1]);
    }
    CHECK(!tb_modified(buffer));
    for (size_t i = 1; i <= count; ++i) {
        CHECK(tb_redo(buffer, NULL));
        compare(buffer, states[i]);
    }
    for (size_t i = 0; i <= count; ++i) free(states[i].bytes);
    tb_destroy(buffer);
}

/* Compares every position with a plain scan, over a buffer of many chunks. */
static void searching(void)
{
    static char text[40000];
    srand(7);
    for (size_t i = 0; i < sizeof(text); ++i) text[i] = "abAB\n"[rand() % 5];
    memcpy(text + 8189, "NEEDLE", 6); /* Across a window edge. */
    memcpy(text + 30000, "needle", 6);
    tb_buffer *buffer;
    CHECK(tb_create(text, sizeof(text), &buffer) == TB_OK);
    size_t at;
    CHECK(tb_find(buffer, 0, "NEEDLE", 6, 0, &at) && at == 8189);
    CHECK(tb_find(buffer, 8190, "needle", 6, TB_FIND_IGNORE_CASE, &at) && at == 30000);
    CHECK(!tb_find(buffer, 8190, "NEEDLE", 6, 0, &at));
    CHECK(tb_find_backward(buffer, sizeof(text), "needle", 6, TB_FIND_IGNORE_CASE, &at) && at == 30000);
    CHECK(tb_find_backward(buffer, 30005, "needle", 6, TB_FIND_IGNORE_CASE, &at) && at == 8189);
    CHECK(!tb_find_backward(buffer, 8194, "needle", 6, TB_FIND_IGNORE_CASE, &at));
    CHECK(!tb_find(buffer, 0, "", 0, 0, &at));
    CHECK(tb_find_text("abc", 3, "abcd", 4, 0) == SIZE_MAX);
    CHECK(tb_find_text("x日本語", 10, "本", 3, TB_FIND_IGNORE_CASE) == 4);

    /* A needle longer than a window. */
    CHECK(tb_find(buffer, 0, text + 100, 9000, 0, &at) && at == 100);

    for (int round = 0; round < 200; ++round) {
        const size_t length = 1 + (size_t)rand() % 12, from = (size_t)rand() % sizeof(text);
        const char *needle = text + (size_t)rand() % (sizeof(text) - length);
        const unsigned flags = round % 2 ? TB_FIND_IGNORE_CASE : 0;
        size_t expected = tb_find_text(text + from, sizeof(text) - from, needle, length, flags);
        if (expected != SIZE_MAX) expected += from;
        CHECK((tb_find(buffer, from, needle, length, flags, &at) ? at : SIZE_MAX) == expected);
        expected = SIZE_MAX;
        for (size_t i = 0; i + length <= from; ++i) {
            if (tb_find_text(text + i, length, needle, length, flags) == 0) expected = i;
        }
        CHECK((tb_find_backward(buffer, from, needle, length, flags, &at) ? at : SIZE_MAX) == expected);
    }
    tb_destroy(buffer);
}

int main(void)
{
    searching();
    basics();
    random_edits();
    return EXIT_SUCCESS;
}
