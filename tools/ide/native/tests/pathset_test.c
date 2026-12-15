#include "pathset.h"

#include <stdio.h>
#include <string.h>

static int failures;
#define CHECK(condition)                                                        \
    do {                                                                        \
        if (!(condition)) {                                                     \
            fprintf(stderr, "line %d: %s\n", __LINE__, #condition);             \
            ++failures;                                                         \
        }                                                                       \
    } while (0)

int main(void)
{
    pathset set = {0};
    CHECK(pathset_add(&set, "/a") && pathset_add(&set, "/a/b") && pathset_add(&set, "/c"));
    CHECK(pathset_add(&set, "/a") && set.count == 3);   /* No duplicates. */
    CHECK(pathset_contains(&set, "/a/b") && !pathset_contains(&set, "/a/"));
    for (int i = 0; i < 40; ++i) {
        char path[32];
        snprintf(path, sizeof(path), "/many/%d", i);
        CHECK(pathset_add(&set, path));
    }
    CHECK(set.count == 43 && !strcmp(set.items[0], "/a") && !strcmp(set.items[2], "/c"));

    pathset roots = {0};
    CHECK(pathset_roots(&set, &roots));
    CHECK(!pathset_contains(&roots, "/a/b") && pathset_contains(&roots, "/a") && pathset_contains(&roots, "/c"));
    CHECK(roots.count == 42);   /* Everything but /a/b. */
    pathset_clear(&roots);
    CHECK(roots.count == 0 && !roots.items);

    pathset_remove(&set, "/a");
    CHECK(!pathset_contains(&set, "/a") && !strcmp(set.items[0], "/a/b") && set.count == 42);
    pathset_remove(&set, "/missing");
    CHECK(set.count == 42);

    pathset copy = {0};
    CHECK(pathset_add(&copy, "/x") && pathset_assign(&copy, &set));
    CHECK(copy.count == 42 && !pathset_contains(&copy, "/x") && copy.items[0] != set.items[0]);
    pathset_clear(&copy);
    pathset_clear(&set);
    /* A sibling whose name starts like another is not inside it. */
    CHECK(pathset_add(&set, "/ab") && pathset_add(&set, "/a") && pathset_roots(&set, &roots) && roots.count == 2);
    pathset_clear(&roots);
    pathset_clear(&set);
    if (failures) fprintf(stderr, "%d failures\n", failures);
    return failures ? 1 : 0;
}
