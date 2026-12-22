#ifndef IDE_TEST_WIN32_H
#define IDE_TEST_WIN32_H

/* The POSIX calls the file tests use to set up their directories. The paths the
 * tests pass here are ASCII or come from these functions. */

#include "platform_win32.h"

#include <direct.h>
#include <io.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <windows.h>

#undef small /* rpcndr.h defines it as char. */

#define chdir _chdir
#define rmdir _rmdir
#define unlink _unlink

/* A new, empty folder under the temporary directory, as a resolved path. */
static inline bool test_folder(char out[PATH_MAX])
{
    wchar_t base[MAX_PATH], wide[MAX_PATH];
    if (!GetTempPathW(MAX_PATH, base) || !GetTempFileNameW(base, L"ide", 0, wide)) return false;
    if (!DeleteFileW(wide) || !CreateDirectoryW(wide, NULL)) return false;
    wchar_t resolved[PATH_MAX];
    const HANDLE handle = CreateFileW(wide, FILE_READ_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE,
                                      NULL, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, NULL);
    if (handle == INVALID_HANDLE_VALUE) return false;
    const DWORD length = GetFinalPathNameByHandleW(handle, resolved, PATH_MAX, FILE_NAME_NORMALIZED);
    CloseHandle(handle);
    char *path = length && length < PATH_MAX ? win_utf8(resolved) : NULL;
    if (!path) return false;
    snprintf(out, PATH_MAX, "%s", path);
    free(path);
    return true;
}

static inline void test_remove_tree(const char *path)
{
    wchar_t *wide = win_wide(path);
    if (!wide) return;
    const DWORD found = GetFileAttributesW(wide);
    if (found != INVALID_FILE_ATTRIBUTES && (found & FILE_ATTRIBUTE_DIRECTORY)) {
        char pattern[PATH_MAX];
        snprintf(pattern, sizeof(pattern), "%s/*", path);
        wchar_t *all = win_wide(pattern);
        WIN32_FIND_DATAW entry;
        const HANDLE search = all ? FindFirstFileW(all, &entry) : INVALID_HANDLE_VALUE;
        free(all);
        if (search != INVALID_HANDLE_VALUE) {
            do {
                if (!wcscmp(entry.cFileName, L".") || !wcscmp(entry.cFileName, L"..")) continue;
                char *name = win_utf8(entry.cFileName);
                char child[PATH_MAX];
                if (name) {
                    snprintf(child, sizeof(child), "%s/%s", path, name);
                    test_remove_tree(child);
                }
                free(name);
            } while (FindNextFileW(search, &entry));
            FindClose(search);
        }
        RemoveDirectoryW(wide);
    } else {
        SetFileAttributesW(wide, FILE_ATTRIBUTE_NORMAL);
        DeleteFileW(wide);
    }
    free(wide);
}

#endif
