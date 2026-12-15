#include "pathset.h"

#include "fileops.h"

#include <stdlib.h>
#include <string.h>

void pathset_clear(pathset *set)
{
    for (size_t i = 0; i < set->count; ++i) free(set->items[i]);
    free(set->items);
    *set = (pathset){0};
}

bool pathset_contains(const pathset *set, const char *path)
{
    for (size_t i = 0; i < set->count; ++i) {
        if (!strcmp(set->items[i], path)) return true;
    }
    return false;
}

bool pathset_add(pathset *set, const char *path)
{
    if (pathset_contains(set, path)) return true;
    if (set->count == set->capacity) {
        const size_t wanted = set->capacity ? set->capacity * 2 : 8;
        char **grown = realloc(set->items, wanted * sizeof(*grown));
        if (!grown) return false;
        set->items = grown;
        set->capacity = wanted;
    }
    char *copy = strdup(path);
    if (!copy) return false;
    set->items[set->count++] = copy;
    return true;
}

void pathset_remove(pathset *set, const char *path)
{
    for (size_t i = 0; i < set->count; ++i) {
        if (strcmp(set->items[i], path)) continue;
        free(set->items[i]);
        memmove(set->items + i, set->items + i + 1, (set->count - i - 1) * sizeof(*set->items));
        --set->count;
        return;
    }
}

bool pathset_assign(pathset *set, const pathset *other)
{
    pathset copy = {0};
    for (size_t i = 0; i < other->count; ++i) {
        if (!pathset_add(&copy, other->items[i])) {
            pathset_clear(&copy);
            return false;
        }
    }
    pathset_clear(set);
    *set = copy;
    return true;
}

bool pathset_roots(const pathset *set, pathset *out)
{
    for (size_t i = 0; i < set->count; ++i) {
        bool nested = false;
        for (size_t j = 0; j < set->count && !nested; ++j) {
            nested = i != j && strcmp(set->items[i], set->items[j]) && fileops_inside(set->items[i], set->items[j]);
        }
        if (!nested && !pathset_add(out, set->items[i])) return false;
    }
    return true;
}
