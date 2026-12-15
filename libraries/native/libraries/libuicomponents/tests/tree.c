#include <uicomponents/tree.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(expression) do { \
    if (!(expression)) { \
        fprintf(stderr, "line %d: %s\n", __LINE__, #expression); \
        exit(EXIT_FAILURE); \
    } \
} while (0)

int main(void)
{
    uic_tree *tree = uic_tree_create();
    CHECK(tree && uic_tree_row_count(tree) == 0 && !uic_tree_row(tree, 0, NULL));
    const uic_item src = uic_tree_add(tree, UIC_ITEM_NONE, "src", true);
    const uic_item readme = uic_tree_add(tree, UIC_ITEM_NONE, "README", false);
    const uic_item lib = uic_tree_add(tree, src, "lib", true);
    const uic_item code = uic_tree_add(tree, lib, "a.reml", false);
    CHECK(src && readme && lib && code);
    CHECK(!uic_tree_add(tree, readme, "x", false) && !uic_tree_add(tree, 99, "x", false));
    CHECK(!uic_tree_add(tree, UIC_ITEM_NONE, NULL, false));

    /* Closed containers hide what is inside. */
    CHECK(uic_tree_row_count(tree) == 2 && uic_tree_row_of(tree, code) == SIZE_MAX);
    CHECK(!uic_tree_set_open(tree, readme, true) && !uic_tree_set_open(tree, src, false));
    CHECK(uic_tree_set_open(tree, src, true) && uic_tree_set_open(tree, lib, true));
    unsigned depth = 9;
    CHECK(uic_tree_row_count(tree) == 4 && uic_tree_row(tree, 2, &depth) == code && depth == 2);
    CHECK(uic_tree_row_of(tree, readme) == 3 && uic_tree_parent(tree, code) == lib);
    CHECK(!strcmp(uic_tree_label(tree, lib), "lib") && uic_tree_first_child(tree, src) == lib);
    /* Closing keeps the inner state. */
    CHECK(uic_tree_set_open(tree, src, false) && uic_tree_row_count(tree) == 2);
    CHECK(uic_tree_set_open(tree, src, true) && uic_tree_row_count(tree) == 4);

    uic_tree_clear(tree, src);
    CHECK(uic_tree_row_count(tree) == 2 && !uic_tree_label(tree, code) && !uic_tree_first_child(tree, src));
    /* Many items, reusing the freed ones. */
    for (int i = 0; i < 1000; ++i) CHECK(uic_tree_add(tree, src, "f", false));
    CHECK(uic_tree_row_count(tree) == 1002 && uic_tree_next_sibling(tree, src) == readme);
    uic_tree_clear(tree, UIC_ITEM_NONE);
    CHECK(uic_tree_row_count(tree) == 0 && !uic_tree_label(tree, src));
    uic_tree_destroy(tree);
    uic_tree_destroy(NULL);
    return EXIT_SUCCESS;
}
