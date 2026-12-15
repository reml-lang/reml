#ifndef IDE_TREE_MODEL_H
#define IDE_TREE_MODEL_H

#include "pathset.h"

#include <stdbool.h>
#include <stddef.h>

/* The rules of the file list that need neither the window nor the screen: what a
 * key does, what a command acts on and where something may be moved. */

/* "folder/name", with one slash even when the folder is "/". The caller frees it. */
char *join_path(const char *folder, const char *name);
/* The last component of a path. */
const char *base_name(const char *path);

/* What the keys act on: the selected paths that exist, without those inside
 * another selected folder; when nothing is selected, the focused path. */
void tree_roots(const pathset *selected, const char *focus, pathset *roots);

/* Whether a file or folder may be moved into a folder: not where it already is,
 * not into itself, and not over something with the same name. */
bool tree_may_move_into(const char *from, const char *folder);

/* The words of the confirmation before putting paths in the Trash. */
void tree_delete_text(const pathset *roots, char *title, size_t title_size, char *detail, size_t detail_size);

typedef enum {
    TREE_PASS,        /* Not for the list: left to the menus. */
    TREE_SWALLOW,     /* Taken, but nothing to do, so that it does not edit the document. */
    TREE_GO,          /* Focus a row; with extend, select the rows from the anchor to it. */
    TREE_TOGGLE,      /* Open the focused folder, or close it. */
    TREE_OPEN_FILE,   /* Open the focused file in the editor. */
    TREE_RENAME,
    TREE_DELETE,
    TREE_UNSELECT,    /* Keep only the focused row selected. */
    TREE_LEAVE        /* Give the keys back to the editor. */
} tree_do;

typedef struct {
    tree_do what;
    long row;     /* For TREE_GO. The caller keeps it inside the list. */
    bool extend;
} tree_action;

/* Where the focus is and what is around it. */
typedef struct {
    long here;         /* The focused row, or -1 when nothing is. */
    long count;        /* Rows shown. */
    long page;         /* Rows a page key moves over. */
    bool has_item;     /* There is a focused row. */
    bool is_folder, is_open;
    long parent_row;   /* The row of the folder it is in, or -1. */
    bool has_child;    /* An open folder that has entries. */
    size_t selected;   /* How many rows are selected. */
} tree_cursor;

enum {
    TREE_KEY_RETURN = 36, TREE_KEY_TAB = 48, TREE_KEY_SPACE = 49, TREE_KEY_BACKSPACE = 51,
    TREE_KEY_ESCAPE = 53, TREE_KEY_ENTER = 76, TREE_KEY_HOME = 115, TREE_KEY_PAGE_UP = 116,
    TREE_KEY_FORWARD_DELETE = 117, TREE_KEY_END = 119, TREE_KEY_PAGE_DOWN = 121,
    TREE_KEY_LEFT = 123, TREE_KEY_RIGHT = 124, TREE_KEY_DOWN = 125, TREE_KEY_UP = 126
};

/* What a key does while the list has the keys. shift is the Shift key, and other
 * is any of Command, Control and Option; with command only Command is held. */
tree_action tree_key_action(unsigned native_code, bool shift, bool other, bool command, const tree_cursor *at);

#endif
