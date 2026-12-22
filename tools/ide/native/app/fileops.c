#define _DARWIN_C_SOURCE
#include "fileops.h"

#include <errno.h>
#include <stdio.h>
#include <string.h>

#ifdef _WIN32
#include "platform_win32.h"

#include <stdlib.h>
#include <windows.h>
#else
#include <copyfile.h>
#include <fcntl.h>
#include <limits.h>
#include <sys/stat.h>
#include <unistd.h>
#endif

#ifdef _WIN32
/* CON, NUL, COM1 and the like name devices, with or without an extension. */
static bool reserved_device(const char *name)
{
    size_t stem = strcspn(name, ".");
    while (stem && name[stem - 1] == ' ') --stem;
    if (stem == 3) {
        return !_strnicmp(name, "CON", 3) || !_strnicmp(name, "PRN", 3) ||
               !_strnicmp(name, "AUX", 3) || !_strnicmp(name, "NUL", 3);
    }
    return stem == 4 && name[3] >= '1' && name[3] <= '9' &&
           (!_strnicmp(name, "COM", 3) || !_strnicmp(name, "LPT", 3));
}
#endif

const char *fileops_name_problem(const char *name)
{
    if (!name || !*name) return "名前を入力します";
    if (strchr(name, '/')) return "名前に / は使えません";
    if (!strcmp(name, ".") || !strcmp(name, "..")) return "その名前は使えません";
#ifdef _WIN32
    if (strpbrk(name, "\\:*?\"<>|")) return "名前に \\ : * ? \" < > | は使えません";
    for (const char *at = name; *at; ++at) {
        if ((unsigned char)*at < 0x20) return "名前に制御文字は使えません";
    }
    const char last = name[strlen(name) - 1];
    if (last == '.' || last == ' ') return "名前の末尾に . と空白は使えません";
    if (reserved_device(name)) return "Windows が予約している名前は使えません";
#endif
    if (strlen(name) > 255) return "名前が長すぎます（255 バイトまで）";
    return NULL;
}

#ifdef _WIN32
static DWORD attributes(const char *path)
{
    wchar_t *wide = win_wide(path);
    const DWORD found = wide ? GetFileAttributesW(wide) : INVALID_FILE_ATTRIBUTES;
    free(wide);
    return found;
}

bool fileops_exists(const char *path) { return attributes(path) != INVALID_FILE_ATTRIBUTES; }

bool fileops_is_folder(const char *path)
{
    const DWORD found = attributes(path);
    return found != INVALID_FILE_ATTRIBUTES && (found & FILE_ATTRIBUTE_DIRECTORY);
}
#else
bool fileops_exists(const char *path)
{
    struct stat info;
    return lstat(path, &info) == 0;
}

bool fileops_is_folder(const char *path)
{
    struct stat info;
    return stat(path, &info) == 0 && S_ISDIR(info.st_mode);
}
#endif

bool fileops_inside(const char *path, const char *folder)
{
    const size_t length = strlen(folder);
    if (strncmp(path, folder, length)) return false;
    if (!path[length]) return true;
    return path[length] == '/' || (length && folder[length - 1] == '/');
}

void fileops_parent(const char *path, char *out, size_t size)
{
    snprintf(out, size, "%s", path);
    char *slash = strrchr(out, '/');
    if (!slash) snprintf(out, size, ".");
    else if (slash == out) out[1] = '\0';
#ifdef _WIN32
    else if (slash == out + 2 && out[1] == ':') out[3] = '\0'; /* "C:/" keeps its slash. */
#endif
    else *slash = '\0';
}

const char *fileops_relative(const char *root, const char *path)
{
    if (!root || !fileops_inside(path, root)) return path;
    const size_t length = strlen(root);
    const char *rest = path + length;
    while (*rest == '/') ++rest;
    return *rest ? rest : ".";
}

void fileops_unique(const char *folder, const char *name, char *out, size_t size)
{
    const size_t end = strlen(folder);
    const char *slash = end && folder[end - 1] == '/' ? "" : "/";
    snprintf(out, size, "%s%s%s", folder, slash, name);
    if (!fileops_exists(out)) return;
    /* A leading dot belongs to the name, not to an extension. */
    const char *dot = strrchr(name, '.');
    const size_t stem = dot && dot != name ? (size_t)(dot - name) : strlen(name);
    for (int number = 1; number < 10000; ++number) {
        if (number == 1) snprintf(out, size, "%s%s%.*s copy%s", folder, slash, (int)stem, name, name + stem);
        else snprintf(out, size, "%s%s%.*s copy %d%s", folder, slash, (int)stem, name, number, name + stem);
        if (!fileops_exists(out)) return;
    }
}

#ifdef _WIN32
int fileops_create_file(const char *path)
{
    wchar_t *wide = win_wide(path);
    if (!wide) return errno;
    const HANDLE handle = CreateFileW(wide, GENERIC_WRITE, 0, NULL, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, NULL);
    const DWORD failure = GetLastError();
    free(wide);
    if (handle == INVALID_HANDLE_VALUE) return win_errno(failure);
    return CloseHandle(handle) ? 0 : win_errno(GetLastError());
}

int fileops_create_folder(const char *path)
{
    wchar_t *wide = win_wide(path);
    if (!wide) return errno;
    const int result = CreateDirectoryW(wide, NULL) ? 0 : win_errno(GetLastError());
    free(wide);
    return result;
}

int fileops_move(const char *from, const char *to)
{
    if (fileops_is_folder(from) && fileops_inside(to, from)) return EINVAL;
    wchar_t *source = win_wide(from), *target = win_wide(to);
    int result = EINVAL;
    /* Without flags nothing is replaced and nothing crosses a volume. */
    if (source && target) result = MoveFileExW(source, target, 0) ? 0 : win_errno(GetLastError());
    free(source);
    free(target);
    return result;
}

static int copy_tree(const char *from, const char *to)
{
    const DWORD found = attributes(from);
    if (found == INVALID_FILE_ATTRIBUTES) return ENOENT;
    if (!(found & FILE_ATTRIBUTE_DIRECTORY)) {
        wchar_t *source = win_wide(from), *target = win_wide(to);
        int result = EINVAL;
        if (source && target) {
            result = CopyFileExW(source, target, NULL, NULL, NULL,
                                 COPY_FILE_FAIL_IF_EXISTS | COPY_FILE_COPY_SYMLINK)
                         ? 0 : win_errno(GetLastError());
        }
        free(source);
        free(target);
        return result;
    }
    /* A junction or a link to a folder is not followed. */
    if (found & FILE_ATTRIBUTE_REPARSE_POINT) return ENOTSUP;
    int result = fileops_create_folder(to);
    if (result) return result;
    char pattern[PATH_MAX];
    snprintf(pattern, sizeof(pattern), "%s/*", from);
    wchar_t *wide = win_wide(pattern);
    if (!wide) return errno;
    WIN32_FIND_DATAW entry;
    const HANDLE search = FindFirstFileW(wide, &entry);
    free(wide);
    if (search == INVALID_HANDLE_VALUE) return win_errno(GetLastError());
    do {
        if (!wcscmp(entry.cFileName, L".") || !wcscmp(entry.cFileName, L"..")) continue;
        char *name = win_utf8(entry.cFileName);
        char source[PATH_MAX], target[PATH_MAX];
        if (!name || snprintf(source, sizeof(source), "%s/%s", from, name) >= (int)sizeof(source) ||
            snprintf(target, sizeof(target), "%s/%s", to, name) >= (int)sizeof(target)) {
            result = ENAMETOOLONG;
        } else {
            result = copy_tree(source, target);
        }
        free(name);
    } while (!result && FindNextFileW(search, &entry));
    if (!result && GetLastError() != ERROR_NO_MORE_FILES) result = win_errno(GetLastError());
    FindClose(search);
    return result;
}

int fileops_copy(const char *from, const char *to)
{
    if (fileops_is_folder(from) && fileops_inside(to, from)) return EINVAL;
    if (fileops_exists(to)) return EEXIST;
    return copy_tree(from, to);
}
#else
int fileops_create_file(const char *path)
{
    const int descriptor = open(path, O_WRONLY | O_CREAT | O_EXCL, 0644);
    if (descriptor < 0) return errno;
    return close(descriptor) == 0 ? 0 : errno;
}

int fileops_create_folder(const char *path) { return mkdir(path, 0755) == 0 ? 0 : errno; }

int fileops_move(const char *from, const char *to)
{
    if (fileops_is_folder(from) && fileops_inside(to, from)) return EINVAL;
    if (renamex_np(from, to, RENAME_EXCL) == 0) return 0;
    if (errno != ENOTSUP) return errno;
    /* A volume without the exclusive rename. */
    if (fileops_exists(to)) return EEXIST;
    return rename(from, to) == 0 ? 0 : errno;
}

int fileops_copy(const char *from, const char *to)
{
    if (fileops_is_folder(from) && fileops_inside(to, from)) return EINVAL;
    if (fileops_exists(to)) return EEXIST;
    return copyfile(from, to, NULL, COPYFILE_ALL | COPYFILE_RECURSIVE | COPYFILE_EXCL | COPYFILE_NOFOLLOW) == 0
               ? 0 : errno;
}
#endif
