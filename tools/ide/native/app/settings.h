#ifndef IDE_SETTINGS_H
#define IDE_SETTINGS_H

#include <stdbool.h>
#include <stddef.h>

typedef enum { MODE_SYSTEM, MODE_LIGHT, MODE_DARK } ide_mode;

/* How keys edit: the usual way, or as in Vim. */
enum { KEYMAP_STANDARD, KEYMAP_VIM, KEYMAP_EMACS };
/* What Insert mode takes for Escape besides Escape itself. */
enum { VIM_ESCAPE_NONE, VIM_ESCAPE_JJ, VIM_ESCAPE_JK };

enum { TOOL_PATH_LIMIT = 1024, FONT_NAME_LIMIT = 128, FONT_SIZE_MIN = 8, FONT_SIZE_MAX = 48,
       LINE_PERCENT_MIN = 100, LINE_PERCENT_MAX = 250,
       REPEAT_DELAY_MIN = 100, REPEAT_DELAY_MAX = 2000,
       REPEAT_INTERVAL_MIN = 10, REPEAT_INTERVAL_MAX = 500,
       INDENT_MIN = 1, INDENT_MAX = 8 };

/* Which features run and how the editor looks. Kept in the user's
 * preferences. */
typedef struct {
    bool analysis;  /* Language server, check after saving, and underlines. */
    bool highlight; /* Colouring of Reml source. */

    /* Font families, empty for the system's. */
    char mono_font[FONT_NAME_LIMIT], standard_font[FONT_NAME_LIMIT];
    bool proportional;  /* The editor uses the standard font. */
    bool ligatures;
    int font_size;
    int line_percent;   /* Line height as a percentage of the size. */
    ide_mode mode;
    int theme;

    bool line_numbers;
    int indent_width;    /* Spaces that Tab and indenting put in. */
    int keymap;          /* KEYMAP_STANDARD, KEYMAP_VIM or KEYMAP_EMACS. */
    bool vim_ime;        /* In Vim's Normal mode the input source is the ASCII one. */
    bool vim_clipboard;  /* Yanks and deletes also go to the system clipboard. */
    int vim_escape;      /* What Insert mode also takes for Escape: VIM_ESCAPE_*. */
    bool emacs_clipboard;    /* Kills and copies also go to the system clipboard, and yanks read it. */
    bool emacs_option_meta;  /* The Option key is Meta. */
    bool emacs_escape_meta;  /* ESC followed by a key is that key with Meta. */
    bool auto_indent;    /* A line break indents by the brackets around it. */
    /* Where the tools are, empty for the built-in default. The frontend is also
     * the language server and what reml runs for checking and running. */
    char reml_path[TOOL_PATH_LIMIT], frontend_path[TOOL_PATH_LIMIT];
    bool own_repeat;     /* Held keys repeat by the times below, not the system's. */
    int repeat_delay;    /* Milliseconds before the first repeat. */
    int repeat_interval; /* Milliseconds between repeats. */
} ide_settings;

/* What is used for everything not stored. */
ide_settings settings_default(void);
ide_settings settings_load(const char *domain);
bool settings_save(const char *domain, const ide_settings *settings);

/* The sizes of text the settings offer, smallest first. */
const int *settings_font_sizes(size_t *count);
/* The size one step bigger (1), one step smaller (-1) or the default (0) from a
 * size, which need not be one of the offered. It stops at the ends. */
int settings_font_step(int current, int direction);

/* A length in logical units, such as the width of a pane. The fallback is
 * returned when nothing usable is stored. */
double settings_load_length(const char *domain, const char *name, double fallback);
bool settings_save_length(const char *domain, const char *name, double length);

#endif
