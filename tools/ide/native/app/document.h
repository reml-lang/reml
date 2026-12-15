#ifndef IDE_DOCUMENT_H
#define IDE_DOCUMENT_H

#include <ime/ime_types.h>
#include <textbuffer/textbuffer.h>

/* A text buffer with its selection and the IME's preedit. Committed offsets
 * index the buffer. Visible offsets include the preedit in its place. */

typedef struct { char *bytes; size_t length; } doc_text;

typedef struct {
    tb_buffer *buffer;
    ime_selection selection;
    uint64_t revision;           /* Committed text or selection changes. */
    uint64_t text_version;       /* Visible text changes, preedit included. */
    uint64_t committed_version;  /* Committed text changes. */
    size_t changed_from;         /* The first offset changed since taken. */
    bool composing;
    bool hold;                   /* One undo step is open; edits join it. */
    doc_text preedit;
    ime_range replacement;       /* Committed range hidden by the preedit. */
    ime_selection preedit_selection;
    bool preedit_selection_visible;
} document;

bool doc_init(document *doc, const char *text, size_t length);
void doc_free(document *doc);

size_t doc_length(const document *doc);
/* All edits apply or none do, as one undo step. */
ime_result doc_apply(document *doc, const ime_transaction *transaction);
ime_result doc_replace(document *doc, ime_range range, const char *text, size_t length);
void doc_select(document *doc, uint64_t anchor, uint64_t cursor);
/* Edits between hold on and off undo as one step, whatever calls make them. */
void doc_hold(document *doc, bool on);
bool doc_undo(document *doc);
bool doc_redo(document *doc);

size_t doc_visible_length(const document *doc);
void doc_visible_copy(const document *doc, size_t start, size_t end, char *out);
size_t doc_line_count(const document *doc);
size_t doc_line_start(const document *doc, size_t line);
/* Excludes the line break. */
size_t doc_line_end(const document *doc, size_t line);
size_t doc_line_of(const document *doc, size_t offset);

#endif
