/**
 * @file refcount.c
 * @brief Reference-counted memory management.
 *
 * Phase 1 provides reference-counted memory management.
 * It increments and decrements heap object reference counts, then dispatches
 * to the type-specific destructor when the count reaches zero.
 *
 * Reference counts use atomic operations to support sharing between workers.
 * Reference cycle detection is a separate improvement.
 */

#include "../include/reml_runtime.h"
#include "../include/reml_atomic.h"
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* ========== Debug support ========== */

#ifdef DEBUG
// Counts reference count operations in debug builds only.
static atomic_size_t inc_ref_count = 0;
static atomic_size_t dec_ref_count = 0;
static atomic_size_t destroy_count = 0;

void reml_debug_print_refcount_stats(void) {
    size_t incs = atomic_load(&inc_ref_count);
    size_t decs = atomic_load(&dec_ref_count);
    size_t destroys = atomic_load(&destroy_count);
    fprintf(stderr, "[DEBUG] Refcount stats: inc_ref=%zu, dec_ref=%zu, destroy=%zu\n",
            incs, decs, destroys);
}
#endif

/* ========== Forward declarations for type-specific destructors ========== */

static void destroy_string(void* ptr);
static void destroy_tuple(void* ptr);
static void destroy_record(void* ptr);
static void destroy_array(void* ptr);
static void destroy_closure(void* ptr);
static void destroy_adt(void* ptr);
static void destroy_set(void* ptr);
static void destroy_generator(void* ptr);
static void destroy_generator_from_fn(void* ptr);
static void destroy_iter_adapter(void* ptr);
static void destroy_foreign_owner(void* ptr);
static void destroy_list(void* ptr);
static void destroy_map(void* ptr);
static void destroy_cell(void* ptr);
static void destroy_ref(void* ptr);
static void destroy_table(void* ptr);
static void destroy_vec(void* ptr);
static void destroy_box(void* ptr);

/* ========== String ownership registry ========== */

typedef struct reml_owned_string_node {
    const char* data;
    size_t owners;
    struct reml_owned_string_node* next;
} reml_owned_string_node_t;

/*
 * Registered buffers are found by address through a chained hash table, so that
 * registering, retaining, and releasing a string does not scan every live string.
 * The table grows when entries outnumber buckets. Access is serialized by
 * g_owned_string_lock.
 */
enum { REML_OWNED_STRING_TABLE_INITIAL = 1024 };
static reml_owned_string_node_t** g_owned_string_buckets = NULL;
static size_t g_owned_string_mask = 0;
static size_t g_owned_string_count = 0;
static atomic_flag g_owned_string_lock = ATOMIC_FLAG_INIT;

static void reml_owned_string_acquire(void) {
    while (atomic_flag_test_and_set_explicit(&g_owned_string_lock, memory_order_acquire)) {
    }
}

static void reml_owned_string_release(void) {
    atomic_flag_clear_explicit(&g_owned_string_lock, memory_order_release);
}

static size_t reml_owned_string_hash(const char* data, size_t mask) {
    uint64_t key = (uint64_t)((uintptr_t)data >> 4);
    return (size_t)((key * 0x9E3779B97F4A7C15ull) >> 32) & mask;
}

/* Returns the chain head for the buffer. The caller must hold the lock. */
static reml_owned_string_node_t** reml_owned_string_chain(const char* data) {
    if (g_owned_string_buckets == NULL) {
        g_owned_string_buckets = (reml_owned_string_node_t**)calloc(
            REML_OWNED_STRING_TABLE_INITIAL, sizeof(*g_owned_string_buckets));
        if (g_owned_string_buckets == NULL) {
            reml_owned_string_release();
            panic("owned string registry allocation failed");
        }
        g_owned_string_mask = REML_OWNED_STRING_TABLE_INITIAL - 1;
    }
    return &g_owned_string_buckets[reml_owned_string_hash(data, g_owned_string_mask)];
}

/* Doubles the bucket array once entries outnumber buckets. The caller must hold the lock. */
static void reml_owned_string_grow(void) {
    if (g_owned_string_count <= g_owned_string_mask + 1) {
        return;
    }
    size_t next_size = (g_owned_string_mask + 1) * 2;
    reml_owned_string_node_t** next =
        (reml_owned_string_node_t**)calloc(next_size, sizeof(*next));
    if (next == NULL) {
        return; // Keep the current table; chains just get longer.
    }
    size_t next_mask = next_size - 1;
    for (size_t index = 0; index <= g_owned_string_mask; index++) {
        reml_owned_string_node_t* node = g_owned_string_buckets[index];
        while (node != NULL) {
            reml_owned_string_node_t* following = node->next;
            size_t slot = reml_owned_string_hash(node->data, next_mask);
            node->next = next[slot];
            next[slot] = node;
            node = following;
        }
    }
    free(g_owned_string_buckets);
    g_owned_string_buckets = next;
    g_owned_string_mask = next_mask;
}

/**
 * @brief Adds a string buffer to the ownership registry.
 *
 * Ignores duplicate registration of the same pointer.
 */
void reml_string_register_owned_data(const char* data) {
    if (data == NULL) {
        return;
    }
    reml_owned_string_acquire();
    reml_owned_string_node_t** chain = reml_owned_string_chain(data);
    for (reml_owned_string_node_t* cursor = *chain; cursor != NULL; cursor = cursor->next) {
        if (cursor->data == data) {
            reml_owned_string_release();
            return;
        }
    }
    reml_owned_string_node_t* node = (reml_owned_string_node_t*)malloc(sizeof(*node));
    if (node == NULL) {
        reml_owned_string_release();
        panic("owned string registry allocation failed");
    }
    node->data = data;
    node->owners = 1;
    node->next = *chain;
    *chain = node;
    g_owned_string_count += 1;
    reml_owned_string_grow();
    reml_owned_string_release();
}

/**
 * @brief Removes a string buffer from the registry.
 *
 * @return One if the entry was removed, or zero if it was unregistered.
 */
static int reml_string_take_owned_data(const char* data) {
    if (data == NULL) {
        return 0;
    }
    reml_owned_string_acquire();
    reml_owned_string_node_t* prev = NULL;
    reml_owned_string_node_t** chain = reml_owned_string_chain(data);
    reml_owned_string_node_t* cursor = *chain;
    while (cursor != NULL) {
        if (cursor->data == data) {
            if (cursor->owners > 1) {
                cursor->owners -= 1;
                reml_owned_string_release();
                return 0;
            }
            if (prev == NULL) {
                *chain = cursor->next;
            } else {
                prev->next = cursor->next;
            }
            g_owned_string_count -= 1;
            reml_owned_string_release();
            free(cursor);
            return 1;
        }
        prev = cursor;
        cursor = cursor->next;
    }
    reml_owned_string_release();
    return 0;
}

/** Promotes a borrowed view to an independent raw string owner. Static buffers are a no-op. */
void reml_string_retain(reml_string_t value) {
    reml_owned_string_acquire();
    for (reml_owned_string_node_t* cursor = *reml_owned_string_chain(value.data);
         cursor != NULL;
         cursor = cursor->next) {
        if (cursor->data == value.data) {
            if (cursor->owners == SIZE_MAX) {
                reml_owned_string_release();
                panic("string owner count overflow");
            }
            cursor->owners += 1;
            break;
        }
    }
    reml_owned_string_release();
}

/** Consumes a raw string owner and releases the buffer when the last owner is dropped. */
bool reml_string_release_checked(reml_string_t value) {
    if (value.data == NULL) {
        return value.length == 0;
    }
    if (reml_string_take_owned_data(value.data)) {
        mem_free((void*)value.data);
        return true;
    }
    return false;
}

/** Consumes a raw string owner and releases the buffer when the last owner is dropped. */
void reml_string_release(reml_string_t value) {
    (void)reml_string_release_checked(value);
}

/* ========== Reference count operations ========== */

/** Returns whether the object is never freed. Such a count does not change after publication. */
static inline bool is_permanent(const reml_object_header_t* header) {
    return (reml_atomic_u32_load(&header->refcount, memory_order_relaxed) >> 30)
        == (REML_PERMANENT_REFS >> 30);
}

/**
 * @brief Increments the reference count.
 *
 * Called when code acquires an additional object reference, such as through assignment or argument passing.
 *
 * @param ptr Object pointer immediately after its header.
 * @note A null pointer is a no-op.
 * @note The increment uses relaxed ordering because it only updates the ownership count.
 */
void inc_ref(void* ptr) {
    if (ptr == NULL) {
        // Skip null pointers.
        return;
    }
    if (reml_raw_memory_is_handle_v1(ptr)) {
        return;
    }

    // Find the header from the payload pointer.
    reml_object_header_t* header = REML_GET_HEADER(ptr);
    if (is_permanent(header)) {
        return;
    }

    uint32_t previous = reml_atomic_u32_fetch_add(
        &header->refcount, 1, memory_order_relaxed);

#ifdef DEBUG
    atomic_fetch_add(&inc_ref_count, 1);
    fprintf(stderr, "[DEBUG] inc_ref: ptr=%p, refcount=%u -> %u, type_tag=%u\n",
            ptr, previous, previous + 1, header->type_tag);
#endif
}

/** Drops one reference and returns whether the caller must destroy the object. */
static bool release_reference(void* ptr) {
    if (ptr == NULL) {
        // Skip null pointers.
        return false;
    }
    if (reml_raw_memory_is_handle_v1(ptr)) {
        return false;
    }

    // Find the header from the payload pointer.
    reml_object_header_t* header = REML_GET_HEADER(ptr);
    if (is_permanent(header)) {
        return false;
    }

    uint32_t previous = reml_atomic_u32_fetch_sub(
        &header->refcount, 1, memory_order_acq_rel);

#ifdef DEBUG
    fprintf(stderr, "[DEBUG] dec_ref: ptr=%p, refcount=%u -> %u, type_tag=%u\n",
            ptr, previous, previous - 1, header->type_tag);
#endif

#ifdef DEBUG
    atomic_fetch_add(&dec_ref_count, 1);
#endif

    // Destroy the object when its reference count reaches zero.
    return previous == 1;
}

/** Runs the steps shared by every destructor, before the object's fields are released. */
static void begin_destroy(void* ptr) {
#ifdef DEBUG
    fprintf(stderr, "[DEBUG] dec_ref: destroying object at %p (type_tag=%u)\n",
            ptr, REML_GET_HEADER(ptr)->type_tag);
    atomic_fetch_add(&destroy_count, 1);
#endif

    // Run the object's private finalizer exactly once, before destroying its fields.
    (void)reml_object_run_finalizer(ptr, NULL);

    // Remove metadata first so a reused address cannot expose old source metadata.
    reml_source_metadata_unregister(ptr);
}

/**
 * @brief Decrements the reference count.
 *
 * Called when code releases an object reference, such as at scope exit or on overwrite.
 * At zero references, dispatches to the type-specific destructor, recursively
 * releases references to child objects, and frees the memory.
 *
 * @param ptr Object pointer immediately after its header.
 * @note A null pointer is a no-op.
 */
void dec_ref(void* ptr) {
    if (release_reference(ptr)) {
        reml_object_header_t* header = REML_GET_HEADER(ptr);
        begin_destroy(ptr);

        // Dispatch to the type-specific destructor.
        switch (header->type_tag & REML_TYPE_TAG_MASK) {
            case REML_TAG_STRING:
            case REML_TAG_PATH_POSIX:
            case REML_TAG_PATH_WINDOWS:
                destroy_string(ptr);
                break;
            case REML_TAG_TUPLE:
                destroy_tuple(ptr);
                break;
            case REML_TAG_RECORD:
            case REML_TAG_C_STRUCT:
                destroy_record(ptr);
                break;
            case REML_TAG_ARRAY:
                destroy_array(ptr);
                break;
            case REML_TAG_CLOSURE:
                destroy_closure(ptr);
                break;
            case REML_TAG_ADT:
                destroy_adt(ptr);
                break;
            case REML_TAG_SET:
                destroy_set(ptr);
                break;
            case REML_TAG_GENERATOR:
                destroy_generator(ptr);
                break;
            case REML_TAG_GENERATOR_FN:
                destroy_generator_from_fn(ptr);
                break;
            case REML_TAG_ITER_ADAPTER:
                destroy_iter_adapter(ptr);
                break;
            case REML_TAG_FOREIGN_OWNER:
                destroy_foreign_owner(ptr);
                break;
            case REML_TAG_LIST:
                destroy_list(ptr);
                break;
            case REML_TAG_MAP:
                destroy_map(ptr);
                break;
            case REML_TAG_CELL:
                destroy_cell(ptr);
                break;
            case REML_TAG_REF:
                destroy_ref(ptr);
                break;
            case REML_TAG_TABLE:
                destroy_table(ptr);
                break;
            case REML_TAG_VEC:
                destroy_vec(ptr);
                break;
            case REML_TAG_BOX:
                destroy_box(ptr);
                break;
            case REML_TAG_INT:
            case REML_TAG_UINT_BOX:
            case REML_TAG_FLOAT:
            case REML_TAG_BOOL:
            case REML_TAG_CHAR:
            case REML_TAG_C_ADDRESS:
            case REML_TAG_ATOMIC:
                // Primitives have no child objects or destructor.
                break;
            default:
#ifdef DEBUG
                fprintf(stderr, "[DEBUG] dec_ref: unknown type_tag=%u, skipping destructor\n",
                        header->type_tag);
#endif
                break;
        }

        // Free the memory.
        mem_free(ptr);
    }
}

/* ========== Type-specific destructor implementations ========== */

/**
 * String object destructor.
 *
 * Phase 1 implementation note:
 *   Strings use the fat pointer representation {ptr data, i64 len}.
 *   This design assumed that mem_alloc allocated the data buffer separately
 *   and that dec_ref would release it recursively.
 *   String literals may reside in static storage.
 *   TODO: Check that the compiler and runtime agree on literal ownership.
 *
 * @param ptr Pointer to the string object.
 */
static void destroy_string(void* ptr) {
    reml_string_t* str = (reml_string_t*)ptr;

    // The registry tracks ownership of string buffers. Call mem_free only for buffers we own.
    // This avoids freeing static strings or pointers owned elsewhere.
    if (str->data != NULL && reml_string_take_owned_data(str->data)) {
        mem_free((void*)str->data);
    }

#ifdef DEBUG
    fprintf(stderr, "[DEBUG] destroy_string: ptr=%p, data=%p, len=%lld\n",
            ptr, str->data, (long long)str->length);
#endif
}

/**
 * Tuple object destructor.
 *
 * Phase 1 implementation note:
 *   A tuple is represented as a struct {T0, T1, ...}.
 *   Recursively calls dec_ref on pointer elements managed by reference counting.
 *   Phase 1 uses only the type tag because it has no type metadata table.
 *   Treats every element as void* and calls dec_ref on non-null elements.
 *
 * @param ptr Pointer to the tuple object.
 */
static void destroy_tuple(void* ptr) {
    reml_destroy_tuple(ptr);
}

/**
 * Record object destructor.
 *
 * Phase 1 implementation note:
 *   A record is represented as a struct {field0: T0, field1: T1, ...}.
 *   As with tuples, calls dec_ref on pointer fields.
 *   Phase 1 uses a minimal implementation without type metadata.
 *
 * @param ptr Pointer to the record object.
 */
static void destroy_record(void* ptr) {
    reml_destroy_record(ptr);
}

/**
 * Array object destructor.
 *
 * Phase 3 implementation note:
 *   Arrays use the minimal ABI {len, items}, where items is an array of void*.
 *   Releases each reference-counted element with dec_ref and frees the items buffer.
 *
 * @param ptr Pointer to the array object.
 */
static void destroy_array(void* ptr) {
    reml_destroy_array(ptr);
}

/**
 * Closure object destructor.
 *
 *   The environment and creator layouts are retained by the closure.
 *   The code pointer requires no release.
 *
 * @param ptr Pointer to the closure object.
 */
static void destroy_closure(void* ptr) {
    reml_closure_t* closure = (reml_closure_t*)ptr;

    // Release a non-null environment pointer with dec_ref.
    if (closure->env != NULL) {
        dec_ref(closure->env);
    }
    if (closure->creator_layouts != NULL) {
        dec_ref(closure->creator_layouts);
    }

#ifdef DEBUG
    fprintf(stderr, "[DEBUG] destroy_closure: ptr=%p, env=%p, code_ptr=%p\n",
            ptr, closure->env, closure->code_ptr);
#endif
}

/** Destroys the foreign owner carrier and calls its allocator-specific release function once. */
static void destroy_foreign_owner(void* ptr) {
    reml_foreign_owner_t* owner = (reml_foreign_owner_t*)ptr;
    if (owner->payload != NULL && owner->release != NULL) {
        owner->release(owner->payload);
        owner->payload = NULL;
    }
}

/**
 * Releases the shared head and tail owned by the persistent List node.
 * Nodes that become unreferenced are freed in a loop, so a long List does not
 * exhaust the stack.
 */
static void destroy_list(void* ptr) {
    reml_list_node_t* node = (reml_list_node_t*)ptr;
    for (;;) {
        void* head = node->head;
        reml_list_node_t* tail = node->tail;
        node->head = NULL;
        node->tail = NULL;
        dec_ref(head);
        // The caller frees the first node.
        if (node != ptr) {
            mem_free(node);
        }
        if (!release_reference(tail)) {
            return;
        }
        begin_destroy(tail);
        node = tail;
    }
}

/** Releases the persistent Map's entries and the references they hold to keys and values. */
static void destroy_map(void* ptr) {
    reml_map_t* map = (reml_map_t*)ptr;
    reml_map_entry_t* entry = map->head;
    map->head = NULL;
    reml_map_node_t* root = map->root;
    map->root = NULL;
    reml_map_tree_release(root);
    while (entry != NULL) {
        reml_map_entry_t* next = entry->next;
        dec_ref((void*)entry->key);
        dec_ref((void*)entry->value);
        free(entry);
        entry = next;
    }
}

/** Releases the shared reference to the stored value when the Cell's last owner drops. */
static void destroy_cell(void* ptr) {
    reml_cell_t* cell = (reml_cell_t*)ptr;
    void* value = cell->value;
    cell->value = NULL;
    dec_ref(value);
}

/** Releases the shared reference to the stored value when the Ref's last owner drops. */
static void destroy_ref(void* ptr) {
    reml_ref_t* reference = (reml_ref_t*)ptr;
    void* value = reference->value;
    reference->value = NULL;
    dec_ref(value);
}

/** Releases the entries and shared key and value references when the Table's last owner drops. */
static void destroy_table(void* ptr) {
    reml_table_t* table = (reml_table_t*)ptr;
    reml_table_entry_t* entry = table->head;
    reml_table_entry_t** buckets = table->buckets;
    table->head = NULL;
    table->tail = NULL;
    table->buckets = NULL;
    table->bucket_count = 0;
    table->len = 0;
    free(buckets);
    while (entry != NULL) {
        reml_table_entry_t* next = entry->next;
        dec_ref((void*)entry->key);
        dec_ref((void*)entry->value);
        free(entry);
        entry = next;
    }
}

/** Releases all element owners and the items buffer when the Vec's last owner drops. */
static void destroy_vec(void* ptr) {
    reml_vec_t* vec = (reml_vec_t*)ptr;
    void** items = vec->items;
    int64_t len = vec->len;
    vec->items = NULL;
    vec->len = 0;
    vec->capacity = 0;
    for (int64_t index = 0; index < len; index += 1) {
        dec_ref(items[index]);
    }
    free(items);
}

void* reml_foreign_owner_new(void* payload, void* release_fn) {
    if (payload == NULL || release_fn == NULL) {
        return NULL;
    }
    reml_foreign_owner_t* owner =
        (reml_foreign_owner_t*)mem_alloc(sizeof(reml_foreign_owner_t));
    reml_set_type_tag(owner, REML_TAG_FOREIGN_OWNER);
    owner->payload = payload;
    owner->release = (reml_foreign_release_fn)release_fn;
    return owner;
}

void* reml_foreign_owner_payload(void* owner_ptr) {
    if (owner_ptr == NULL) {
        return NULL;
    }
    if (reml_get_type_tag(owner_ptr) != REML_TAG_FOREIGN_OWNER) {
        panic("foreign owner type tag mismatch");
    }
    return ((reml_foreign_owner_t*)owner_ptr)->payload;
}

void* reml_foreign_owner_payload_for(void* owner_ptr, void* release_fn) {
    if (owner_ptr == NULL || reml_get_type_tag(owner_ptr) != REML_TAG_FOREIGN_OWNER) {
        return NULL;
    }
    const reml_foreign_owner_t* owner = (const reml_foreign_owner_t*)owner_ptr;
    return owner->release == (reml_foreign_release_fn)release_fn ? owner->payload : NULL;
}

/**
 * Algebraic data type (ADT) object destructor.
 *
 * Phase 1 implementation note:
 *   An ADT uses the representation {i32 tag, [payload]}.
 *   The tag determines the payload type, but Phase 1 has no type metadata
 *   and treats the whole payload as void*.
 *   Later phases can use payload types keyed by tag to call dec_ref where appropriate.
 *
 * @param ptr Pointer to the ADT object.
 */
static void destroy_adt(void* ptr) {
    // Phase 1 ADT layout: {i32 tag, void* payload}.
    typedef struct {
        int32_t tag;
        void* payload;
    } adt_t;
    adt_t* adt = (adt_t*)ptr;

    // Release a non-null payload with dec_ref.
    // Some payloads may not be pointers.
    // Phase 2 needs metadata to distinguish these cases.
    if (adt->payload != NULL) {
        dec_ref(adt->payload);
    }

#ifdef DEBUG
    fprintf(stderr, "[DEBUG] destroy_adt: ptr=%p, tag=%d, payload=%p\n",
            ptr, adt->tag, adt->payload);
#endif

    // Later phases may look up the payload type by tag
    // and call the matching destructor.
}

/**
 * Set object destructor.
 *
 * Phase 3 implementation note:
 *   Set stores {len, capacity, items[]}.
 *   The items use the common value comparison order, and elements are reference-counted.
 *
 * @param ptr Pointer to the Set object.
 */
static void destroy_set(void* ptr) {
    reml_set_t* set = (reml_set_t*)ptr;
    if (set->items != NULL) {
        for (int64_t i = 0; i < set->len; i++) {
            dec_ref(set->items[i]);
        }
        free(set->items);
        set->items = NULL;
    }
    reml_map_node_t* root = (reml_map_node_t*)set->root;
    set->root = NULL;
    reml_map_tree_release(root);
}

/** Releases the erased payload owner exactly once if the Box still holds it. */
static void destroy_box(void* ptr) {
    reml_box_t* boxed = (reml_box_t*)ptr;
    if (boxed->occupied && boxed->owns_payload && boxed->value != 0) {
        dec_ref((void*)boxed->value);
    }
    boxed->value = 0;
    boxed->owns_payload = 0;
    boxed->occupied = 0;
}

/**
 * @brief Destroys a Generator object.
 *
 * @param ptr Pointer to the Generator object.
 */
static void destroy_generator(void* ptr) {
    reml_generator_drop(ptr);
}

/**
 * @brief Destroys a Generator.from_fn object.
 *
 * @param ptr Pointer to the Generator.from_fn object.
 */
static void destroy_generator_from_fn(void* ptr) {
    reml_generator_from_fn_t* generator = (reml_generator_from_fn_t*)ptr;
    if (generator->closure != NULL) {
        dec_ref(generator->closure);
        generator->closure = NULL;
    }
    generator->done = 1;
}

/**
 * @brief Destroys an Iter adapter object.
 *
 * @param ptr Pointer to the Iter adapter object.
 */
static void destroy_iter_adapter(void* ptr) {
    reml_iter_adapter_t* adapter = (reml_iter_adapter_t*)ptr;
    if (adapter->generator != NULL) {
        dec_ref(adapter->generator);
        adapter->generator = NULL;
    }
    adapter->kind = 0;
}

/* ========== Phase 3 destructor API implementation ========== */

/**
 * @brief Releases the Tuple element references and frees the array storage.
 *
 * @param ptr Pointer to the Tuple object. A null pointer is a no-op.
 */
void reml_destroy_tuple(void* ptr) {
    if (ptr == NULL) {
        return;
    }

    reml_tuple_t* tuple = (reml_tuple_t*)ptr;
    if (tuple->items != NULL) {
        for (int64_t i = 0; i < tuple->len; i++) {
            if (tuple->items[i] != NULL) {
                dec_ref(tuple->items[i]);
            }
        }
        free(tuple->items);
        tuple->items = NULL;
    }
}

/**
 * @brief Releases the Record field references and frees the array storage.
 *
 * @param ptr Pointer to the Record object. A null pointer is a no-op.
 */
void reml_destroy_record(void* ptr) {
    if (ptr == NULL) {
        return;
    }

    reml_record_t* record = (reml_record_t*)ptr;
    if (record->values != NULL) {
        for (int64_t i = 0; i < record->field_count; i++) {
            if (record->values[i] != NULL) {
                dec_ref(record->values[i]);
            }
        }
        // A C structure always keeps the field table in its own allocation.
        if (record->values != (void**)(record + 1) &&
            (REML_GET_HEADER(ptr)->type_tag & REML_TYPE_TAG_MASK) != REML_TAG_C_STRUCT) {
            free(record->values);
        }
        record->values = NULL;
    }
}

/**
 * @brief Releases the Array element references and frees the array storage.
 *
 * @param ptr Pointer to the Array object. A null pointer is a no-op.
 */
void reml_destroy_array(void* ptr) {
    if (ptr == NULL) {
        return;
    }

    reml_array_t* array = (reml_array_t*)ptr;
    if (array->items != NULL) {
        for (int64_t i = 0; i < array->len; i++) {
            if (array->items[i] != NULL) {
                dec_ref(array->items[i]);
            }
        }
        free(array->items);
        array->items = NULL;
    }
}
