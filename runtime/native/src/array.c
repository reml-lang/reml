/**
 * array.c - Array literal construction.
 *
 * Minimal API for array literals.
 * Elements are reference-counted heap pointers retained with inc_ref during creation.
 */

#include "../include/reml_runtime.h"
#include <stdio.h>
#include <stdlib.h>

/**
 * @brief Allocates zero-initialized storage for array elements.
 *
 * @param[in] len Number of elements to allocate.
 * @return Allocated element array, or NULL if `len <= 0`.
 * @note Calls `panic` if allocation fails.
 */
static void** reml_array_alloc_items(int64_t len) {
    if (len <= 0) {
        return NULL;
    }

    void** items = (void**)calloc((size_t)len, sizeof(void*));
    if (items == NULL) {
        panic("Array allocation failed");
    }
    return items;
}

static const reml_array_t* require_array(void* value) {
    if (value == NULL || reml_get_type_tag(value) != REML_TAG_ARRAY) {
        panic("array target is not an array");
    }
    return value;
}

int64_t reml_array_length(void* value) {
    return require_array(value)->len;
}

static bool array_contains_index(const reml_array_t* array, int64_t index) {
    return index >= 0 && index < array->len;
}

void* reml_array_get(void* value, int64_t index) {
    const reml_array_t* array = require_array(value);
    if (!array_contains_index(array, index)) {
        panic("index out of bounds");
    }
    return array->items[index];
}

void* reml_array_get_propagating(void* value, int64_t index) {
    const reml_array_t* array = require_array(value);
    if (array_contains_index(array, index)) {
        return array->items[index];
    }
    static const char message[] = "array index is out of range";
    reml_panic_raise(message, sizeof(message) - 1);
    return NULL;
}

/* Retains the interior elements and returns an independent array. */
void* reml_array_slice(void* value, int64_t front, int64_t back) {
    const reml_array_t* array = require_array(value);
    if (front < 0 || back < 0 || front > array->len || back > array->len - front) {
        panic("array slice out of bounds");
    }
    int64_t length = array->len - front - back;
    return reml_array_from(length, length == 0 ? NULL : array->items + front);
}

/* The LLVM bridge fills every slot before publishing the array. */
void* reml_c_struct_array_new_v1(int64_t length) {
    if (length <= 0) {
        panic("C struct array requires a positive length");
    }
    reml_array_t* array = mem_alloc(sizeof(*array));
    reml_set_type_tag(array, REML_TAG_ARRAY);
    array->len = length;
    array->items = reml_array_alloc_items(length);
    return array;
}

/**
 * @brief Creates a Reml array from a sequence of element pointers.
 *
 * @param[in] len Nonnegative array length.
 * @param[in] items Element pointers. Must be non-null when `len > 0`.
 * @return Newly created Reml array object.
 * @note Calls `panic` if `len < 0` or `len > 0 && items == NULL`.
 * @note Calls `inc_ref` on non-null elements when creating the array.
 */
void* reml_array_from(int64_t len, void** items) {
    if (len < 0) {
        panic("array length is negative");
    }

#ifdef DEBUG
    fprintf(stderr, "[DEBUG] reml_array_from: len=%lld\n", (long long)len);
#endif

    if (len > 0 && items == NULL) {
        panic("array items are null");
    }

    reml_array_t* array = (reml_array_t*)mem_alloc(sizeof(reml_array_t));
    reml_set_type_tag(array, REML_TAG_ARRAY);
    array->len = len;
    array->items = reml_array_alloc_items(len);

#ifdef DEBUG
    fprintf(stderr, "[DEBUG] reml_array_from: array=%p items=%p\n",
            (void*)array, (void*)array->items);
#endif

    for (int64_t i = 0; i < len; i++) {
#ifdef DEBUG
        fprintf(stderr, "[DEBUG] reml_array_from: idx=%lld (before read)\n",
                (long long)i);
#endif
        void* item = items[i];
#ifdef DEBUG
        fprintf(stderr, "[DEBUG] reml_array_from: idx=%lld item=%p (after read)\n",
                (long long)i, item);
#endif
        array->items[i] = item;
        if (item != NULL) {
            inc_ref(item);
        }
#ifdef DEBUG
        fprintf(stderr, "[DEBUG] reml_array_from: idx=%lld inc_ref done\n",
                (long long)i);
#endif
    }

    return array;
}

void* reml_array_from_bytes(const uint8_t* bytes, int64_t len) {
    if (len < 0) {
        panic("array length is negative");
    }
    if (len > 0 && bytes == NULL) {
        panic("array bytes are null");
    }

    reml_array_t* array = (reml_array_t*)mem_alloc(sizeof(reml_array_t));
    reml_set_type_tag(array, REML_TAG_ARRAY);
    array->len = len;
    array->items = reml_array_alloc_items(len);

    for (int64_t i = 0; i < len; i++) {
        array->items[i] = reml_box_i64((int64_t)bytes[i]);
    }

    return array;
}

static void reml_array_raise_literal(const char* message, size_t len) {
    reml_panic_raise(message, (int64_t)len);
}

static void* reml_array_replacing_element(
    void* array,
    int64_t length,
    int64_t index,
    void* value
) {
    const reml_array_t* src = require_array(array);
    reml_array_t* dst = (reml_array_t*)mem_alloc(sizeof(reml_array_t));
    reml_set_type_tag(dst, REML_TAG_ARRAY);
    dst->len = length;
    dst->items = reml_array_alloc_items(length);

    for (int64_t pos = 0; pos < length; pos++) {
        void* element = (pos == index) ? value : src->items[pos];
        dst->items[pos] = element;
        if (element != NULL) {
            inc_ref(element);
        }
    }
    return dst;
}

void* reml_std_collections_array_map_v1(void* array, void* callback) {
    int64_t length = reml_array_length(array);
    if (length <= 0) {
        return reml_array_from(0, NULL);
    }

    void** elements = (void**)calloc((size_t)length, sizeof(void*));
    if (elements == NULL) {
        static const char msg[] = "array allocation failed";
        reml_array_raise_literal(msg, sizeof(msg) - 1);
        return NULL;
    }

    uint64_t before = reml_panic_generation();
    int64_t count = 0;
    for (int64_t index = 0; index < length; index++) {
        void* argument = reml_array_get(array, index);
        void* args[1] = { argument };
        elements[count++] = reml_call_propagating(callback, 1, args);
        if (reml_panic_generation() != before) {
            break;
        }
    }

    void* mapped = (reml_panic_generation() == before)
        ? reml_array_from(length, elements)
        : NULL;
    for (int64_t i = 0; i < count; i++) {
        dec_ref(elements[i]);
    }
    free(elements);
    return mapped;
}

void reml_fixed_array_write_checked_v1(void** slot, int64_t index, void* value) {
    void* array = *slot;
    int64_t length = reml_array_length(array);
    if (index < 0 || index >= length) {
        static const char msg[] = "array index is out of range";
        reml_array_raise_literal(msg, sizeof(msg) - 1);
        return;
    }
    void* updated = reml_array_replacing_element(array, length, index, value);
    if (updated != NULL) {
        *slot = updated;
        dec_ref(array);
    }
}

void reml_fixed_matrix_write_checked_v1(
    void** slot,
    int64_t row,
    int64_t column,
    void* value
) {
    void* matrix = *slot;
    int64_t rows = reml_array_length(matrix);
    if (row < 0 || row >= rows) {
        static const char msg[] = "array index is out of range";
        reml_array_raise_literal(msg, sizeof(msg) - 1);
        return;
    }
    void* old_row = reml_array_get(matrix, row);
    int64_t columns = reml_array_length(old_row);
    if (column < 0 || column >= columns) {
        static const char msg[] = "array index is out of range";
        reml_array_raise_literal(msg, sizeof(msg) - 1);
        return;
    }
    void* new_row = reml_array_replacing_element(old_row, columns, column, value);
    if (new_row == NULL) {
        return;
    }
    void* updated = reml_array_replacing_element(matrix, rows, row, new_row);
    dec_ref(new_row);
    if (updated != NULL) {
        *slot = updated;
        dec_ref(matrix);
    }
}
