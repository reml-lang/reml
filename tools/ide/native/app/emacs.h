#ifndef IDE_EMACS_H
#define IDE_EMACS_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* The Emacs key bindings, as a state machine that knows nothing of windows:
 * it reads and changes the text through the host, keeps the mark, the kill
 * ring and the prefix keys (C-x, ESC, C-u), and asks the host for what only
 * the application can do (saving, finding). Offsets are bytes of UTF-8 text. */

typedef enum {
    EMACS_CMD_SAVE, EMACS_CMD_SAVE_AS, EMACS_CMD_OPEN_FILE, EMACS_CMD_CLOSE_TAB, EMACS_CMD_FIND_FORWARD,
    EMACS_CMD_FIND_BACKWARD, EMACS_CMD_REPLACE, EMACS_CMD_GO_TO_LINE, EMACS_CMD_COMMENT, EMACS_CMD_NEXT_TAB,
    EMACS_CMD_PREVIOUS_TAB, EMACS_CMD_CANCEL
} emacs_command;

typedef struct {
    void *context;
    size_t (*length)(void *context);
    size_t (*line_count)(void *context); /* A final line break starts one more, empty line. */
    size_t (*line_start)(void *context, size_t line);
    size_t (*line_end)(void *context, size_t line);
    size_t (*line_of)(void *context, size_t offset);
    void (*copy)(void *context, size_t start, size_t end, char *out);
    void (*replace)(void *context, size_t start, size_t end, const char *text, size_t length);
    void (*get_selection)(void *context, size_t *anchor, size_t *cursor);
    void (*select)(void *context, size_t anchor, size_t cursor);
    bool (*undo)(void *context);
    bool (*redo)(void *context);
    size_t (*page_lines)(void *context);
    char *(*clipboard_get)(void *context); /* malloc'ed, or NULL */
    void (*clipboard_set)(void *context, const char *text, size_t length);
    bool (*command)(void *context, emacs_command command);
} emacs_host;

enum { EMACS_CTRL = 1, EMACS_META = 2 };
/* Keys that are not characters. */
enum {
    EMACS_KEY_ESCAPE = 0x110001, EMACS_KEY_RETURN, EMACS_KEY_BACKSPACE, EMACS_KEY_DELETE, EMACS_KEY_TAB,
    EMACS_KEY_LEFT, EMACS_KEY_RIGHT, EMACS_KEY_UP, EMACS_KEY_DOWN, EMACS_KEY_HOME, EMACS_KEY_END,
    EMACS_KEY_PAGE_UP, EMACS_KEY_PAGE_DOWN
};

/* A letter is lower case: C-F arrives as 'f' with EMACS_CTRL. */
typedef struct { uint32_t code; unsigned mods; } emacs_event;

typedef struct {
    bool clipboard;       /* Kills and copies go to the system clipboard, and it is yanked from. */
    bool escape_is_meta;  /* ESC followed by a key is that key with Meta. */
    unsigned tab_width;
} emacs_options;

typedef struct emacs emacs;
emacs *emacs_create(const emacs_host *host);
void emacs_destroy(emacs *e);
/* Forgets prefixes and the active mark, as when the document changes. */
void emacs_reset(emacs *e);
emacs_options *emacs_options_of(emacs *e);

/* True when the key was taken. A plain character is left to the editor (which
 * inserts it), so that the input method keeps it. */
bool emacs_key(emacs *e, emacs_event event);

/* The pending prefix (such as "C-x-") or the last message. Returns its length. */
size_t emacs_status(const emacs *e, char *out, size_t capacity);
bool emacs_mark(const emacs *e, size_t *offset, bool *active);

#endif
