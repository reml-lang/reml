/**
 * @file tuple.c
 * @brief Tuple literal construction and element access.
 *
 * Minimal API for tuple literals.
 * Treats elements as reference-counted heap pointers and retains them with inc_ref during construction.
 */

#include "../include/reml_runtime.h"
#include <stdio.h>
#include <stdlib.h>

/**
 * @brief Allocates the array that stores Tuple elements.
 *
 * @param len Element count. A nonpositive count returns NULL without allocating.
 * @return Allocated element array, or NULL if len is nonpositive.
 *
 * @note Panics without returning if calloc fails.
 */
static void** reml_tuple_alloc_items(int64_t len) {
    if (len <= 0) {
        return NULL;
    }

    void** items = (void**)calloc((size_t)len, sizeof(void*));
    if (items == NULL) {
        panic("Tuple allocation failed");
    }
    return items;
}

/**
 * @brief Creates a Tuple object from an array of element pointers.
 *
 * @param len Nonnegative element count.
 * @param items Array of element pointers. Must be non-null if len is positive.
 * @return Opaque pointer to the new Tuple object.
 *
 * @note Calls inc_ref on each non-null element when storing it.
 * @note Panics without returning if the arguments are invalid.
 */
void* reml_tuple_from(int64_t len, void** items) {
    if (len < 0) {
        panic("tuple length is negative");
    }
    if (len > 0 && items == NULL) {
        panic("tuple items are null");
    }

    reml_tuple_t* tuple = (reml_tuple_t*)mem_alloc(sizeof(reml_tuple_t));
    reml_set_type_tag(tuple, REML_TAG_TUPLE);
    tuple->len = len;
    tuple->items = reml_tuple_alloc_items(len);

    for (int64_t i = 0; i < len; i++) {
        void* item = items[i];
        tuple->items[i] = item;
        if (item != NULL) {
            inc_ref(item);
        }
    }

    return tuple;
}

/**
 * @brief Returns the Tuple element pointer at the given index.
 *
 * @param tuple_ptr Non-null pointer to the Tuple object.
 * @param index Zero-based index.
 * @return Element pointer at index.
 *
 * @note Panics if tuple_ptr does not point to a Tuple or index is out of bounds.
 */
void* reml_tuple_get(void* tuple_ptr, int64_t index) {
#ifdef DEBUG
    fprintf(stderr, "[DEBUG] reml_tuple_get: tuple=%p index=%lld\n",
            tuple_ptr, (long long)index);
#endif
    if (tuple_ptr == NULL) {
        panic("tuple get target is null");
    }
    if (reml_get_type_tag(tuple_ptr) != REML_TAG_TUPLE) {
        panic("tuple get type tag mismatch");
    }

    reml_tuple_t* tuple = (reml_tuple_t*)tuple_ptr;
    if (index < 0 || index >= tuple->len) {
        panic("tuple index out of bounds");
    }
    if (tuple->items == NULL) {
        panic("tuple items are null");
    }
    return tuple->items[index];
}
