#include <uicomponents/tree.h>

#include <stdlib.h>
#include <string.h>

typedef struct {
    char *label; /* NULL for a free slot. */
    uic_item parent, first, last, next;
    bool container, open;
} item_data;

typedef struct { uic_item item; unsigned depth; } row_data;

struct uic_tree {
    item_data *items; /* Slot 0 is the root. */
    size_t count, capacity;
    uic_item free;    /* Free slots chained through next. */
    row_data *rows;
    size_t row_count, row_capacity;
    bool stale;
};

static bool live(const uic_tree *tree, uic_item item)
{
    return tree && item && item < tree->count && tree->items[item].label;
}

uic_tree *uic_tree_create(void)
{
    uic_tree *tree = calloc(1, sizeof(*tree));
    if (!tree) return NULL;
    tree->capacity = 16;
    tree->items = calloc(tree->capacity, sizeof(*tree->items));
    if (!tree->items) {
        free(tree);
        return NULL;
    }
    tree->count = 1;
    tree->items[0].container = tree->items[0].open = true;
    return tree;
}

void uic_tree_destroy(uic_tree *tree)
{
    if (!tree) return;
    for (size_t i = 1; i < tree->count; ++i) free(tree->items[i].label);
    free(tree->items);
    free(tree->rows);
    free(tree);
}

uic_item uic_tree_add(uic_tree *tree, uic_item parent, const char *label, bool container)
{
    if (!tree || !label || (parent && (!live(tree, parent) || !tree->items[parent].container))) {
        return UIC_ITEM_NONE;
    }
    const size_t size = strlen(label) + 1;
    char *copy = malloc(size);
    if (!copy) return UIC_ITEM_NONE;
    memcpy(copy, label, size);
    uic_item item = tree->free;
    if (item) {
        tree->free = tree->items[item].next;
    } else {
        if (tree->count == tree->capacity) {
            item_data *items = realloc(tree->items, tree->capacity * 2 * sizeof(*items));
            if (!items) {
                free(copy);
                return UIC_ITEM_NONE;
            }
            tree->items = items;
            tree->capacity *= 2;
        }
        item = (uic_item)tree->count++;
    }
    tree->items[item] = (item_data){.label = copy, .parent = parent, .container = container};
    item_data *owner = &tree->items[parent];
    if (owner->last) tree->items[owner->last].next = item;
    else owner->first = item;
    owner->last = item;
    tree->stale = true;
    return item;
}

static void release_children(uic_tree *tree, uic_item parent)
{
    for (uic_item child = tree->items[parent].first, next; child; child = next) {
        release_children(tree, child);
        next = tree->items[child].next;
        free(tree->items[child].label);
        tree->items[child] = (item_data){.next = tree->free};
        tree->free = child;
    }
    tree->items[parent].first = tree->items[parent].last = UIC_ITEM_NONE;
}

void uic_tree_clear(uic_tree *tree, uic_item item)
{
    if (!tree || (item && !live(tree, item))) return;
    release_children(tree, item);
    tree->stale = true;
}

const char *uic_tree_label(const uic_tree *tree, uic_item item)
{
    return live(tree, item) ? tree->items[item].label : NULL;
}

bool uic_tree_is_container(const uic_tree *tree, uic_item item)
{
    return live(tree, item) && tree->items[item].container;
}

bool uic_tree_is_open(const uic_tree *tree, uic_item item)
{
    return live(tree, item) && tree->items[item].open;
}

uic_item uic_tree_parent(const uic_tree *tree, uic_item item)
{
    return live(tree, item) ? tree->items[item].parent : UIC_ITEM_NONE;
}

uic_item uic_tree_first_child(const uic_tree *tree, uic_item item)
{
    return tree && (!item || live(tree, item)) ? tree->items[item].first : UIC_ITEM_NONE;
}

uic_item uic_tree_next_sibling(const uic_tree *tree, uic_item item)
{
    return live(tree, item) ? tree->items[item].next : UIC_ITEM_NONE;
}

bool uic_tree_set_open(uic_tree *tree, uic_item item, bool open)
{
    if (!uic_tree_is_container(tree, item) || tree->items[item].open == open) return false;
    tree->items[item].open = open;
    tree->stale = true;
    return true;
}

static void collect(uic_tree *tree, uic_item parent, unsigned depth)
{
    for (uic_item item = tree->items[parent].first; item; item = tree->items[item].next) {
        if (tree->row_count == tree->row_capacity) {
            const size_t capacity = tree->row_capacity ? tree->row_capacity * 2 : 64;
            row_data *rows = realloc(tree->rows, capacity * sizeof(*rows));
            if (!rows) return;
            tree->rows = rows;
            tree->row_capacity = capacity;
        }
        tree->rows[tree->row_count++] = (row_data){item, depth};
        if (tree->items[item].open) collect(tree, item, depth + 1);
    }
}

static void refresh(uic_tree *tree)
{
    if (!tree->stale) return;
    tree->row_count = 0;
    collect(tree, UIC_ITEM_NONE, 0);
    tree->stale = false;
}

size_t uic_tree_row_count(uic_tree *tree)
{
    if (!tree) return 0;
    refresh(tree);
    return tree->row_count;
}

uic_item uic_tree_row(uic_tree *tree, size_t row, unsigned *depth)
{
    if (row >= uic_tree_row_count(tree)) return UIC_ITEM_NONE;
    if (depth) *depth = tree->rows[row].depth;
    return tree->rows[row].item;
}

size_t uic_tree_row_of(uic_tree *tree, uic_item item)
{
    for (size_t i = 0; i < uic_tree_row_count(tree); ++i) {
        if (tree->rows[i].item == item) return i;
    }
    return SIZE_MAX;
}
