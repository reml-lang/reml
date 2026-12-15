#ifndef IDE_FINDER_H
#define IDE_FINDER_H

#include <stdbool.h>
#include <stddef.h>

/* What the input box searches: the files below a folder, and the lines that a
 * text search prints. It has no window dependency. */

typedef struct finder_files finder_files;

/* Lists the files below a folder, as paths relative to it. Names starting with
 * a dot are left out, and links to folders are not followed. Stops after
 * `limit` files, which `truncated` reports. NULL when the folder cannot be read. */
finder_files *finder_scan(const char *root, size_t limit, bool *truncated);
void finder_free(finder_files *files);
size_t finder_count(const finder_files *files);
const char *finder_path(const finder_files *files, size_t index);

/* The files whose path holds every word of the query, ignoring case, best
 * first: a match in the file name comes before one in a folder name, then
 * shorter paths, then the order of listing. Writes at most `capacity` indexes
 * and returns how many files matched, which may exceed that. An empty query
 * matches every file. */
size_t finder_rank(const finder_files *files, const char *query, size_t *out, size_t capacity);

/* The files and folders directly in a folder, by name, without those starting
 * with a dot or links to folders. A text search names them to grep, since grep
 * cannot be told to skip dot folders below "." by its own options. Free the
 * list with finder_free_names. NULL when the folder cannot be read. */
char **finder_top(const char *root, size_t *count);
void finder_free_names(char **names, size_t count);

/* A line of `grep -n` output, "path:line:text". False for anything else. The
 * path is copied to `path`, and `text` points into the line. */
bool finder_parse_hit(const char *line, char *path, size_t path_size, size_t *number, const char **text);

#endif
