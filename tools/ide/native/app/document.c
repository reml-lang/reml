#include "document.h"

#include <stdlib.h>
#include <string.h>

bool doc_init(document *doc, const char *text, size_t length)
{
    *doc = (document){0};
    return tb_create(text, length, &doc->buffer) == TB_OK;
}

void doc_free(document *doc)
{
    tb_destroy(doc->buffer);
    free(doc->preedit.bytes);
}

size_t doc_length(const document *doc) { return tb_length(doc->buffer); }

static void note_change(document *doc, size_t offset)
{
    if (offset < doc->changed_from) doc->changed_from = offset;
}

static bool copy_preedit(ime_string text, doc_text *out)
{
    char *bytes = malloc(text.length + 1);
    if (!bytes) return false;
    if (text.length) memcpy(bytes, text.text, text.length);
    bytes[text.length] = '\0';
    *out = (doc_text){bytes, text.length};
    return true;
}

ime_result doc_apply(document *doc, const ime_transaction *transaction)
{
    if (transaction->base_revision != doc->revision) return IME_STALE;
    document next = *doc;
    ime_result result = IME_OK;
    bool edited = false, marked = false;
    /* Each confirmed composition is its own undo step. */
    if (doc->composing && !doc->hold) tb_break_undo(doc->buffer);
    if (!doc->hold) tb_group_begin(doc->buffer);
    for (size_t i = 0; result == IME_OK && i < transaction->edit_count; ++i) {
        const ime_edit *edit = &transaction->edits[i];
        switch (edit->type) {
        case IME_EDIT_REPLACE: {
            const ime_range range = edit->data.replace.range;
            const ime_string text = edit->data.replace.text;
            const tb_result replaced = tb_replace(doc->buffer, (size_t)range.start, (size_t)range.end,
                                                  text.text, text.length);
            if (replaced != TB_OK) result = replaced == TB_OUT_OF_MEMORY ? IME_OUT_OF_MEMORY : IME_INVALID_ARGUMENT;
            else {
                edited = edited || range.start != range.end || text.length;
                note_change(&next, (size_t)range.start);
            }
            break;
        }
        case IME_EDIT_SET_SELECTION:
            next.selection = edit->data.selection;
            break;
        case IME_EDIT_SET_PREEDIT: {
            marked = true;
            if (next.composing) note_change(&next, (size_t)next.replacement.start);
            note_change(&next, (size_t)edit->data.preedit.replacement.start);
            const ime_preedit preedit = edit->data.preedit;
            doc_text text;
            if (!copy_preedit(preedit.text, &text)) {
                result = IME_OUT_OF_MEMORY;
                break;
            }
            if (next.preedit.bytes != doc->preedit.bytes) free(next.preedit.bytes);
            next.preedit = text;
            next.composing = true;
            next.replacement = preedit.replacement;
            next.preedit_selection = preedit.selection;
            next.preedit_selection_visible = preedit.selection_visible != 0;
            break;
        }
        case IME_EDIT_CLEAR_PREEDIT:
            marked = marked || next.composing;
            if (next.composing) note_change(&next, (size_t)next.replacement.start);
            if (next.preedit.bytes != doc->preedit.bytes) free(next.preedit.bytes);
            next.preedit = (doc_text){0};
            next.composing = false;
            break;
        default:
            result = IME_INVALID_ARGUMENT;
        }
    }
    const size_t length = tb_length(doc->buffer);
    if (result == IME_OK && (next.selection.anchor > length || next.selection.cursor > length ||
                             (next.composing && (next.replacement.start > next.replacement.end ||
                                                 next.replacement.end > length)))) {
        result = IME_INVALID_ARGUMENT;
    }
    if (result != IME_OK) {
        if (!doc->hold) tb_group_abort(doc->buffer);
        if (next.preedit.bytes != doc->preedit.bytes) free(next.preedit.bytes);
        return result;
    }
    if (!doc->hold) tb_group_end(doc->buffer);
    if (doc->composing && edited && !doc->hold) tb_break_undo(doc->buffer);
    if (edited || next.selection.anchor != doc->selection.anchor || next.selection.cursor != doc->selection.cursor) {
        ++next.revision;
    }
    if (edited || marked) ++next.text_version;
    if (edited) ++next.committed_version;
    if (next.preedit.bytes != doc->preedit.bytes) free(doc->preedit.bytes);
    *doc = next;
    return IME_OK;
}

ime_result doc_replace(document *doc, ime_range range, const char *text, size_t length)
{
    const uint64_t cursor = range.start + length;
    const ime_edit edits[] = {
        {.type = IME_EDIT_REPLACE, .data.replace = {range, {text, length}}},
        {.type = IME_EDIT_SET_SELECTION, .data.selection = {cursor, cursor}},
    };
    const ime_transaction transaction = {doc->revision, edits, 2};
    return doc_apply(doc, &transaction);
}

void doc_select(document *doc, uint64_t anchor, uint64_t cursor)
{
    const size_t length = doc_length(doc);
    if (anchor > length || cursor > length ||
        (anchor == doc->selection.anchor && cursor == doc->selection.cursor)) return;
    doc->selection = (ime_selection){anchor, cursor};
    ++doc->revision;
    if (!doc->hold) tb_break_undo(doc->buffer);
}

void doc_hold(document *doc, bool on)
{
    if (doc->hold == on) return;
    if (on) {
        tb_break_undo(doc->buffer);
        tb_group_begin(doc->buffer);
    } else {
        tb_group_end(doc->buffer);
        tb_break_undo(doc->buffer);
    }
    doc->hold = on;
}

static bool history(document *doc, bool (*move)(tb_buffer *, size_t *))
{
    size_t cursor;
    if (doc->composing || !move(doc->buffer, &cursor)) return false;
    doc->selection = (ime_selection){cursor, cursor};
    ++doc->revision;
    ++doc->text_version;
    ++doc->committed_version;
    doc->changed_from = 0;
    return true;
}

bool doc_undo(document *doc) { return history(doc, tb_undo); }
bool doc_redo(document *doc) { return history(doc, tb_redo); }

/* Visible text is the buffer with [replacement) swapped for the preedit. */

size_t doc_visible_length(const document *doc)
{
    const size_t length = doc_length(doc);
    if (!doc->composing) return length;
    return length - (size_t)(doc->replacement.end - doc->replacement.start) + doc->preedit.length;
}

void doc_visible_copy(const document *doc, size_t start, size_t end, char *out)
{
    if (!doc->composing) {
        tb_copy(doc->buffer, start, end, out);
        return;
    }
    const size_t from = (size_t)doc->replacement.start, mark_end = from + doc->preedit.length;
    if (start < from) {
        const size_t stop = end < from ? end : from;
        tb_copy(doc->buffer, start, stop, out);
        out += stop - start;
        start = stop;
    }
    if (start < end && start < mark_end) {
        const size_t stop = end < mark_end ? end : mark_end;
        memcpy(out, doc->preedit.bytes + (start - from), stop - start);
        out += stop - start;
        start = stop;
    }
    if (start < end) {
        const size_t shift = (size_t)doc->replacement.end;
        tb_copy(doc->buffer, shift + (start - mark_end), shift + (end - mark_end), out);
    }
}

typedef struct { size_t first, removed, inserted; } mark_lines;

static mark_lines marked_lines(const document *doc)
{
    mark_lines lines = {tb_line_of(doc->buffer, (size_t)doc->replacement.start), 0, 0};
    lines.removed = tb_line_of(doc->buffer, (size_t)doc->replacement.end) - lines.first;
    for (size_t i = 0; i < doc->preedit.length; ++i) lines.inserted += doc->preedit.bytes[i] == '\n';
    return lines;
}

size_t doc_line_count(const document *doc)
{
    const size_t count = tb_line_count(doc->buffer);
    if (!doc->composing) return count;
    const mark_lines mark = marked_lines(doc);
    return count - mark.removed + mark.inserted;
}

size_t doc_line_start(const document *doc, size_t line)
{
    if (!doc->composing) return tb_line_start(doc->buffer, line);
    if (line >= doc_line_count(doc)) return doc_visible_length(doc);
    const mark_lines mark = marked_lines(doc);
    const size_t from = (size_t)doc->replacement.start;
    if (line <= mark.first) return tb_line_start(doc->buffer, line);
    if (line <= mark.first + mark.inserted) {
        size_t remaining = line - mark.first;
        for (size_t i = 0;; ++i) {
            if (doc->preedit.bytes[i] == '\n' && --remaining == 0) return from + i + 1;
        }
    }
    return tb_line_start(doc->buffer, line - mark.inserted + mark.removed) -
           (size_t)doc->replacement.end + from + doc->preedit.length;
}

size_t doc_line_end(const document *doc, size_t line)
{
    return line + 1 < doc_line_count(doc) ? doc_line_start(doc, line + 1) - 1 : doc_visible_length(doc);
}

size_t doc_line_of(const document *doc, size_t offset)
{
    if (!doc->composing) return tb_line_of(doc->buffer, offset);
    size_t low = 0, high = doc_line_count(doc);
    while (high - low > 1) {
        const size_t middle = low + (high - low) / 2;
        if (doc_line_start(doc, middle) <= offset) low = middle;
        else high = middle;
    }
    return low;
}
