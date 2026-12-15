#ifndef IDE_FILE_H
#define IDE_FILE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* Loading and saving one text file without losing what is on disk. */

typedef struct {
    char *path;       /* Resolved through symbolic links. NULL when untitled. */
    bool bom, crlf;   /* Restored on save. */
    /* The file as last read or written, to notice outside changes. */
    uint64_t device, inode, size;
    int64_t seconds, nanoseconds;
    int error;        /* errno of the last failure. */
} ide_file;

typedef enum {
    FILE_OK,
    FILE_UNREADABLE,
    FILE_NOT_TEXT,        /* Not UTF-8, or containing NUL bytes. */
    FILE_TOO_LARGE,
    FILE_CHANGED_ON_DISK, /* Save refused. Repeat with overwrite to replace. */
    FILE_UNWRITABLE,
    FILE_NO_MEMORY
} file_status;

/* On success the caller frees *text, which uses '\n' line breaks, and file
 * describes the loaded path. On failure file keeps its previous value. */
file_status file_load(ide_file *file, const char *path, char **text, size_t *length);
/* Saves to file->path atomically, keeping its permissions. */
file_status file_save(ide_file *file, const char *text, size_t length, bool overwrite);
/* Saves to another path, replacing whatever is there, and adopts it. */
file_status file_save_as(ide_file *file, const char *path, const char *text, size_t length);
/* Whether the path still names what was last read or written. */
bool file_unchanged(const ide_file *file);
void file_close(ide_file *file);
/* The last component of the path, or NULL when untitled. */
const char *file_name(const ide_file *file);

#endif
