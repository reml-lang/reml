/**
 * @file set.c
 * @brief Minimal Set ABI implementation.
 *
 * Provides a persistent Set with value-based deduplication and deterministic shared ordering.
 */

#include "../include/reml_runtime.h"
#include <stdlib.h>

/**
 * @brief Creates an empty Set object.
 *
 * @return Opaque pointer to a Set with no elements.
 */
void* reml_set_new(void) {
    reml_set_t* set = (reml_set_t*)mem_alloc(sizeof(reml_set_t));
    reml_set_type_tag(set, REML_TAG_SET);
    set->len = 0;
    set->capacity = 0;
    set->items = NULL;
    set->root = NULL;
    return set;
}

/**
 * @brief Checks Set membership using value equality.
 *
 * Looks the value up in the balanced tree, so the cost is O(log n).
 *
 * @param set_ptr Non-null Set to inspect.
 * @param value_ptr Element pointer to look up.
 * @return One if present, zero otherwise.
 *
 * @note Panics without returning if set_ptr is NULL.
 */
int32_t reml_set_contains(void* set_ptr, void* value_ptr) {
    if (set_ptr == NULL) {
        panic("set contains target is null");
    }

    reml_set_t* set = (reml_set_t*)set_ptr;
    const reml_collection_key_layout_t* layout = reml_collection_key_layout(set);
    return reml_map_tree_find(set->root, (uintptr_t)value_ptr, layout, NULL) ? 1 : 0;
}

/**
 * @brief Returns the number of elements in the Set.
 *
 * @param set_ptr Non-null Set to inspect.
 * @return Current element count.
 *
 * @note Panics without returning if set_ptr is NULL.
 */
int64_t reml_set_len(void* set_ptr) {
    if (set_ptr == NULL) {
        panic("set len target is null");
    }

    reml_set_t* set = (reml_set_t*)set_ptr;
    return set->len;
}

/**
 * @brief Returns the elements in order, building the array on first use.
 *
 * Versions of a set share a tree, so the array is only needed by callers that read every
 * element. The array is published with a compare-and-swap. A caller that loses the race frees
 * its copy and uses the winner's.
 *
 * @param set_ptr Set to read. Null yields null.
 * @return Borrowed element array of `len` entries, or NULL for an empty set.
 */
void** reml_set_items(void* set_ptr) {
    reml_set_t* set = (reml_set_t*)set_ptr;
    if (set == NULL || set->len <= 0) {
        return NULL;
    }
    void** current = __atomic_load_n(&set->items, __ATOMIC_ACQUIRE);
    if (current != NULL) {
        return current;
    }
    void** built = (void**)calloc((size_t)set->len, sizeof(void*));
    if (built == NULL) {
        panic("Set allocation failed");
    }
    int64_t count = reml_map_tree_keys((const reml_map_node_t*)set->root, (uintptr_t*)built);
    if (count != set->len) {
        // The tree and the recorded length disagree. Report no elements rather than garbage.
        free(built);
        return NULL;
    }
    for (int64_t i = 0; i < count; i++) {
        inc_ref(built[i]);
    }
    void** expected = NULL;
    if (__atomic_compare_exchange_n(
            &set->items, &expected, built, false, __ATOMIC_RELEASE, __ATOMIC_ACQUIRE)) {
        return built;
    }
    for (int64_t i = 0; i < count; i++) {
        dec_ref(built[i]);
    }
    free(built);
    return expected;
}

/**
 * @brief Returns a new Set containing the added element.
 *
 * Shares the tree of the source set and copies only the path to the new element, so the cost is
 * O(log n) and the source set is unchanged.
 *
 * @param set_ptr Non-null source Set.
 * @param value_ptr Element pointer to add.
 * @return New Set reflecting the addition.
 *
 * @note If an equal element is already present, the new Set keeps the existing element.
 * @note Panics without returning if set_ptr is NULL.
 */
void* reml_set_insert(void* set_ptr, void* value_ptr) {
    if (set_ptr == NULL) {
        panic("set insert target is null");
    }

    reml_set_t* set = (reml_set_t*)set_ptr;
    const reml_collection_key_layout_t* layout = reml_collection_key_layout(set);
    bool present = reml_map_tree_find(set->root, (uintptr_t)value_ptr, layout, NULL);

    reml_set_t* next = (reml_set_t*)mem_alloc(sizeof(reml_set_t));
    reml_set_type_tag(next, REML_TAG_SET);
    next->items = NULL;
    if (present) {
        next->root = (struct reml_map_node*)reml_map_tree_retain((reml_map_node_t*)set->root);
        next->len = set->len;
    } else {
        next->root = (struct reml_map_node*)reml_map_tree_insert(
            (const reml_map_node_t*)set->root, (uintptr_t)value_ptr, 0, layout);
        next->len = set->len + 1;
    }
    next->capacity = next->len;
    reml_collection_key_layout_inherit(next, set);
    return next;
}

void* reml_set_insert_collected(void* set_ptr, void* value_ptr) {
    return reml_set_insert(set_ptr, value_ptr);
}
