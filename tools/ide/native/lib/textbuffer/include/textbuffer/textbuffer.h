#ifndef TEXTBUFFER_TEXTBUFFER_H
#define TEXTBUFFER_TEXTBUFFER_H

#include <stdbool.h>
#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* An editable UTF-8 text with a line index and undo history. Offsets are
 * bytes and lines are separated by '\n', counted from zero. Editing and line
 * lookups do not scan the whole text. Keep calls for one buffer on one
 * thread. */

typedef struct tb_buffer tb_buffer;

typedef enum {
    TB_OK,
    TB_INVALID_ARGUMENT,  /* A range outside the text or inside a code point. */
    TB_INVALID_UTF8,
    TB_OUT_OF_MEMORY
} tb_result;

bool tb_utf8_valid(const char *text, size_t length);

/* The text is copied. The new buffer is unmodified with no history. */
tb_result tb_create(const char *text, size_t length, tb_buffer **out);
void tb_destroy(tb_buffer *buffer);

size_t tb_length(const tb_buffer *buffer);
/* One more than the number of '\n' bytes. */
size_t tb_line_count(const tb_buffer *buffer);
/* The offset where a line begins, or the length for a line past the end. */
size_t tb_line_start(const tb_buffer *buffer, size_t line);
size_t tb_line_of(const tb_buffer *buffer, size_t offset);
/* Copies [start, end), clipped to the text. out receives no terminator. */
void tb_copy(const tb_buffer *buffer, size_t start, size_t end, char *out);

/* Searching compares bytes, so a UTF-8 needle only matches whole code points.
 * Ignoring case folds the ASCII letters only. An empty needle matches nothing. */
enum { TB_FIND_IGNORE_CASE = 1u << 0 };

/* The first match in a plain string, or SIZE_MAX. */
size_t tb_find_text(const char *text, size_t length, const char *needle, size_t needle_length,
                    unsigned flags);
/* The first match starting at or after from. Reads the buffer in pieces, so the
 * text is not copied as a whole. False when there is none. */
bool tb_find(const tb_buffer *buffer, size_t from, const char *needle, size_t needle_length, unsigned flags,
             size_t *start);
/* The last match ending at or before the offset. */
bool tb_find_backward(const tb_buffer *buffer, size_t before, const char *needle, size_t needle_length,
                      unsigned flags, size_t *start);

/* Replaces [start, end). A failure leaves the text and history unchanged.
 * Outside a group each call is one undo step. A run of adjacent insertions,
 * or of backward deletions, merges into one step. */
tb_result tb_replace(tb_buffer *buffer, size_t start, size_t end, const char *text, size_t length);

/* Replacements between begin and end undo as one step. Groups do not nest.
 * abort reverts the group's replacements and discards it. */
void tb_group_begin(tb_buffer *buffer);
void tb_group_end(tb_buffer *buffer);
void tb_group_abort(tb_buffer *buffer);
/* Starts a new undo step, for example after the caret moves. */
void tb_break_undo(tb_buffer *buffer);

/* Returns false with nothing to do. cursor receives the offset after the text
 * that was restored or reapplied. */
bool tb_undo(tb_buffer *buffer, size_t *cursor);
bool tb_redo(tb_buffer *buffer, size_t *cursor);

/* Forgets all steps and marks the text saved, for text that is not edited. */
void tb_clear_history(tb_buffer *buffer);

/* Undoing or redoing back to the saved state makes the buffer unmodified. */
void tb_mark_saved(tb_buffer *buffer);
/* No state counts as saved until the next tb_mark_saved. */
void tb_mark_unsaved(tb_buffer *buffer);
bool tb_modified(const tb_buffer *buffer);

#ifdef __cplusplus
}
#endif
#endif
