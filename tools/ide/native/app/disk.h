#ifndef IDE_DISK_H
#define IDE_DISK_H

#include "editor.h"
#include "file.h"

/* Brings the open document up to date with changes made by other programs,
 * without ever discarding edits that were not saved. */

typedef enum {
    DISK_SAME,       /* Nothing to tell: no change, or the same text. */
    DISK_RELOADED,   /* The editor took the new text as one undo step. */
    DISK_CONFLICT,   /* Changed while the editor has unsaved edits. */
    DISK_REMOVED,    /* The file is gone. The editor counts as unsaved. */
    DISK_UNREADABLE  /* Changed into something that cannot be loaded. */
} disk_state;

typedef struct {
    /* The text version that was unedited when the file disappeared, so that its
     * return can still be loaded. Zero when there is none. */
    uint64_t untouched;
} disk_memory;

/* Call outside a composition. With discard, unsaved edits are replaced too;
 * undo brings them back. */
disk_state disk_sync(disk_memory *memory, editor *ed, ide_file *file, bool discard);

#endif
