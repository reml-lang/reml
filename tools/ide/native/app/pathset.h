#ifndef IDE_PATHSET_H
#define IDE_PATHSET_H

#include <stdbool.h>
#include <stddef.h>

/* A set of paths, in the order they were added. It copies what it is given. */

typedef struct {
    char **items;
    size_t count, capacity;
} pathset;

void pathset_clear(pathset *set);
/* Adds a path unless it is already there. False when out of memory. */
bool pathset_add(pathset *set, const char *path);
void pathset_remove(pathset *set, const char *path);
bool pathset_contains(const pathset *set, const char *path);
/* Replaces the contents with a copy of another set. */
bool pathset_assign(pathset *set, const pathset *other);
/* Copies into out only the paths that are not inside another path of the set,
 * so that a folder is not acted on together with what is in it. */
bool pathset_roots(const pathset *set, pathset *out);

#endif
