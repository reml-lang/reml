#include "platform_win32.h"

#include <errno.h>
#include <stdlib.h>
#include <string.h>
#include <wchar.h>
#include <windows.h>

int win_errno(unsigned long error)
{
    switch (error) {
    case ERROR_FILE_NOT_FOUND:
    case ERROR_PATH_NOT_FOUND:
    case ERROR_INVALID_NAME: return ENOENT;
    case ERROR_FILE_EXISTS:
    case ERROR_ALREADY_EXISTS: return EEXIST;
    case ERROR_ACCESS_DENIED:
    case ERROR_SHARING_VIOLATION:
    case ERROR_LOCK_VIOLATION: return EACCES;
    case ERROR_NOT_SAME_DEVICE: return EXDEV;
    case ERROR_DIR_NOT_EMPTY: return ENOTEMPTY;
    case ERROR_DISK_FULL: return ENOSPC;
    case ERROR_NOT_ENOUGH_MEMORY:
    case ERROR_OUTOFMEMORY: return ENOMEM;
    case ERROR_FILENAME_EXCED_RANGE: return ENAMETOOLONG;
    default: return EIO;
    }
}

wchar_t *win_wide(const char *path)
{
    const int length = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, NULL, 0);
    if (!length) {
        errno = EINVAL;
        return NULL;
    }
    wchar_t *wide = malloc((size_t)length * sizeof(*wide));
    if (wide) MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, wide, length);
    return wide;
}

char *win_utf8(const wchar_t *path)
{
    const bool share = !wcsncmp(path, L"\\\\?\\UNC\\", 8);
    if (share) path += 8;
    else if (!wcsncmp(path, L"\\\\?\\", 4)) path += 4;
    const int length = WideCharToMultiByte(CP_UTF8, 0, path, -1, NULL, 0, NULL, NULL);
    if (!length) return NULL;
    const size_t lead = share ? 2 : 0;
    char *text = malloc(lead + (size_t)length);
    if (!text) return NULL;
    memcpy(text, "//", lead);
    WideCharToMultiByte(CP_UTF8, 0, path, -1, text + lead, length, NULL, NULL);
    for (char *at = text; *at; ++at) {
        if (*at == '\\') *at = '/';
    }
    return text;
}

int win_stat(const char *path, win_info *out)
{
    wchar_t *wide = win_wide(path);
    if (!wide) return errno;
    const HANDLE handle = CreateFileW(wide, FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, NULL, OPEN_EXISTING,
        FILE_FLAG_BACKUP_SEMANTICS, NULL);
    const DWORD opened = GetLastError();
    free(wide);
    if (handle == INVALID_HANDLE_VALUE) return win_errno(opened);
    BY_HANDLE_FILE_INFORMATION info;
    const BOOL known = GetFileInformationByHandle(handle, &info);
    const DWORD failure = GetLastError();
    CloseHandle(handle);
    if (!known) return win_errno(failure);
    const uint64_t written = (uint64_t)info.ftLastWriteTime.dwHighDateTime << 32 |
                             info.ftLastWriteTime.dwLowDateTime;
    *out = (win_info){
        .device = info.dwVolumeSerialNumber,
        .inode = (uint64_t)info.nFileIndexHigh << 32 | info.nFileIndexLow,
        .size = (uint64_t)info.nFileSizeHigh << 32 | info.nFileSizeLow,
        .seconds = (int64_t)(written / 10000000u),
        .nanoseconds = (int64_t)(written % 10000000u) * 100,
        .folder = (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) != 0,
        .read_only = (info.dwFileAttributes & FILE_ATTRIBUTE_READONLY) != 0,
    };
    return 0;
}

bool win_resolve(const char *path, char out[PATH_MAX])
{
    wchar_t *wide = win_wide(path);
    if (!wide) return false;
    const HANDLE handle = CreateFileW(wide, FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, NULL, OPEN_EXISTING,
        FILE_FLAG_BACKUP_SEMANTICS, NULL);
    free(wide);
    if (handle == INVALID_HANDLE_VALUE) return false;
    wchar_t resolved[PATH_MAX];
    const DWORD length = GetFinalPathNameByHandleW(handle, resolved, PATH_MAX, FILE_NAME_NORMALIZED);
    CloseHandle(handle);
    char *text = length && length < PATH_MAX ? win_utf8(resolved) : NULL;
    if (!text) return false;
    const bool fits = strlen(text) < PATH_MAX;
    if (fits) strcpy(out, text);
    free(text);
    return fits;
}

struct win_dir {
    HANDLE search;
    WIN32_FIND_DATAW found;
    bool pending;
    struct dirent entry;
};

DIR *opendir(const char *path)
{
    const size_t length = strlen(path);
    char *pattern = malloc(length + 3);
    if (!pattern) return NULL;
    memcpy(pattern, path, length);
    size_t end = length;
    if (end && pattern[end - 1] != '/' && pattern[end - 1] != '\\') pattern[end++] = '/';
    pattern[end++] = '*';
    pattern[end] = '\0';
    wchar_t *wide = win_wide(pattern);
    free(pattern);
    if (!wide) return NULL;
    DIR *dir = calloc(1, sizeof(*dir));
    if (dir) {
        dir->search = FindFirstFileW(wide, &dir->found);
        if (dir->search == INVALID_HANDLE_VALUE) {
            errno = win_errno(GetLastError());
            free(dir);
            dir = NULL;
        } else {
            dir->pending = true;
        }
    }
    free(wide);
    return dir;
}

struct dirent *readdir(DIR *dir)
{
    for (;;) {
        if (!dir->pending && !FindNextFileW(dir->search, &dir->found)) return NULL;
        dir->pending = false;
        const WIN32_FIND_DATAW *found = &dir->found;
        if (!wcscmp(found->cFileName, L".") || !wcscmp(found->cFileName, L"..")) continue;
        char *name = win_utf8(found->cFileName);
        if (!name) continue;
        const bool fits = strlen(name) < sizeof(dir->entry.d_name);
        if (fits) strcpy(dir->entry.d_name, name);
        free(name);
        if (!fits) continue;
        dir->entry.d_type = found->dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT ? DT_UNKNOWN
                          : found->dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY     ? DT_DIR
                                                                                   : DT_REG;
        return &dir->entry;
    }
}

int closedir(DIR *dir)
{
    FindClose(dir->search);
    free(dir);
    return 0;
}
