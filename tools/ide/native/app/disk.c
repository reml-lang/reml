#define _DARWIN_C_SOURCE
#include "disk.h"

#include <errno.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
#include "platform_win32.h"
#else
#include <sys/stat.h>
#endif

disk_state disk_sync(disk_memory *memory, editor *ed, ide_file *file, bool discard)
{
    if (!file->path || editor_document(ed)->composing) return DISK_SAME;
    if (!discard && file_unchanged(file)) return DISK_SAME;

#ifdef _WIN32
    win_info info;
    const int status = win_stat(file->path, &info);
    if (status == ENOENT || status == ENOTDIR) {
#else
    struct stat info;
    if (stat(file->path, &info) && (errno == ENOENT || errno == ENOTDIR)) {
#endif
        if (!editor_modified(ed)) memory->untouched = editor_document(ed)->text_version;
        editor_mark_unsaved(ed);
        return DISK_REMOVED;
    }
    ide_file loaded = {0};
    char *text;
    size_t length;
    if (file_load(&loaded, file->path, &text, &length) != FILE_OK) {
        file->error = loaded.error;
        return DISK_UNREADABLE;
    }
    size_t old_length;
    char *old = editor_copy_text(ed, &old_length);
    const bool equal = old && old_length == length && !memcmp(old, text, length);
    free(old);

    const bool edited = editor_modified(ed) && memory->untouched != editor_document(ed)->text_version;
    disk_state state = DISK_SAME;
    if (!equal) {
        if (edited && !discard) state = DISK_CONFLICT;
        else state = editor_replace_text(ed, text, length) ? DISK_RELOADED : DISK_UNREADABLE;
    }
    free(text);
    if (state == DISK_CONFLICT || state == DISK_UNREADABLE) {
        file_close(&loaded); /* Keep the old record, so saving asks first. */
        return state;
    }
    /* Keep the path: it may be a link that now points elsewhere. */
    free(loaded.path);
    loaded.path = file->path;
    *file = loaded;
    editor_mark_saved(ed);
    memory->untouched = 0;
    return state;
}
