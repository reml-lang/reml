#define _DARWIN_C_SOURCE
#include "watcher.h"

#include <pathwatch/pathwatch.h>

#include <stdlib.h>
#include <string.h>

typedef struct { char *path; pathwatch_id id; } target;

struct watcher {
    pathwatch *paths;
    target file;
    target folders[WATCHED_FOLDERS];
    size_t count;
};

watcher *watcher_create(void)
{
    watcher *watch = calloc(1, sizeof(*watch));
    if (watch && pathwatch_create(&watch->paths) != PATHWATCH_OK) {
        free(watch);
        return NULL;
    }
    return watch;
}

static void drop(watcher *watch, target *item)
{
    if (item->id) pathwatch_remove(watch->paths, item->id);
    free(item->path);
    *item = (target){0};
}

static target add(watcher *watch, const char *path)
{
    target item = {strdup(path), 0};
    if (item.path) pathwatch_add(watch->paths, item.path, &item.id);
    return item;
}

void watcher_destroy(watcher *watch)
{
    if (!watch) return;
    drop(watch, &watch->file);
    for (size_t i = 0; i < watch->count; ++i) drop(watch, &watch->folders[i]);
    pathwatch_destroy(watch->paths);
    free(watch);
}

int watcher_descriptor(const watcher *watch) { return pathwatch_descriptor(watch->paths); }

/* An unchanged path keeps its watch, so a change not yet read is not lost. */
static bool kept(const target *item, const char *path)
{
    return item->id && item->path && !strcmp(item->path, path);
}

void watcher_set_file(watcher *watch, const char *path)
{
    if (path && kept(&watch->file, path)) return;
    drop(watch, &watch->file);
    if (path) watch->file = add(watch, path);
}

void watcher_set_folders(watcher *watch, char *const *paths, size_t count)
{
    if (count > WATCHED_FOLDERS) count = WATCHED_FOLDERS;
    target next[WATCHED_FOLDERS];
    for (size_t i = 0; i < count; ++i) {
        next[i] = (target){0};
        for (size_t old = 0; paths[i] && old < watch->count; ++old) {
            if (!kept(&watch->folders[old], paths[i])) continue;
            next[i] = watch->folders[old];
            watch->folders[old] = (target){0};
            break;
        }
        if (!next[i].id && paths[i]) next[i] = add(watch, paths[i]);
    }
    for (size_t old = 0; old < watch->count; ++old) drop(watch, &watch->folders[old]);
    memcpy(watch->folders, next, count * sizeof(*next));
    watch->count = count;
}

void watcher_read(watcher *watch, bool *file, bool *folders)
{
    pathwatch_event events[16];
    size_t count;
    do {
        count = pathwatch_read(watch->paths, events, 16);
        for (size_t i = 0; i < count; ++i) {
            if (events[i].id == watch->file.id) *file = true;
            else *folders = true;
        }
    } while (count == 16);
}
