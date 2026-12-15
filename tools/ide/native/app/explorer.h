#ifndef IDE_EXPLORER_H
#define IDE_EXPLORER_H

#include <uicomponents/tree.h>

#include <stdbool.h>
#include <stddef.h>

/* The files below one folder, read as folders are opened. Names starting with
 * a dot are left out. */

typedef struct explorer explorer;

explorer *explorer_create(void);
void explorer_destroy(explorer *files);
/* Shows a folder. False when it cannot be read. */
bool explorer_set_root(explorer *files, const char *path);
const char *explorer_root(const explorer *files); /* NULL without one. */
uic_tree *explorer_tree(explorer *files);
/* Opens or closes a folder, reading it when it opens. */
void explorer_toggle(explorer *files, uic_item item);
/* Reads the open folders again, keeping them open. */
void explorer_refresh(explorer *files);
/* The root and the open folders below it, parents first. The caller frees the
 * paths and the list. */
char **explorer_open_folders(const explorer *files, size_t *count);
/* The absolute path of an item, which the caller frees. */
char *explorer_path(const explorer *files, uic_item item);
/* The item for a path below the root, if its folders are open. */
uic_item explorer_find(explorer *files, const char *path);
/* Opens the folders leading to a file below the root and returns its item. */
uic_item explorer_reveal(explorer *files, const char *path);

#endif
