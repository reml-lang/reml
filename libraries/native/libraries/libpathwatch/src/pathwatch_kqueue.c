#define _DARWIN_C_SOURCE
#include "pathwatch/pathwatch.h"

#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <string.h>
#include <sys/event.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <unistd.h>

/* kqueue reports on open files, not names. Each watch therefore listens to the
 * path itself and to the folder holding it, and compares what the path names
 * after either one reports. Watches share these open files by path. */

typedef struct node {
    struct node *next;
    char *path;
    int descriptor; /* -1 while the path is missing. */
    dev_t device;
    ino_t inode;
    size_t users;
    bool fired;
} node;

typedef struct {
    bool exists;
    dev_t device;
    ino_t inode;
    off_t size;
    struct timespec modified;
} snapshot;

typedef struct watch {
    struct watch *next;
    pathwatch_id id;
    node *self, *folder;
    snapshot seen;
    bool pending;
} watch;

struct pathwatch {
    int queue;
    node *nodes;
    watch *watches;
    pathwatch_id last_id;
};

static snapshot look(const char *path)
{
    struct stat info;
    if (stat(path, &info)) return (snapshot){0};
    return (snapshot){true, info.st_dev, info.st_ino, info.st_size, info.st_mtimespec};
}

static bool same(snapshot a, snapshot b)
{
    if (a.exists != b.exists) return false;
    return !a.exists || (a.device == b.device && a.inode == b.inode && a.size == b.size &&
                         a.modified.tv_sec == b.modified.tv_sec && a.modified.tv_nsec == b.modified.tv_nsec);
}

/* Makes the node listen to whatever its path names now. */
static bool open_node(pathwatch *watcher, node *item)
{
    struct stat info;
    const bool exists = !stat(item->path, &info);
    if (item->descriptor >= 0) {
        if (exists && info.st_dev == item->device && info.st_ino == item->inode) return true;
        close(item->descriptor); /* This also removes its events. */
        item->descriptor = -1;
    }
    if (!exists) return true;
    const int descriptor = open(item->path, O_EVTONLY | O_CLOEXEC | O_NONBLOCK);
    if (descriptor < 0) return errno == ENOENT;
    struct kevent change;
    EV_SET(&change, descriptor, EVFILT_VNODE, EV_ADD | EV_CLEAR,
           NOTE_WRITE | NOTE_EXTEND | NOTE_ATTRIB | NOTE_LINK | NOTE_RENAME | NOTE_DELETE | NOTE_REVOKE,
           0, item);
    if (fstat(descriptor, &info) || kevent(watcher->queue, &change, 1, NULL, 0, NULL)) {
        const int error = errno;
        close(descriptor);
        errno = error;
        return false;
    }
    item->descriptor = descriptor;
    item->device = info.st_dev;
    item->inode = info.st_ino;
    return true;
}

static void release_node(pathwatch *watcher, node *item)
{
    if (!item || --item->users) return;
    for (node **at = &watcher->nodes; *at; at = &(*at)->next) {
        if (*at != item) continue;
        *at = item->next;
        break;
    }
    if (item->descriptor >= 0) close(item->descriptor);
    free(item->path);
    free(item);
}

static pathwatch_status acquire_node(pathwatch *watcher, const char *path, size_t length, node **out)
{
    node *item = watcher->nodes;
    while (item && (strlen(item->path) != length || memcmp(item->path, path, length))) item = item->next;
    if (item) {
        ++item->users;
        *out = item;
        return open_node(watcher, item) ? PATHWATCH_OK : PATHWATCH_SYSTEM_ERROR;
    }
    item = calloc(1, sizeof(*item));
    if (item) item->path = strndup(path, length);
    if (!item || !item->path) {
        free(item);
        return PATHWATCH_NO_MEMORY;
    }
    item->descriptor = -1;
    item->users = 1;
    item->next = watcher->nodes;
    watcher->nodes = item;
    *out = item;
    return open_node(watcher, item) ? PATHWATCH_OK : PATHWATCH_SYSTEM_ERROR;
}

pathwatch_status pathwatch_create(pathwatch **watcher)
{
    if (!watcher) return PATHWATCH_INVALID_ARGUMENT;
    *watcher = NULL;
    pathwatch *made = calloc(1, sizeof(*made));
    if (!made) return PATHWATCH_NO_MEMORY;
    made->queue = kqueue();
    if (made->queue < 0 || fcntl(made->queue, F_SETFD, FD_CLOEXEC)) {
        const int error = errno;
        if (made->queue >= 0) close(made->queue);
        free(made);
        errno = error;
        return PATHWATCH_SYSTEM_ERROR;
    }
    *watcher = made;
    return PATHWATCH_OK;
}

void pathwatch_destroy(pathwatch *watcher)
{
    if (!watcher) return;
    while (watcher->watches) pathwatch_remove(watcher, watcher->watches->id);
    close(watcher->queue);
    free(watcher);
}

int pathwatch_descriptor(const pathwatch *watcher) { return watcher ? watcher->queue : -1; }

/* The length of the folder part: "/a/b" gives "/a", "b" gives ".". */
static size_t folder_length(const char *path, size_t length)
{
    while (length && path[length - 1] != '/') --length;
    while (length > 1 && path[length - 1] == '/') --length;
    return length;
}

pathwatch_status pathwatch_add(pathwatch *watcher, const char *path, pathwatch_id *id)
{
    if (id) *id = 0;
    if (!watcher || !path || !*path || !id) return PATHWATCH_INVALID_ARGUMENT;
    size_t length = strlen(path);
    while (length > 1 && path[length - 1] == '/') --length;
    const size_t folder = folder_length(path, length);

    watch *made = calloc(1, sizeof(*made));
    if (!made) return PATHWATCH_NO_MEMORY;
    pathwatch_status status = acquire_node(watcher, folder ? path : ".", folder ? folder : 1, &made->folder);
    if (status == PATHWATCH_OK && made->folder->descriptor < 0) {
        errno = ENOENT;
        status = PATHWATCH_SYSTEM_ERROR;
    }
    if (status == PATHWATCH_OK) status = acquire_node(watcher, path, length, &made->self);
    if (status != PATHWATCH_OK) {
        const int error = errno;
        release_node(watcher, made->self);
        release_node(watcher, made->folder);
        free(made);
        errno = error;
        return status;
    }
    /* Taken after the files are open, so no change falls in between. */
    made->seen = look(made->self->path);
    made->id = ++watcher->last_id;
    made->next = watcher->watches;
    watcher->watches = made;
    *id = made->id;
    return PATHWATCH_OK;
}

void pathwatch_remove(pathwatch *watcher, pathwatch_id id)
{
    if (!watcher) return;
    for (watch **at = &watcher->watches; *at; at = &(*at)->next) {
        watch *item = *at;
        if (item->id != id) continue;
        *at = item->next;
        release_node(watcher, item->self);
        release_node(watcher, item->folder);
        free(item);
        return;
    }
}

/* Marks the watches that the queued events concern. */
static void collect(pathwatch *watcher)
{
    struct kevent events[32];
    const struct timespec none = {0, 0};
    int count;
    do {
        count = kevent(watcher->queue, NULL, 0, events, 32, &none);
        for (int i = 0; i < count; ++i) ((node *)events[i].udata)->fired = true;
    } while (count == 32);
    for (watch *item = watcher->watches; item; item = item->next) {
        if (item->self->fired || item->folder->fired) item->pending = true;
    }
    for (node *item = watcher->nodes; item; item = item->next) item->fired = false;
}

size_t pathwatch_read(pathwatch *watcher, pathwatch_event *events, size_t capacity)
{
    if (!watcher || !events) return 0;
    collect(watcher);
    size_t count = 0;
    for (watch *item = watcher->watches; item && count < capacity; item = item->next) {
        if (!item->pending) continue;
        item->pending = false;
        /* Follow replaced or recreated files before looking at them. */
        open_node(watcher, item->folder);
        open_node(watcher, item->self);
        const snapshot now = look(item->self->path);
        if (same(now, item->seen)) continue;
        item->seen = now;
        events[count++] = (pathwatch_event){item->id, now.exists};
    }
    return count;
}
