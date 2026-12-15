#define _DARWIN_C_SOURCE
#include "fileops.h"

#include <copyfile.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

const char *fileops_name_problem(const char *name)
{
    if (!name || !*name) return "名前を入力します";
    if (strchr(name, '/')) return "名前に / は使えません";
    if (!strcmp(name, ".") || !strcmp(name, "..")) return "その名前は使えません";
    if (strlen(name) > 255) return "名前が長すぎます（255 バイトまで）";
    return NULL;
}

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
    const char *slash = strcmp(folder, "/") ? "/" : "";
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
