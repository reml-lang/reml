/* What the parts of the Windows application share. */
#ifndef IDE_WIN32_APP_H
#define IDE_WIN32_APP_H

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <commctrl.h>

#include "complete.h"
#include "editor.h"
#include "explorer.h"
#include "finder.h"
#include "emacs.h"
#include "lsp.h"
#include "output.h"
#include "pathset.h"
#include "platform.h"
#include "platform_win32.h"
#include "problems.h"
#include "rows.h"
#include "scrollbar.h"
#include "search.h"
#include "session.h"
#include "settings.h"
#include "tabs.h"
#include "task.h"
#include "theme.h"
#include "vim.h"
#include "watcher.h"

#include <ime/ime.h>
#include <ime/ime_win32.h>
#include <filedialogbridge/windows.h>
#include <windowhost/input.h>
#include <windowhost/win32.h>

enum { TREE_WIDTH = 230, BOX_ROWS = 12, BOX_HIT_LIMIT = 500 };
enum { BOX_NONE, BOX_NAME, BOX_FILE, BOX_TEXT, BOX_LINE };
enum { FIND_CASE = 2 }; /* The index of the button that is a check box. */
enum { SPLIT_NONE, SPLIT_TREE, SPLIT_PANEL };
enum { NAME_NEW_FILE, NAME_NEW_FOLDER, NAME_RENAME };

/* The input box: one field, a list under it and a line of status. */
typedef struct {
    int mode;                      /* BOX_NONE while hidden. */
    editor *field;
    uint64_t seen_version;         /* The field's text the rows answer to. */
    char status[200];
    char **rows;                   /* What is listed. */
    size_t count, capacity, selected, first;
    uisurface_rect area, list;     /* Where it was painted. */
    int name_op;
    char *folder, *from;           /* For BOX_NAME. */
    char *root;                    /* The folder searched. */
    finder_files *files;
    bool truncated;
    char **paths;                  /* For text search: each row's file and line. */
    size_t *lines;
    char *phrase;                  /* The text being searched for. */
    size_t next_file;
    platform_timer *search;
} input_box;

typedef struct {
    tabs *tabs;
    tab *tab;                      /* The one shown. */
    editor *panel;                 /* The output of a command, below the document. */
    bool panel_shown, panel_pointer; /* panel_pointer: the press began in it. */
    double panel_top;              /* Where it starts, or past the window without one. */
    task *job;
    output_filter filter;
    ULONGLONG job_started;
    lsp *server;
    bool server_failed;
    platform_timer *change_timer;
    completion *suggest;           /* The completion list. */
    bool suggest_waiting;          /* The server's answer is awaited. */
    uisurface_rect popup;          /* Where the list is shown; empty without one. */
    size_t popup_first;
    char note[512];                /* What the last request did, */
    uint64_t note_revision;        /* shown until the document changes. */
    uint64_t hover_revision;
    uint64_t asked_version;        /* The text a request was about. */
    char asked_name[128];          /* The name whose definition was asked for. */
    task *checker;                 /* `reml check` after saving. */
    output_filter checker_filter;
    char *checker_output;
    size_t checker_length;
    uint64_t checker_version;
    session *keep;                 /* What is kept for the next start; NULL for none. */
    platform_timer *keep_timer;
    explorer *files;               /* The folder shown in the file list. */
    watcher *watch;
    platform_timer *watch_timer;
    bool tree_shown, tree_focus;   /* tree_focus: the list has the keys. */
    bool tree_press;               /* The press began in the list. */
    bool box_drawn;                /* The box was over the document when last painted. */
    double tree_scroll;
    double left;                   /* The width the list takes, as last painted. */
    char *tree_sel, *tree_anchor;  /* The focused path and where a range starts. */
    pathset tree_set, clip;
    bool clip_cut;
    input_box box;
    rows *list_painter;
    const ide_theme *theme;
    tab *dragged;                  /* A tab held by the pointer. */
    double grabbed, drag_from;
    bool reordering;
    uisurface *surface;
    wh_window *window;
    wh_input *input;
    platform_timer *blink;
    ime_runtime *runtime;
    ime_surface *ime_surface;
    ime_context *ime;
    filedialogbridge_request *dialog;
    int after_dialog;              /* next_action */
    int dialog_kind;               /* filedialogbridge_kind */
    int asking;                    /* A question is on the screen. */
    int answer;                    /* >= 0: answers without asking. */
    bool focused, caret_on;
    bool closing;
    bool title_modified;
    char title[PATH_MAX + 64];

    ide_settings settings;
    const char *settings_domain;   /* NULL: nothing is read or saved. */
    HWND preferences;              /* The settings window while it is open. */
    HMENU menubar;
    int menu_pick;                 /* >= 0: a scripted choice from the next context menu. */
    char menu_shown[1024];         /* What the last context menu listed. */
    char *menu_path;               /* The file the context menu is about. */
    tab *menu_tab;
    ULONGLONG clicked_at;          /* For double and triple clicks, */
    double clicked_x, clicked_y;   /* which the window does not count. */
    unsigned clicks;

    search *find;
    bool find_shown, find_replacing, find_match_case, find_press;
    int find_focus;                /* 0: the document, 1: the query, 2: the replacement. */
    editor *find_field[2];
    uisurface_rect find_area;
    char find_message[64];
    uint64_t find_message_revision, find_seen;

    vim *vim;
    emacs *emacs;
    editor *vim_held;              /* Whose changes are being held as one undo step. */
    uint32_t vim_previous;         /* The last key typed in Insert mode, for jj and jk. */
    ULONGLONG vim_previous_at;
    int held_key;                  /* Of a scripted run. */
    struct accessibility *access;  /* NULL without UI Automation. */

    double tree_wanted, panel_wanted; /* The sizes chosen for the list and the output. */
    int split;                     /* The edge being dragged: SPLIT_*. */
    bool split_moved;              /* It moved, so the release is not a click. */
    double split_from, strip_top, strip_height;

    double tree_scroll_x, tree_wide; /* Sideways, and the widest row seen. */
    scroll_area tree_bars;
    scrollbar tree_thumb;          /* The bar being dragged. */
    bool tree_thumb_held;
    double tree_grab;
    char *drag_path;               /* The row pressed, which may be dragged. */
    bool dragging, press_opens, press_collapses;
    double drag_x, drag_y, drag_from_y;
    char *drop_path;               /* The folder under a dragged row. */
    bool drop_allowed;
} app_state;

/* main.c */
void paint(app_state *app);
void relayout(app_state *app);
editor *focused_editor(app_state *app);   /* The one the keys and the IME reach. */
void focus_changed(app_state *app);       /* After that one changed. */
void end_composition(app_state *app);
void hold_caret(app_state *app);
void edited(app_state *app);
void say(app_state *app, const char *what);
void dismiss(app_state *app);
bool busy(const app_state *app);          /* A question or a dialog is up. */
long ask(app_state *app, const char *title, const char *detail, const char *const *buttons, size_t count);
bool activate(app_state *app, tab *which);
void show_document(app_state *app);
void open_path(app_state *app, const char *path);
/* A key as if pressed, without Vim or Emacs: what menus run. */
bool app_key(app_state *app, unsigned modifiers, unsigned vk);
bool app_command(app_state *app, wh_command command);
void close_tab(app_state *app, tab *which);
tab *new_tab(app_state *app);
void save_current(app_state *app, bool as);
void reload_current(app_state *app);
void check_current(app_state *app);       /* The check of the saved file. */
void apply_settings(app_state *app, ide_settings settings);
void restyle(app_state *app);
bool is_reml(const app_state *app);

/* commands.c */
bool commands_key(app_state *app, const wh_key *key);
void menus_install(app_state *app);
void menus_update(app_state *app, HMENU menu);   /* Before a menu opens. */
void menu_invoke(app_state *app, unsigned id);
unsigned menu_find_id(const char *label);        /* 0 without one. */
void context_menu(app_state *app, const wh_pointer *pointer);
void next_problem(app_state *app);
void zoom(app_state *app, int direction);

/* findbar.c */
void find_open(app_state *app, bool replacing);
void find_close(app_state *app);
void find_step(app_state *app, bool backward);
void find_use_selection(app_state *app);
double find_height(const app_state *app);
void find_paint(app_state *app, uisurface_rect area);
void find_changed(app_state *app);               /* After the query may have changed. */
bool find_command(app_state *app, wh_command command, bool extend);
void find_pointer(app_state *app, const wh_pointer *pointer);
void find_destroy(app_state *app);
/* Where a button or a field was painted. False past the last button, or for a
 * field that is not shown. */
bool find_button(int index, uisurface_rect *area, const char **name);
bool find_field_area(const app_state *app, int which, uisurface_rect *area);
void find_press_button(app_state *app, int index);

/* keys.c: Vim and Emacs */
void keys_settings_changed(app_state *app);
void keys_document_changed(app_state *app);
void keys_focus(app_state *app, bool focused);
void keys_prepare_editor(app_state *app, editor *ed);
bool keys_handle(app_state *app, const wh_key *key);
bool keys_char(app_state *app, uint32_t code);
size_t keys_status(app_state *app, char *out, size_t capacity);
void keys_destroy(app_state *app);

/* settings_ui.c */
void settings_show(app_state *app);
void settings_refresh(app_state *app);           /* After a change made elsewhere. */

/* dark.c: the parts Windows draws */
void dark_apply(app_state *app);                  /* After the appearance or the theme changed. */
void dark_settings(app_state *app);               /* After the settings window was made. */
bool dark_message(HWND window, UINT message, WPARAM wparam, LPARAM lparam, LRESULT *result);
bool dark_settings_message(HWND window, UINT message, WPARAM wparam, LPARAM lparam, LRESULT *result);

/* tree.c */
void tree_open_folder(app_state *app, const char *path);
void tree_focus_set(app_state *app, bool focus);
void tree_show_current(app_state *app);   /* The open document's place in the list. */
void tree_refresh(app_state *app);
void tree_watch(app_state *app);
void tree_paint(app_state *app, uisurface_rect area);
void tree_pointer(app_state *app, const wh_pointer *pointer);
void tree_wheel(app_state *app, const wh_scroll *scroll);
bool tree_on_key(app_state *app, const wh_key *key);
bool tree_command(app_state *app, wh_command command);
void tree_new(app_state *app, int op);
void tree_drag_end(app_state *app);
/* What a UI Automation client asks of a row. */
void tree_access(app_state *app, const char *path, int action);

/* accessibility.c, or nothing where the bridge is not built. */
#ifdef IDE_ACCESSIBILITY
void access_start(app_state *app);
void access_stop(app_state *app);
void access_changed(app_state *app);      /* After a repaint. */
void access_status(app_state *app, char *out, size_t capacity);
#else
static inline void access_start(app_state *app) { (void)app; }
static inline void access_stop(app_state *app) { (void)app; }
static inline void access_changed(app_state *app) { (void)app; }
#endif
const char *tree_name_problem(const app_state *app, const char *name);
void tree_name_commit(app_state *app, int op, const char *folder, const char *from, const char *name);

/* box.c */
void box_open_name(app_state *app, int op, const char *folder, const char *from, const char *initial);
void box_open_files(app_state *app);
void box_open_text(app_state *app);
void box_open_line(app_state *app);
void box_close(app_state *app);
void box_changed(app_state *app);         /* After the field's text may have changed. */
bool box_command(app_state *app, wh_command command, bool extend);
void box_pointer(app_state *app, const wh_pointer *pointer);
void box_wheel(app_state *app, const wh_scroll *scroll);
void box_paint(app_state *app, uisurface_rect within);
void box_destroy(app_state *app);

#endif
