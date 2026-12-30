/**
 * @file record.c
 * @brief Record literal construction API.
 *
 * Minimal API for record literals.
 * Treats field values as reference-counted heap pointers and retains them with inc_ref during construction.
 */

#include "../include/reml_runtime.h"
#include <stdio.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

typedef struct reml_object_finalizer_entry {
    void* object;
    void* context;
    reml_object_finalizer_fn finalizer;
    struct reml_object_finalizer_entry* next;
} reml_object_finalizer_entry_t;

/* Places the typed payload's dedicated node at the end of the same allocation.
 * A private marker distinguishes it from ordinary registry nodes with separate heap ownership.
 */
typedef struct reml_inline_finalizer_entry {
    reml_object_finalizer_entry_t node;
    reml_object_finalizer_fn typed_finalizer;
} reml_inline_finalizer_entry_t;

_Static_assert(_Alignof(reml_inline_finalizer_entry_t) <= 8,
               "typed finalizer node must fit the native allocator alignment");

static int reml_inline_object_finalize(void* context) {
    reml_inline_finalizer_entry_t* entry = context;
    return entry->typed_finalizer(entry->node.object);
}

/* Shares layout and release with the public allocator. Rust handles termination if allocation returns NULL. */
void* reml_private_mem_alloc_try(size_t size);

static reml_object_finalizer_entry_t* reml_object_finalizer_head = NULL;
static atomic_flag reml_object_finalizer_lock = ATOMIC_FLAG_INIT;
/* Number of registered entries. When zero, releasing an object skips the registry and its lock. */
static atomic_size_t reml_object_finalizer_count = 0;

static void reml_object_finalizer_acquire(void) {
    while (atomic_flag_test_and_set_explicit(
        &reml_object_finalizer_lock,
        memory_order_acquire
    )) {
    }
}

static void reml_object_finalizer_release(void) {
    atomic_flag_clear_explicit(&reml_object_finalizer_lock, memory_order_release);
}

/* Connect only the tail node to the registry before exposing the new object to the caller. */
#if defined(__GNUC__) || defined(__clang__)
__attribute__((visibility("hidden")))
#endif
void* reml_private_object_alloc_with_finalizer(
    size_t size,
    reml_object_finalizer_fn finalizer
) {
    if (finalizer == NULL || size > SIZE_MAX - 7) return NULL;
    size_t aligned_size = (size + 7) & ~(size_t)7;
    if (aligned_size > SIZE_MAX - sizeof(reml_inline_finalizer_entry_t) -
                       sizeof(reml_object_header_t)) return NULL;
    void* object = reml_private_mem_alloc_try(
        aligned_size + sizeof(reml_inline_finalizer_entry_t)
    );
    if (object == NULL) return NULL;
    reml_inline_finalizer_entry_t* entry =
        (reml_inline_finalizer_entry_t*)((char*)object + aligned_size);
    entry->node.object = object;
    entry->node.context = entry;
    entry->node.finalizer = reml_inline_object_finalize;
    entry->typed_finalizer = finalizer;
    /* The allocator returned a fresh, unpublished object, so it has no existing registration. */
    reml_object_finalizer_acquire();
    entry->node.next = reml_object_finalizer_head;
    reml_object_finalizer_head = &entry->node;
    atomic_fetch_add(&reml_object_finalizer_count, 1);
    reml_object_finalizer_release();
    return object;
}

bool reml_object_register_finalizer(
    void* object,
    void* context,
    reml_object_finalizer_fn finalizer
) {
    if (object == NULL || context == NULL || finalizer == NULL) {
        return false;
    }
    reml_object_finalizer_entry_t* entry =
        (reml_object_finalizer_entry_t*)malloc(sizeof(*entry));
    if (entry == NULL) return false;
    entry->object = object;
    entry->context = context;
    entry->finalizer = finalizer;

    reml_object_finalizer_acquire();
    for (reml_object_finalizer_entry_t* cursor = reml_object_finalizer_head;
         cursor != NULL;
         cursor = cursor->next) {
        if (cursor->object == object) {
            reml_object_finalizer_release();
            free(entry);
            return false;
        }
    }
    entry->next = reml_object_finalizer_head;
    reml_object_finalizer_head = entry;
    atomic_fetch_add(&reml_object_finalizer_count, 1);
    reml_object_finalizer_release();
    return true;
}

int reml_object_run_finalizer(void* object, bool* was_registered) {
    if (was_registered != NULL) *was_registered = false;
    if (object == NULL) return 0;
    // An entry for this object was counted before its last owner was dropped, so zero is conclusive.
    if (atomic_load_explicit(&reml_object_finalizer_count, memory_order_acquire) == 0) return 0;
    reml_object_finalizer_acquire();
    reml_object_finalizer_entry_t** cursor = &reml_object_finalizer_head;
    reml_object_finalizer_entry_t* selected = NULL;
    while (*cursor != NULL) {
        if ((*cursor)->object == object) {
            selected = *cursor;
            *cursor = selected->next;
            atomic_fetch_sub(&reml_object_finalizer_count, 1);
            break;
        }
        cursor = &(*cursor)->next;
    }
    reml_object_finalizer_release();
    if (selected == NULL) return 0;
    if (was_registered != NULL) *was_registered = true;
    bool inline_entry = selected->finalizer == reml_inline_object_finalize;
    reml_object_finalizer_fn finalizer = selected->finalizer;
    void* context = selected->context;
    if (inline_entry) {
        finalizer = ((reml_inline_finalizer_entry_t*)context)->typed_finalizer;
        context = selected->object;
    }
    /* Call the same callback directly to avoid a dispatcher frame during recursive Drop. */
    int result = finalizer(context);
    if (!inline_entry) free(selected);
    return result;
}

/**
 * @brief Allocates the array of Record value slots.
 *
 * @param field_count Number of fields. A nonpositive count returns NULL without allocating.
 * @return Allocated value slots, or NULL if field_count is nonpositive.
 *
 * @note Panics without returning if calloc fails.
 */
static void** reml_record_alloc_values(int64_t field_count) {
    if (field_count <= 0) {
        return NULL;
    }

    void** values = (void**)calloc((size_t)field_count, sizeof(void*));
    if (values == NULL) {
        panic("Record allocation failed");
    }
    return values;
}

/**
 * @brief Creates a Record object from an array of field values.
 *
 * @param field_count Nonnegative field count.
 * @param values Field value array. Must be non-null if field_count is positive.
 * @return Opaque pointer to the new Record object.
 *
 * @note Calls inc_ref on each non-null field value when storing it.
 * @note Panics without returning if the arguments are invalid.
 */
static void reml_record_init(reml_record_t* record, int64_t field_count, void** values) {
    if (field_count < 0) {
        panic("record field_count is negative");
    }
    if (field_count > 0 && values == NULL) {
        panic("record values are null");
    }

#ifdef DEBUG
    fprintf(stderr, "[DEBUG] reml_record_from: field_count=%lld\n",
            (long long)field_count);
#endif

    record->field_count = field_count;
    record->values = reml_record_alloc_values(field_count);

    for (int64_t i = 0; i < field_count; i++) {
        void* value = values[i];
#ifdef DEBUG
        fprintf(stderr, "[DEBUG] reml_record_from: slot=%lld value=%p\n",
                (long long)i, value);
#endif
        record->values[i] = value;
        if (value != NULL) {
            inc_ref(value);
        }
    }

}

enum { REML_RECORD_INLINE_FIELDS = 12 };

void* reml_record_from(int64_t field_count, void** values) {
    if (field_count < 0) {
        panic("record field_count is negative");
    }
    if (field_count > 0 && values == NULL) {
        panic("record values are null");
    }
    if (field_count > 0 && field_count <= REML_RECORD_INLINE_FIELDS) {
        size_t alloc_size = sizeof(reml_record_t) + (size_t)field_count * sizeof(void*);
        reml_record_t* record = (reml_record_t*)mem_alloc(alloc_size);
        reml_set_type_tag(record, REML_TAG_RECORD);
        record->field_count = field_count;
        record->values = (void**)(record + 1);
        for (int64_t i = 0; i < field_count; i++) {
            void* value = values[i];
            record->values[i] = value;
            if (value != NULL) {
                inc_ref(value);
            }
        }
        return record;
    }
    reml_record_t* record = (reml_record_t*)mem_alloc(sizeof(reml_record_t));
    reml_set_type_tag(record, REML_TAG_RECORD);
    reml_record_init(record, field_count, values);
    return record;
}

typedef struct {
    reml_record_t record;
    void* storage;
} reml_c_struct_record_t;

void* reml_c_struct_record_from_v1(
    int64_t field_count, void** values, uint64_t size, uint64_t alignment
) {
    if (field_count < 0) {
        panic("record field_count is negative");
    }
    if (field_count > 0 && values == NULL) {
        panic("record values are null");
    }
    /* The field table and the C bytes follow the record in the same allocation. */
    const size_t header_size = sizeof(reml_c_struct_record_t);
    if ((uint64_t)field_count > (PTRDIFF_MAX - header_size) / sizeof(void*)) {
        panic("C structure layout is invalid");
    }
    const size_t head = header_size + (size_t)field_count * sizeof(void*);
    if (alignment == 0 || (alignment & (alignment - 1)) != 0 ||
        alignment > PTRDIFF_MAX - head ||
        size == 0 || size > PTRDIFF_MAX - head - (alignment - 1)) {
        panic("C structure layout is invalid");
    }
    /* The payload and the head are aligned to a pointer, so only wider alignments need padding. */
    const size_t slack = alignment > sizeof(void*) ? (size_t)(alignment - 1) : 0;
    reml_c_struct_record_t* value = mem_alloc(head + slack + (size_t)size);
    reml_set_type_tag(value, REML_TAG_C_STRUCT);
    value->record.field_count = field_count;
    value->record.values = (void**)(value + 1);
    for (int64_t i = 0; i < field_count; i++) {
        value->record.values[i] = values[i];
        if (values[i] != NULL) {
            inc_ref(values[i]);
        }
    }
    char* tail = (char*)value + head;
    size_t padding = (size_t)(-(uintptr_t)tail & (alignment - 1));
    // `mem_alloc` returns zeroed memory, so the padding between C fields is zero.
    value->storage = tail + padding;
    return value;
}

void* reml_c_struct_storage_v1(void* value) {
    if (value == NULL || (REML_GET_HEADER(value)->type_tag & REML_TYPE_TAG_MASK) != REML_TAG_C_STRUCT) {
        panic("C structure storage target is invalid");
    }
    return ((reml_c_struct_record_t*)value)->storage;
}

static bool same_layout_fields(void* expected, void* observed) {
    reml_list_node_t* left = expected;
    reml_list_node_t* right = observed;
    while (left != NULL && right != NULL) {
        if (reml_get_type_tag(left) != REML_TAG_LIST ||
            reml_get_type_tag(right) != REML_TAG_LIST ||
            !reml_structural_value_equals((uintptr_t)left->head, (uintptr_t)right->head)) {
            return false;
        }
        left = left->tail;
        right = right->tail;
    }
    return left == right;
}

void* reml_c_struct_validate_layout_v1(void* expected, void* observed) {
    const reml_record_t* left = expected;
    const reml_record_t* right = observed;
    // 構造レコードの語彙順は align, fields, name, size。
    if (reml_get_type_tag(expected) == REML_TAG_RECORD &&
        reml_get_type_tag(observed) == REML_TAG_RECORD &&
        left->field_count == 4 && right->field_count == 4 &&
        reml_structural_value_equals((uintptr_t)left->values[0], (uintptr_t)right->values[0]) &&
        same_layout_fields(left->values[1], right->values[1]) &&
        reml_structural_value_equals((uintptr_t)left->values[2], (uintptr_t)right->values[2]) &&
        reml_structural_value_equals((uintptr_t)left->values[3], (uintptr_t)right->values[3])) {
        return reml_result_ok_payload(NULL);
    }
    static const char message[] = "C 構造体の配置が一致しません";
    void* payload = reml_box_string((reml_string_t){message, sizeof(message) - 1});
    void* error = reml_result_err_payload(payload);
    dec_ref(payload);
    return error;
}

void* reml_record_get(void* record_ptr, int64_t index) {
    if (record_ptr == NULL || reml_get_type_tag(record_ptr) != REML_TAG_RECORD) {
        panic("record access target is not a record");
    }
    reml_record_t* record = (reml_record_t*)record_ptr;
    if (index < 0 || index >= record->field_count) {
        panic("record field index out of bounds");
    }
    return record->values[index];
}

void* reml_record_from_owned(int64_t count, void** fields) {
    void* record = reml_record_from(count, fields);
    if (fields != NULL && count > 0) {
        for (int64_t i = 0; i < count; i++) {
            if (fields[i] != NULL) {
                dec_ref(fields[i]);
            }
        }
    }
    return record;
}

bool reml_record_get_checked(void* value, size_t index, size_t expected_fields, void** out_field) {
    if (value == NULL || out_field == NULL || reml_get_type_tag(value) != REML_TAG_RECORD) {
        return false;
    }
    const reml_record_t* record = (const reml_record_t*)value;
    if (record->field_count != (int64_t)expected_fields || record->values == NULL) {
        return false;
    }
    if (index >= expected_fields) {
        return false;
    }
    *out_field = record->values[index];
    return true;
}

bool reml_record_replace_field(void* record_ptr, size_t index, void* value) {
    if (record_ptr == NULL || reml_get_type_tag(record_ptr) != REML_TAG_RECORD) {
        return false;
    }
    reml_record_t* record = (reml_record_t*)record_ptr;
    if (record->field_count < 0 || index >= (size_t)record->field_count || record->values == NULL) {
        return false;
    }
    if (value != NULL) {
        inc_ref(value);
    }
    void* previous = record->values[index];
    record->values[index] = value;
    if (previous != NULL) {
        dec_ref(previous);
    }
    return true;
}

bool reml_duration_decode(void* value, uint64_t* out_seconds, uint32_t* out_nanos) {
    if (value == NULL || out_seconds == NULL || out_nanos == NULL) {
        return false;
    }
    if (reml_get_type_tag(value) != REML_TAG_RECORD) {
        return false;
    }
    void* seconds_val = reml_field_access(value, "0");
    void* nanos_val = reml_field_access(value, "1");
    if (seconds_val == NULL || nanos_val == NULL ||
        reml_get_type_tag(seconds_val) != REML_TAG_INT ||
        reml_get_type_tag(nanos_val) != REML_TAG_INT) {
        return false;
    }
    int64_t seconds = reml_unbox_i64(seconds_val);
    int64_t nanos = reml_unbox_i64(nanos_val);
    if (seconds < 0 || nanos < 0 || nanos >= 1000000000) {
        return false;
    }
    *out_seconds = (uint64_t)seconds;
    *out_nanos = (uint32_t)nanos;
    return true;
}
