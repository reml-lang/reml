#ifndef IDE_FILEOPS_H
#define IDE_FILEOPS_H

#include <stdbool.h>
#include <stddef.h>

/* What the file list does to files and folders, without a window. Every
 * operation that can fail returns 0, or an errno value. None of them replaces
 * or overwrites what is already at a destination. */

/* Why a name cannot be used for one new file or folder, in Japanese, or NULL
 * when it can. A name is not a path: it has no slash. */
const char *fileops_name_problem(const char *name);
/* Whether something, even a broken link, is at the path. */
bool fileops_exists(const char *path);
bool fileops_is_folder(const char *path);
/* A path is inside a folder when it is the folder or below it. */
bool fileops_inside(const char *path, const char *folder);
/* The folder holding a path, which is "/" for one at the top. */
void fileops_parent(const char *path, char *out, size_t size);
/* The part of a path below a root, or the whole path when it is elsewhere. */
const char *fileops_relative(const char *root, const char *path);
/* A path in a folder that nothing uses: the name, then "name copy" and
 * "name copy 2" and so on, with the number before an extension. */
void fileops_unique(const char *folder, const char *name, char *out, size_t size);

int fileops_create_file(const char *path);
int fileops_create_folder(const char *path);
/* Renames or moves within one volume. EEXIST when the destination exists,
 * EINVAL when a folder would go into itself, EXDEV across volumes. */
int fileops_move(const char *from, const char *to);
/* Copies a file or a whole folder, keeping what it can of the attributes. */
int fileops_copy(const char *from, const char *to);

#endif
