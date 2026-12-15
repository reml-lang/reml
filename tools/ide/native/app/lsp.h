#ifndef IDE_LSP_H
#define IDE_LSP_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* A language server client for one open document, driven by the main thread's
 * loop. Messages never block: output is queued and changes are held back while
 * the server is still analysing the previous one. */

typedef struct lsp lsp;

/* Zero based line and UTF-16 code unit, as the protocol counts. */
typedef struct { uint32_t line, character; } lsp_position;
typedef struct { lsp_position start, end; } lsp_range;

typedef struct {
    lsp_range range;
    int severity;          /* 1 error, 2 warning, 3 and above notes. */
    const char *message;
} lsp_diagnostic;

typedef struct { lsp_range range; const char *text; } lsp_edit;

typedef struct {
    const char *label;
    const char *filter;    /* What typed text is compared with. */
    const char *text;      /* What to insert. */
    bool has_range;        /* Otherwise it replaces the word being typed. */
    lsp_range range;
    const lsp_edit *extra; /* Further edits, such as adding an import. */
    size_t extra_count;
} lsp_item;

/* Strings are borrowed for the duration of the call. */
typedef struct {
    /* The latest diagnostics of the open document. */
    void (*diagnostics)(void *context, const lsp_diagnostic *list, size_t count);
    /* The answer to the latest completion request. */
    void (*completion)(void *context, const lsp_item *items, size_t count);
    /* The answer to the latest definition request: where it is in the open
     * document, or NULL when the server found none there. */
    void (*definition)(void *context, const lsp_range *where);
    /* 応答の文字列はコールバック中だけ有効。 */
    void (*hover)(void *context, const char *text);
    /* The answer to the latest formatting request. No edits means the text is
     * as it should be. answered is false when the server refused. */
    void (*formatting)(void *context, const lsp_edit *edits, size_t count, bool answered);
    /* The server stopped. The client does nothing afterwards. */
    void (*stopped)(void *context, const char *reason);
    void *context;
} lsp_callbacks;

/* Returns NULL and sets os_error when the server cannot start. */
lsp *lsp_start(const char *const *argv, const char *directory, const lsp_callbacks *callbacks,
               int *os_error);
void lsp_destroy(lsp *client);
bool lsp_alive(const lsp *client);

/* Opens a document, closing the previous one. The text is copied. */
void lsp_open(lsp *client, const char *path, const char *text, size_t length);
/* Replaces the open document's whole text. */
void lsp_change(lsp *client, const char *text, size_t length);
void lsp_close_document(lsp *client);
/* Asks for completion at a position in the latest text. */
void lsp_complete(lsp *client, lsp_position position);
/* Asks where the name at a position of the latest text is defined. */
void lsp_define(lsp *client, lsp_position position);
void lsp_hover(lsp *client, lsp_position position);
/* Asks how to format the latest text. */
void lsp_format(lsp *client, int indent);

/* The text with the edits made, terminated, which the caller frees. NULL when
 * they overlap or there is no memory. */
char *lsp_apply_edits(const char *text, size_t length, const lsp_edit *edits, size_t count,
                      size_t *out_length);
/* The name of ASCII letters, digits and underscores at or just before an offset
 * in a line, which is what the server looks names up by. */
bool lsp_name_at(const char *line, size_t length, size_t offset, size_t *start, size_t *end);
/* Where a whole name is in a line, preferring a position the server gave. That
 * may count bytes or UTF-16 units. SIZE_MAX without the name. */
size_t lsp_find_name(const char *line, size_t length, const char *name, size_t name_length,
                     uint32_t character);

/* Converts between a UTF-16 column and a byte offset within one line. */
size_t lsp_byte_of(const char *line, size_t length, uint32_t character);
uint32_t lsp_character_of(const char *line, size_t offset);

#endif
