#ifndef IDE_APP_STATE_H
#define IDE_APP_STATE_H

/* What the parts of the application share: the types, the constants and the one
 * state they all work on. The functions behind it are in the files that name them. */

#include <ime/ime_macos.h>
#include <libcocoa/appearance.h>
#include <libcocoa/context_menu.h>
#include <libcocoa/input_view.h>
#include <libcocoa/interface.h>
#include <libcocoa/native.h>
#include <libcocoa/panels.h>
#include <libcocoa/pasteboard.h>
#include <libcocoa/text_input.h>
#include <libcocoa/watch.h>
#include <libcocoa/workspace.h>
#include <libcocoa/windows.h>
#include <filedialogbridge/macos.h>
#include <uisurface/macos.h>
#include <windowhost/macos.h>
#include <windowhost/macos_input.h>

#include <ImageIO/ImageIO.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <limits.h>
#include <sys/stat.h>
#include <sys/sysctl.h>
#include <sys/time.h>
#include <time.h>
#include <unistd.h>

#include "complete.h"
#include "emacs.h"
#include "disk.h"
#include "editor.h"
#include "findbar.h"
#include "search.h"
#include "vim.h"
#include "session.h"
#include "tabs.h"
#include "explorer.h"
#include "file.h"
#include "finder.h"
#include "fileops.h"
#include "pathset.h"
#include "palette.h"
#include "highlight.h"
#include "lsp.h"
#include "output.h"
#include "problems.h"
#include "rows.h"
#include "scrollbar.h"
#include "settings.h"
#include "theme.h"
#include "settings_window.h"
#include "task.h"
#include "watcher.h"


/* What to do once unsaved changes are out of the way. */
typedef enum {
    THEN_NOTHING, THEN_CLOSE_TAB, THEN_QUIT, THEN_RUN, THEN_CHECK
} next_action;

/* Where a drag started. */
typedef enum {
    IN_EDITOR, IN_PANEL, IN_TREE, ON_TREE_EDGE, ON_PANEL_EDGE, ON_TREE_BAR, ON_TAB, ON_TREE_ITEM, IN_NOTHING
} region;
enum { CURSOR_AREAS = 12 };

/* What the input box is for, and what the name box makes. */
enum { BOX_LINE, BOX_FILE, BOX_TEXT, BOX_NAME };
enum { NAME_NEW_FILE, NAME_NEW_FOLDER, NAME_RENAME };

/* Pane sizes the user can change by dragging their edges, and their limits. */
static const double PANEL_HEIGHT = 220, TREE_WIDTH = 200, MIN_PANEL = 60, MIN_TREE = 100,
                    MIN_EDITOR_WIDTH = 240, MIN_EDITOR_HEIGHT = 80, GRIP = 3, TAB_PADDING = 8,
                    DRAG_START = 4;   /* Less than this is still a click. */
static const double POPUP_WIDTH = 440, CHANGE_DELAY = 0.25,
                    DISK_DELAY = 0.1, /* Lets a program finish writing. */
                    KEEP_DELAY = 1.0, /* From a change to its backup, */
                    KEEP_PAUSE = 2.0, /* or after the last one for large texts. */
                    BLINK = 0.53;     /* How long the caret stays on or off. */
enum { POPUP_ROWS = 10, ANALYSIS_LIMIT = 1024 * 1024, KEEP_AT_ONCE_LIMIT = 4 * 1024 * 1024 };

typedef struct {
    tabs *tabs;
    tab *tab;                    /* The active one. */
    session *keep;               /* NULL when nothing is kept between starts. */
    libcocoa_watch *keep_timer;
    bool keep_failed;
    tab *kept_active;            /* The one shown when quitting began. */
    ide_settings settings;
    emacs *emacs;         /* The Emacs key handling, while the key bindings are Emacs'. */
    vim *vim;             /* The Vim key handling, while the key bindings are Vim's. */
    struct editor *vim_held;     /* The editor whose undo step Vim keeps open. */
    uint32_t vim_previous;       /* The last key typed in Insert mode, for jj and jk. */
    uint64_t vim_previous_at;    /* When, in milliseconds. */
    const ide_theme *theme;      /* Chosen by the settings and the appearance. */
    const char *settings_domain; /* NULL in measuring runs, which are not stored. */
    settings_window *preferences;
    wh_context *host;
    wh_window *window;
    wh_input *input;
    uisurface *surface;
    ime_runtime *runtime;
    ime_surface *ime_surface;
    ime_context *ime;

    watcher *watch;              /* Changes made by other programs. */
    libcocoa_watch *watch_source, *watch_timer;
    bool file_changed, folders_changed;
    int asking;                  /* An alert is waiting for an answer. */
    explorer *files;
    rows *list_painter;
    bool tree_shown;
    double tree_scroll, tree_scroll_x;
    scroll_area tree_bars;
    double tree_widest;          /* Of all rows, measured when they change. */
    bool tree_measured;
    scrollbar tree_dragged;      /* The bar held while dragging it. */
    double tree_grab;
    uic_item tree_current;
    uint64_t tabs_painted;       /* A hash of what the tab bar shows. */
    tab *saving;                 /* The tab to close once it is saved. */
    tab *dragged;                /* The tab held by the pointer, */
    double dragged_from;         /* where it was pressed, */
    bool reordering;             /* and whether it has been moved from there. */
    /* What the file list and status line last showed. */
    uint64_t tree_painted, status_painted;
    bool tree_dirty;
    char status[600];
    uisurface_rect status_area;
    bool status_visible;         /* Whether the last frame had a status line. */
    region drag;
    bool bar_held;               /* The drag is on a scroll bar of an editor. */
    double tree_width, panel_height; /* As chosen. A small window shows less. */
    double grabbed;                  /* From the pointer to the dragged edge. */
    wh_cursor_area cursors[CURSOR_AREAS];
    size_t cursor_count;

    lsp *server;
    bool server_failed;
    libcocoa_watch *change_timer;
    task *checker;               /* `reml check` after saving. */
    output_filter checker_filter;
    char *checker_output;
    size_t checker_length;
    uint64_t checker_version;

    completion *suggest;
    bool suggest_waiting;
    uisurface_rect popup;        /* Empty while not shown. */
    size_t popup_first;
    editor *panel;
    bool panel_shown, panel_active;
    task *job;
    output_filter filter;
    double job_started;
    const char *run_test;
#ifdef IDE_GAME_PREVIEW
    void *preview;
    libcocoa_ref preview_timer;
    libcocoa_watch *preview_watch;
    double preview_start;
    bool preview_focus, preview_test, preview_requested;
    uint64_t preview_tick;
    int32_t preview_position;
#endif
    const char *window_snapshot; /* Writes the whole window as a picture and quits. */
    char *snap_select;           /* Paths to select in the file list for it, comma separated. */
    bool snap_focus;             /* and whether the file list has the keys. */
    filedialogbridge_request *dialog;
    next_action after_dialog, queued;
    filedialogbridge_kind dialog_kind;
    const char *open_at_start;
    bool quit_confirmed;
    char title[1024];
    bool title_edited;

    search *find;
    findbar *bar;
    /* The input box: a line to go to, a file to open, or text to search for. */
    palette *box;
    palette_rect box_area;     /* Where its list is painted, or empty. */
    int box_mode;
    char *box_root;
    finder_files *box_files;
    bool box_truncated;
    size_t box_rank[100];
    size_t box_ranked;         /* How many of box_rank are listed. */
    task *box_job;
    char *box_searched;        /* The query the hits are for. */
    char **box_rows;           /* What is listed, and where each row goes. */
    char **box_paths;
    size_t *box_lines;
    size_t box_count, box_capacity;
    char box_partial[4096];    /* The unfinished line of the search's output. */
    size_t box_partial_length;
    bool box_skipping;         /* Past the end of a line that was too long. */
    double box_started;
    uint64_t bar_painted;        /* The surface its background was painted on. */
    /* What replacing everything reported, until something else happens. */
    char note[512];            /* What the last request to the server did, */
    uint64_t note_revision;    /* shown until the document changes. */
    uint64_t hover_revision;
    uint64_t asked_version;    /* The text a request was about. */
    char asked_name[128];      /* The name whose definition was asked for. */
    char find_message[48];
    uint64_t find_message_revision;

    /* The caret blinks while the editor has focus. */
    libcocoa_watch *blink_timer;
    bool caret_on;
    uint64_t caret_revision, caret_anchor, caret_cursor, caret_preedit;

    tab *menu_tab;               /* What a context menu acts on. */
    char *tree_sel;              /* The path the file list's commands act on. */
    pathset tree_set;            /* Everything selected in the file list. */
    char *tree_anchor;           /* Where a range of rows starts. */
    bool tree_focus;             /* Keys go to the file list, not the editor. */
    bool press_collapse, click_opens;
    pathset clip;                /* What was cut or copied in the file list. */
    bool clip_cut;
    int name_op;                 /* What the name box is for. */
    char *name_folder, *name_from;
    char *drag_path;             /* The row pressed in the file list. */
    double drag_y0;
    uic_item drop_item;          /* The folder under a dragged row. */
    bool drop_root;
    int drop_state;              /* 0 nowhere to drop, 1 it may land, 2 it may not. */
    char drop_name[256];         /* What the dragged row would land in. */
    double drag_x, drag_y;       /* The pointer while dragging a row. */
    double tab_float;            /* Where a dragged tab is drawn, in the bar. */
    char *menu_path;
    double menu_y;
    bool focused, type_test;
    int type_step, type_wait;
    void *text_client;

    int bench_total, bench_done, bench_presented, bench_pace_ms;
    double *edit_ms, *preedit_ms, *render_ms, *present_ms;
} app_state;

/* Parts of the file list used before they are defined. */
void tree_focus_set(app_state *app, bool focus);
bool tree_key(app_state *app, const wh_key *key);
void tree_clip(app_state *app, bool cut);
void menu_tree_paste(void *context);
void tree_select_all(app_state *app);

typedef struct { uisurface_rect tree, tabs, find, editor, status, panel; } layout;

#endif
