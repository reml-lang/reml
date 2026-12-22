#define WIN32_LEAN_AND_MEAN
#include <windows.h>

#include "pathwatch/pathwatch.h"

#include <errno.h>
#include <stdlib.h>
#include <string.h>

/* Windows reports changes through a handle held on a folder, and such a handle
 * stops any folder above it from being renamed or moved. So nothing is held:
 * each read looks at every watched path again and compares. Looking opens a
 * path for its attributes only, which never conflicts with other programs. */

typedef struct {
    bool exists;
    DWORD volume, index_high, index_low, size_high, size_low;
    FILETIME modified;
} snapshot;

typedef struct watch {
    struct watch *next;
    pathwatch_id id;
    wchar_t *path;
    snapshot seen;
} watch;

struct pathwatch {
    watch *watches;
    pathwatch_id last_id;
};

static snapshot look(const wchar_t *path)
{
    const HANDLE file = CreateFileW(path, 0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, NULL,
                                    OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, NULL);
    if (file == INVALID_HANDLE_VALUE) return (snapshot){0};
    BY_HANDLE_FILE_INFORMATION info;
    const BOOL read = GetFileInformationByHandle(file, &info);
    CloseHandle(file);
    if (!read) return (snapshot){0};
    const bool folder = (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0;
    return (snapshot){true, info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow,
                      folder ? 0 : info.nFileSizeHigh, folder ? 0 : info.nFileSizeLow, info.ftLastWriteTime};
}

static bool same(snapshot a, snapshot b)
{
    if (a.exists != b.exists) return false;
    return !a.exists || (a.volume == b.volume && a.index_high == b.index_high && a.index_low == b.index_low &&
                         a.size_high == b.size_high && a.size_low == b.size_low &&
                         !CompareFileTime(&a.modified, &b.modified));
}

pathwatch_status pathwatch_create(pathwatch **watcher)
{
    if (!watcher) return PATHWATCH_INVALID_ARGUMENT;
    *watcher = calloc(1, sizeof(**watcher));
    return *watcher ? PATHWATCH_OK : PATHWATCH_NO_MEMORY;
}

void pathwatch_destroy(pathwatch *watcher)
{
    if (!watcher) return;
    while (watcher->watches) pathwatch_remove(watcher, watcher->watches->id);
    free(watcher);
}

/* There is nothing to wait for on Windows: the host reads from time to time. */
int pathwatch_descriptor(const pathwatch *watcher)
{
    (void)watcher;
    return -1;
}

static bool folder_holding_exists(const wchar_t *path)
{
    size_t length = wcslen(path);
    while (length && path[length - 1] != L'/' && path[length - 1] != L'\\') --length;
    if (!length) return true; /* A bare name is in the current folder. */
    wchar_t *folder = malloc((length + 1) * sizeof(*folder));
    if (!folder) return false;
    memcpy(folder, path, length * sizeof(*folder));
    folder[length] = L'\0'; /* The separator stays, which "C:/" needs. */
    const DWORD attributes = GetFileAttributesW(folder);
    free(folder);
    return attributes != INVALID_FILE_ATTRIBUTES && (attributes & FILE_ATTRIBUTE_DIRECTORY);
}

pathwatch_status pathwatch_add(pathwatch *watcher, const char *path, pathwatch_id *id)
{
    if (id) *id = 0;
    if (!watcher || !path || !*path || !id) return PATHWATCH_INVALID_ARGUMENT;
    const int length = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, NULL, 0);
    if (!length) return PATHWATCH_INVALID_ARGUMENT;
    watch *made = calloc(1, sizeof(*made));
    if (made) made->path = malloc((size_t)length * sizeof(*made->path));
    if (!made || !made->path) {
        free(made);
        return PATHWATCH_NO_MEMORY;
    }
    MultiByteToWideChar(CP_UTF8, 0, path, -1, made->path, length);
    /* A trailing separator goes, except the one that makes a drive's root. */
    size_t end = wcslen(made->path);
    while (end > 1 && (made->path[end - 1] == L'/' || made->path[end - 1] == L'\\') && made->path[end - 2] != L':')
        made->path[--end] = L'\0';
    if (!folder_holding_exists(made->path)) {
        free(made->path);
        free(made);
        errno = ENOENT;
        return PATHWATCH_SYSTEM_ERROR;
    }
    made->seen = look(made->path);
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
        free(item->path);
        free(item);
        return;
    }
}

size_t pathwatch_read(pathwatch *watcher, pathwatch_event *events, size_t capacity)
{
    if (!watcher || !events) return 0;
    size_t count = 0;
    /* One past the capacity stays different, and is reported by the next call. */
    for (watch *item = watcher->watches; item && count < capacity; item = item->next) {
        const snapshot now = look(item->path);
        if (same(now, item->seen)) continue;
        item->seen = now;
        events[count++] = (pathwatch_event){item->id, now.exists};
    }
    return count;
}
