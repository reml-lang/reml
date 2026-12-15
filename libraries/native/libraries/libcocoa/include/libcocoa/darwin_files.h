#ifndef LIBCOCOA_DARWIN_FILES_H
#define LIBCOCOA_DARWIN_FILES_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* These functions return zero on success, or -1 and set errno. */
int libcocoa_darwin_fd_path(int fd, char *path, size_t capacity);
int libcocoa_darwin_require_exclusive_rename(int directory_fd);
int libcocoa_darwin_rename_exclusive(int from_dir, const char *from, int to_dir, const char *to);

#ifdef __cplusplus
}
#endif

#endif
