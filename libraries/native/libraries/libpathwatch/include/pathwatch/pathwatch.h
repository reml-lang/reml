#ifndef PATHWATCH_PATHWATCH_H
#define PATHWATCH_PATHWATCH_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Tells when what a path names has changed. A watch follows the path rather
 * than one file, so it keeps working when a file is replaced by renaming
 * another over it, or is removed and created again.
 *
 * Nothing here runs a thread or an event loop. The host waits for the
 * descriptor to become readable and then calls pathwatch_read. A watcher is
 * used from one thread at a time. */

typedef struct pathwatch pathwatch;
typedef uint64_t pathwatch_id; /* Zero is never a watch. */

typedef enum {
    PATHWATCH_OK,
    PATHWATCH_INVALID_ARGUMENT,
    PATHWATCH_NO_MEMORY,
    PATHWATCH_SYSTEM_ERROR /* errno describes it. */
} pathwatch_status;

typedef struct {
    pathwatch_id id;
    bool exists; /* Whether the path names something now. */
} pathwatch_event;

/* On success the caller owns *watcher. It is NULL on failure. */
pathwatch_status pathwatch_create(pathwatch **watcher);
/* Closes every watch and the descriptor. NULL is ignored. */
void pathwatch_destroy(pathwatch *watcher);
/* Readable while changes wait to be read. The watcher owns it. On Windows
 * there is none (-1): the host calls pathwatch_read from time to time. */
int pathwatch_descriptor(const pathwatch *watcher);

/* Watches a file or a folder. The path is copied. It may be missing as long as
 * the folder holding it exists. A folder reports entries being added, removed
 * or renamed, not changes to the contents of its files. Moving or removing a
 * folder above the holding one is not noticed. */
pathwatch_status pathwatch_add(pathwatch *watcher, const char *path, pathwatch_id *id);
/* Unknown ids are ignored. */
void pathwatch_remove(pathwatch *watcher, pathwatch_id id);

/* Without waiting, stores the watches whose paths changed since they were last
 * reported, each at most once, and returns how many. A change means another
 * file at the path, another size or modification time, or the path appearing
 * or disappearing. Call again when the result equals capacity. */
size_t pathwatch_read(pathwatch *watcher, pathwatch_event *events, size_t capacity);

#ifdef __cplusplus
}
#endif

#endif
