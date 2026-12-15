#define _DARWIN_C_SOURCE
#include "file.h"

#include <atomicwrite/atomicwrite.h>
#include <textbuffer/textbuffer.h>

#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

enum { SIZE_LIMIT = 256 * 1024 * 1024 };

static const char bom[] = "\xef\xbb\xbf";

static void remember(ide_file *file, const struct stat *info)
{
    file->device = (uint64_t)info->st_dev;
    file->inode = (uint64_t)info->st_ino;
    file->size = (uint64_t)info->st_size;
    file->seconds = info->st_mtimespec.tv_sec;
    file->nanoseconds = info->st_mtimespec.tv_nsec;
}

bool file_unchanged(const ide_file *file)
{
    struct stat info;
    if (stat(file->path, &info)) return false;
    return file->device == (uint64_t)info.st_dev && file->inode == (uint64_t)info.st_ino &&
           file->size == (uint64_t)info.st_size && file->seconds == info.st_mtimespec.tv_sec &&
           file->nanoseconds == info.st_mtimespec.tv_nsec;
}

static char *copy_path(const char *path)
{
    char resolved[PATH_MAX];
    return strdup(realpath(path, resolved) ? resolved : path);
}

static file_status read_all(int descriptor, char *bytes, size_t size, size_t *read_size)
{
    size_t total = 0;
    while (total < size) {
        const ssize_t count = read(descriptor, bytes + total, size - total);
        if (count < 0 && errno == EINTR) continue;
        if (count < 0) return FILE_UNREADABLE;
        if (!count) break;
        total += (size_t)count;
    }
    *read_size = total;
    return FILE_OK;
}

/* Turns CRLF into LF when every line break is CRLF, so saving can restore it. */
static bool strip_carriage_returns(char *text, size_t *length)
{
    size_t breaks = 0, pairs = 0;
    for (size_t i = 0; i < *length; ++i) {
        if (text[i] != '\n') continue;
        ++breaks;
        pairs += i > 0 && text[i - 1] == '\r';
    }
    if (!breaks || pairs != breaks) return false;
    size_t out = 0;
    for (size_t i = 0; i < *length; ++i) {
        if (text[i] == '\r' && i + 1 < *length && text[i + 1] == '\n') continue;
        text[out++] = text[i];
    }
    *length = out;
    return true;
}

file_status file_load(ide_file *file, const char *path, char **text, size_t *length)
{
    *text = NULL;
    *length = 0;
    const int descriptor = open(path, O_RDONLY | O_CLOEXEC | O_NONBLOCK);
    struct stat info;
    if (descriptor < 0 || fstat(descriptor, &info) || !S_ISREG(info.st_mode)) {
        file->error = descriptor < 0 ? errno : EINVAL;
        if (descriptor >= 0) close(descriptor);
        return FILE_UNREADABLE;
    }
    file_status status = info.st_size > SIZE_LIMIT ? FILE_TOO_LARGE : FILE_OK;
    char *bytes = NULL;
    size_t size = 0;
    if (status == FILE_OK) {
        bytes = malloc((size_t)info.st_size + 1);
        status = bytes ? read_all(descriptor, bytes, (size_t)info.st_size, &size) : FILE_NO_MEMORY;
        if (status == FILE_UNREADABLE) file->error = errno;
    }
    close(descriptor);
    const bool marked = status == FILE_OK && size >= 3 && !memcmp(bytes, bom, 3);
    if (marked) {
        size -= 3;
        memmove(bytes, bytes + 3, size);
    }
    if (status == FILE_OK && (memchr(bytes, '\0', size) || !tb_utf8_valid(bytes, size))) status = FILE_NOT_TEXT;
    char *resolved = status == FILE_OK ? copy_path(path) : NULL;
    if (status == FILE_OK && !resolved) status = FILE_NO_MEMORY;
    if (status != FILE_OK) {
        free(bytes);
        return status;
    }
    const bool crlf = strip_carriage_returns(bytes, &size);
    bytes[size] = '\0';
    free(file->path);
    *file = (ide_file){.path = resolved, .bom = marked, .crlf = crlf};
    remember(file, &info);
    *text = bytes;
    *length = size;
    return FILE_OK;
}

static bool append(atomicwrite_handle *handle, const char *bytes, size_t size, int *error)
{
    const atomicwrite_result result = atomicwrite_append(handle, bytes, size);
    *error = result.os_error;
    return result.status == ATOMICWRITE_OK;
}

static bool write_text(atomicwrite_handle *handle, const ide_file *file, const char *text,
                       size_t length, int *error)
{
    if (file->bom && !append(handle, bom, 3, error)) return false;
    if (!file->crlf) return append(handle, text, length, error);
    for (size_t start = 0; start < length;) {
        const char *newline = memchr(text + start, '\n', length - start);
        const size_t end = newline ? (size_t)(newline - text) : length;
        if (!append(handle, text + start, end - start, error)) return false;
        if (newline && !append(handle, "\r\n", 2, error)) return false;
        start = end + 1;
    }
    return true;
}

static file_status publish(ide_file *file, const char *path, const char *text, size_t length)
{
    /* Renaming over a read-only file would succeed, so check first. */
    if (access(path, W_OK) && errno != ENOENT) {
        file->error = errno;
        return FILE_UNWRITABLE;
    }
    atomicwrite_handle *handle;
    atomicwrite_result result = atomicwrite_begin(path, ATOMICWRITE_REPLACE, &handle);
    if (result.status != ATOMICWRITE_OK) {
        file->error = result.os_error;
        return FILE_UNWRITABLE;
    }
    struct stat before;
    const bool created = stat(path, &before) != 0;
    result = atomicwrite_preserve_permissions(handle);
    file->error = result.os_error;
    bool written = result.status == ATOMICWRITE_OK && write_text(handle, file, text, length, &file->error);
    if (written) {
        result = atomicwrite_commit(handle);
        file->error = result.os_error;
        written = result.status == ATOMICWRITE_OK || result.status == ATOMICWRITE_PUBLISHED_CLEANUP_FAILED;
    }
    atomicwrite_free(handle);
    if (written && created) { /* A new file gets the usual permissions. */
        const mode_t mask = umask(0);
        umask(mask);
        chmod(path, 0666 & ~mask);
    }
    return written ? FILE_OK : FILE_UNWRITABLE;
}

static void record(ide_file *file)
{
    struct stat info;
    if (!stat(file->path, &info)) remember(file, &info);
}

file_status file_save(ide_file *file, const char *text, size_t length, bool overwrite)
{
    if (!file->path) return FILE_UNWRITABLE;
    if (!overwrite && !file_unchanged(file)) return FILE_CHANGED_ON_DISK;
    const file_status status = publish(file, file->path, text, length);
    if (status == FILE_OK) record(file);
    return status;
}

file_status file_save_as(ide_file *file, const char *path, const char *text, size_t length)
{
    char *resolved = copy_path(path);
    if (!resolved) return FILE_NO_MEMORY;
    const file_status status = publish(file, resolved, text, length);
    if (status != FILE_OK) {
        free(resolved);
        return status;
    }
    free(file->path);
    file->path = resolved;
    record(file);
    return FILE_OK;
}

void file_close(ide_file *file)
{
    free(file->path);
    *file = (ide_file){0};
}

const char *file_name(const ide_file *file)
{
    if (!file->path) return NULL;
    const char *slash = strrchr(file->path, '/');
    return slash ? slash + 1 : file->path;
}
