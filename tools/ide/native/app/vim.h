#ifndef IDE_VIM_H
#define IDE_VIM_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* The key handling of Vim as a state machine. It knows neither the window nor
 * the editor: it reads and changes the text through a host, so tests drive it
 * with a plain string and compare it with the real Vim. Offsets are bytes of
 * UTF-8 text with '\n' line breaks. A text that ends with a line break has no
 * extra last line, as in Vim. */

typedef struct vim vim;

typedef enum { VIM_NORMAL, VIM_INSERT, VIM_VISUAL, VIM_VISUAL_LINE, VIM_COMMAND } vim_mode;

/* Keys are Unicode code points. Control keys are the code point & 0x1f, so
 * Escape is 0x1b and Return is '\r'. */
enum {
    VIM_KEY_ESCAPE = 0x1b, VIM_KEY_RETURN = '\r', VIM_KEY_BACKSPACE = 0x7f, VIM_KEY_TAB = '\t',
    VIM_KEY_LEFT = 0x110001, VIM_KEY_RIGHT, VIM_KEY_UP, VIM_KEY_DOWN
};

typedef struct {
    void *context;
    size_t (*length)(void *context);
    size_t (*line_count)(void *context);
    size_t (*line_start)(void *context, size_t line);
    /* The offset of the line break, or of the end of the text. */
    size_t (*line_end)(void *context, size_t line);
    size_t (*line_of)(void *context, size_t offset);
    void (*copy)(void *context, size_t start, size_t end, char *out);
    void (*replace)(void *context, size_t start, size_t end, const char *text, size_t length);
    void (*get_selection)(void *context, size_t *anchor, size_t *cursor);
    void (*select)(void *context, size_t anchor, size_t cursor);
    /* Changes between begin and end are one undo step. */
    void (*undo_begin)(void *context);
    void (*undo_end)(void *context);
    bool (*undo)(void *context);
    bool (*redo)(void *context);
    /* A copy that the caller frees, or NULL. Both are optional. */
    char *(*clipboard_get)(void *context);
    void (*clipboard_set)(void *context, const char *text, size_t length);
    /* An Ex command it does not know, such as "w" or "q". True when handled. */
    bool (*command)(void *context, const char *line);
} vim_host;

typedef struct {
    bool ignorecase, smartcase;
    bool clipboard;   /* Yanks and deletes also go to the clipboard, and p reads it. */
    bool autoindent;  /* o, O and cc keep the indentation. */
    bool expandtab;
    int shiftwidth, tabstop;
} vim_options;

vim *vim_create(const vim_host *host);
void vim_destroy(vim *v);
vim_options *vim_options_of(vim *v);

/* True when the key was used. In Insert mode only Escape is, so that the
 * editor takes the typed text. */
bool vim_key(vim *v, uint32_t key);
/* Text that an input method committed, for the argument of f, t or r and for
 * the command line. */
void vim_text(vim *v, const char *text, size_t length);
/* Whether the next typed text is for Vim: an argument is awaited, or the
 * command line is open. */
bool vim_wants_text(const vim *v);
/* Goes back to Normal mode, for example after another file was shown. */
void vim_reset(vim *v);

/* Whether the last key failed, as a motion that goes nowhere does. Vim then
 * throws away the keys that were already typed, which the tests copy. */
bool vim_failed(const vim *v);

vim_mode vim_mode_of(const vim *v);
size_t vim_cursor(const vim *v);
/* The last message, such as an error, until the next key. */
const char *vim_message(const vim *v);
/* The line for the status area: the mode, the keys waiting, the command line. */
size_t vim_status(const vim *v, char *out, size_t capacity);

#endif
