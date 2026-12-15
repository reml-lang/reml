#ifndef IDE_WATCHER_H
#define IDE_WATCHER_H

#include <stdbool.h>
#include <stddef.h>

/* Watches the open file and the folders shown in the file list. */

enum { WATCHED_FOLDERS = 96 }; /* Each uses a file descriptor. */

typedef struct watcher watcher;

watcher *watcher_create(void);
void watcher_destroy(watcher *watch);
int watcher_descriptor(const watcher *watch); /* Readable after changes. */
/* NULL for none. */
void watcher_set_file(watcher *watch, const char *path);
/* Folders past the limit are not watched. */
void watcher_set_folders(watcher *watch, char *const *paths, size_t count);
/* Reads pending changes, adding to what the flags already say. */
void watcher_read(watcher *watch, bool *file, bool *folders);

#endif
