#ifndef UICOMPONENTS_TREE_H
#define UICOMPONENTS_TREE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* The model of a tree view: items, which of them are open, and the resulting
 * list of visible rows. It does not draw or take input, so a host can show any
 * number of rows by painting only those on screen. Single UI thread. */

typedef struct uic_tree uic_tree;
typedef uint32_t uic_item;
#define UIC_ITEM_NONE ((uic_item)0) /* Also the invisible root. */

uic_tree *uic_tree_create(void);
void uic_tree_destroy(uic_tree *tree);

/* Appends under a parent, UIC_ITEM_NONE for the top level. The label is copied.
 * Containers start closed. Returns UIC_ITEM_NONE for a parent that is not a
 * live container, a NULL label or allocation failure. */
uic_item uic_tree_add(uic_tree *tree, uic_item parent, const char *label, bool container);
/* Removes everything below an item, UIC_ITEM_NONE for the whole tree. The
 * removed ids may be given to items added later. */
void uic_tree_clear(uic_tree *tree, uic_item item);

/* NULL, false or UIC_ITEM_NONE for an item that is not live. */
const char *uic_tree_label(const uic_tree *tree, uic_item item);
bool uic_tree_is_container(const uic_tree *tree, uic_item item);
bool uic_tree_is_open(const uic_tree *tree, uic_item item);
uic_item uic_tree_parent(const uic_tree *tree, uic_item item);
uic_item uic_tree_first_child(const uic_tree *tree, uic_item item);
uic_item uic_tree_next_sibling(const uic_tree *tree, uic_item item);

/* Returns true when the state changed. Only containers open. */
bool uic_tree_set_open(uic_tree *tree, uic_item item, bool open);

/* Visible rows from top to bottom. */
size_t uic_tree_row_count(uic_tree *tree);
/* UIC_ITEM_NONE past the end. depth is zero at the top level, may be NULL. */
uic_item uic_tree_row(uic_tree *tree, size_t row, unsigned *depth);
/* SIZE_MAX for an item that is not visible. */
size_t uic_tree_row_of(uic_tree *tree, uic_item item);

#ifdef __cplusplus
}
#endif
#endif
