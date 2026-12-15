/**
 * @file set.c
 * @brief Minimal Set ABI implementation.
 *
 * Provides a persistent Set with value-based deduplication and deterministic shared ordering.
 */

#include "../include/reml_runtime.h"
#include <stdlib.h>

/**
 * @brief Allocates storage for a Set's element array.
 *
 * @param capacity Number of slots. A nonpositive capacity returns NULL without allocating.
 * @return Allocated element array, or NULL if capacity is nonpositive.
 *
 * @note Panics without returning if calloc fails.
 */
static void** reml_set_alloc_items(int64_t capacity) {
    if (capacity <= 0) {
        return NULL;
    }

    void** items = (void**)calloc((size_t)capacity, sizeof(void*));
    if (items == NULL) {
        panic("Set allocation failed");
    }
    return items;
}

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
    return set;
}

/**
 * @brief Checks Set membership using value equality.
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
    for (int64_t i = 0; i < set->len; i++) {
        if (reml_collection_key_equals_with_layout(layout, (uintptr_t)set->items[i], (uintptr_t)value_ptr)) {
            return 1;
        }
    }
    return 0;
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
 * @brief Returns a new Set containing the added element.
 *
 * @param set_ptr Non-null source Set.
 * @param value_ptr Element pointer to add.
 * @return New Set reflecting the addition.
 *
 * @note Preserves the original Set by returning a new persistent object.
 * @note The new Set retains the copied elements and the new element if it was absent.
 * @note Panics without returning if set_ptr is NULL.
 */
void* reml_set_insert(void* set_ptr, void* value_ptr) {
    if (set_ptr == NULL) {
        panic("set insert target is null");
    }

    reml_set_t* set = (reml_set_t*)set_ptr;
    const reml_collection_key_layout_t* layout = reml_collection_key_layout(set);
    int64_t equal_index = -1;
    int64_t insertion_index = set->len;
    for (int64_t i = 0; i < set->len; i++) {
        uintptr_t key = (uintptr_t)value_ptr;
        uintptr_t current = (uintptr_t)set->items[i];
        if (insertion_index == set->len && reml_collection_key_order_with_layout(layout, key, current) < 0) {
            insertion_index = i;
        }
        if (reml_collection_key_equals_with_layout(layout, key, current)) {
            equal_index = i;
            break;
        }
    }

    bool insert = equal_index < 0;
    int64_t new_len = set->len + (insert ? 1 : 0);
    reml_set_t* next = (reml_set_t*)mem_alloc(sizeof(reml_set_t));
    reml_set_type_tag(next, REML_TAG_SET);
    next->len = new_len;
    next->capacity = new_len;
    next->items = reml_set_alloc_items(new_len);
    reml_collection_key_layout_inherit(next, set);

    int64_t output = 0;
    for (int64_t i = 0; i < set->len; i++) {
        if (insert && i == insertion_index) {
            next->items[output++] = value_ptr;
            inc_ref(value_ptr);
        }
        next->items[output++] = set->items[i];
        inc_ref(set->items[i]);
    }
    if (insert && insertion_index == set->len) {
        next->items[output] = value_ptr;
        inc_ref(value_ptr);
    }

    return next;
}

void* reml_set_insert_collected(void* set_ptr, void* value_ptr) {
    return reml_set_insert(set_ptr, value_ptr);
}
