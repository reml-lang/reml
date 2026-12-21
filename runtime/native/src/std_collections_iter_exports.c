/*
 * Native export bridge for the current std.collections.iter reading.
 *
 * This physical path now matches the canonical std.collections.iter reading
 * while List.iter bridge and Generator support
 * remain co-located. Header symbol rename is not part of this patch, and
 * richer iter/collections split stays deferred until the boundary against
 * std_collections_exports.c is revisited.
 */
#include "../include/reml_runtime.h"
#include <stdint.h>

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

/**
 * @brief Minimal exports for `std.collections.iter.generator` and `std.collections.iter`.
 *
 * Lightweight adapter that the LLVM backend can link for generator construction,
 * conversion to Iter, and folding.
 */

/** Identifies an object created by `std.collections.iter.generator.from_fn`. */
static const uint64_t REML_FROM_FN_MAGIC = 0x52454D4C47464E31ULL; // "REMLGFN1"
/** Identifies an object created by `std.collections.iter.from_generator`. */
static const uint64_t REML_ITER_MAGIC = 0x52454D4C49544552ULL;    // "REMLITER"
/** Identifies an object created by `std.collections.iter.take`. */
static const uint64_t REML_ITER_TAKE_MAGIC = 0x52454D4C54414B45ULL; // "REMLTAKE"
/** Iterator kind for an iterator created by List.iter. */
static const uint8_t REML_ITER_KIND_LIST = 2;

/** Internal take adapter holding the inner iterator and remaining element count. */
typedef struct {
    uint64_t magic;
    void* inner;
    int64_t remaining;
} reml_iter_take_t;

/** Internal List.iter state holding the current node. */
typedef struct {
    reml_list_node_t* owner;
    reml_list_node_t* current;
} reml_list_iter_state_t;

static void reml_list_iter_state_release(void* payload) {
    reml_list_iter_state_t* state = (reml_list_iter_state_t*)payload;
    if (state == NULL) {
        return;
    }
    if (state->owner != NULL) {
        dec_ref(state->owner);
        state->owner = NULL;
    }
    state->current = NULL;
    mem_free(state);
}

REML_WEAK void* List_u002Eappend(void* left_ptr, void* right_ptr);

/**
 * @brief Returns the empty list (Nil).
 *
 * @return Always NULL.
 */
REML_WEAK void* List_u002Eempty(void) {
    return NULL;
}

/**
 * @brief Creates a new head node with the given element prepended.
 *
 * @param[in] list_ptr Existing list, with NULL representing Nil.
 * @param[in] value_ptr Pointer to the element to prepend.
 * @return New head node.
 */
REML_WEAK void* List_u002Epush_front(void* list_ptr, void* value_ptr) {
    reml_list_node_t* node = (reml_list_node_t*)mem_alloc(sizeof(reml_list_node_t));
    reml_set_type_tag(node, REML_TAG_LIST);
    node->head = value_ptr;
    node->tail = (reml_list_node_t*)list_ptr;
    if (value_ptr != NULL) {
        inc_ref(value_ptr);
    }
    if (list_ptr != NULL) {
        inc_ref(list_ptr);
    }
    return node;
}

void* reml_list_from_values_v1(int64_t length, void* const* values) {
    if (length < 0 || (length != 0 && values == NULL)) {
        panic("invalid List literal storage");
    }
    void* list = NULL;
    for (int64_t offset = length; offset > 0; --offset) {
        void* previous = list;
        list = List_u002Epush_front(previous, values[offset - 1]);
        dec_ref(previous);
    }
    return list;
}

static bool list_index_read(void* list, int64_t index, void** result) {
    if (index < 0) {
        return false;
    }
    for (const reml_list_node_t* node = list; node != NULL; node = node->tail) {
        if (reml_get_type_tag((void*)node) != REML_TAG_LIST) {
            return false;
        }
        if (index == 0) {
            *result = node->head;
            return true;
        }
        --index;
    }
    return false;
}

void* reml_list_index_v1(void* list, int64_t index) {
    void* result = NULL;
    if (!list_index_read(list, index, &result)) {
        panic("List index is out of range");
    }
    return result;
}

void* reml_list_index_propagating_v1(void* list, int64_t index) {
    void* result = NULL;
    if (!list_index_read(list, index, &result)) {
        static const char message[] = "List index is out of range";
        reml_panic_raise(message, sizeof(message) - 1);
    }
    return result;
}

void* reml_list_slice_v1(void* list, int64_t front, int64_t back) {
    const reml_list_node_t* node = list;
    int64_t length = reml_std_collections_list_len(list);
    if (front < 0 || back < 0 || front > length || back > length - front) {
        panic("List pattern range is out of bounds");
    }
    for (int64_t index = 0; index < front; ++index) {
        node = node->tail;
    }
    if (back == 0) {
        inc_ref((void*)node);
        return (void*)node;
    }
    int64_t count = length - front - back;
    void** values = count == 0 ? NULL : mem_alloc((size_t)count * sizeof(void*));
    for (int64_t index = 0; index < count; ++index) {
        values[index] = node->head;
        node = node->tail;
    }
    void* result = reml_list_from_values_v1(count, values);
    if (values != NULL) {
        mem_free(values);
    }
    return result;
}

/**
 * @brief Returns a new list with the given element appended.
 *
 * @param[in] list_ptr Existing list, with NULL representing Nil.
 * @param[in] value_ptr Pointer to the element to append.
 * @return New list with the element appended.
 */
REML_WEAK void* List_u002Epush_back(void* list_ptr, void* value_ptr) {
    void* singleton = List_u002Epush_front(NULL, value_ptr);
    void* result = List_u002Eappend(list_ptr, singleton);
    dec_ref(singleton);
    return result;
}

/**
 * @brief Creates a single-element list.
 *
 * @param[in] value An i64 to box as a Reml Int.
 * @return List with one head node.
 */
REML_WEAK void* List_u002Esingleton(int64_t value) {
    void* boxed = reml_box_i64(value);
    void* list = List_u002Epush_front(NULL, boxed);
    dec_ref(boxed);
    return list;
}

/**
 * @brief Returns a new list that concatenates two lists.
 *
 * @param[in] left_ptr List to place first.
 * @param[in] right_ptr List to place last.
 * @return New list equivalent to `left ++ right`.
 */
REML_WEAK void* List_u002Eappend(void* left_ptr, void* right_ptr) {
    reml_list_node_t* left = (reml_list_node_t*)left_ptr;
    reml_list_node_t* right = (reml_list_node_t*)right_ptr;
    if (left == NULL) {
        if (right != NULL) {
            inc_ref(right);
        }
        return right;
    }

    // Accumulate the left list in reverse, then rebuild it in the original order.
    reml_list_node_t* rev = NULL;
    for (reml_list_node_t* node = left; node != NULL; node = node->tail) {
        reml_list_node_t* previous = rev;
        rev = (reml_list_node_t*)List_u002Epush_front(previous, node->head);
        if (previous != NULL) {
            dec_ref(previous);
        }
    }

    reml_list_node_t* acc = right;
    if (acc != NULL) {
        inc_ref(acc);
    }
    for (reml_list_node_t* node = rev; node != NULL; node = node->tail) {
        reml_list_node_t* previous = acc;
        acc = (reml_list_node_t*)List_u002Epush_front(previous, node->head);
        if (previous != NULL) {
            dec_ref(previous);
        }
    }
    dec_ref(rev);
    return acc;
}

/**
 * @brief Folds a list from the left and returns the i64 accumulator.
 *
 * @param[in] list_ptr List to fold.
 * @param[in] init Initial accumulator.
 * @param[in] closure Two-argument closure of type `(acc, value) -> Int`.
 * @return Final i64 accumulator.
 */
REML_WEAK int64_t List_u002Efold(void* list_ptr, int64_t init, void* closure) {
    if (closure == NULL) {
        return init;
    }
    int64_t acc = init;
    void* args[2];
    for (reml_list_node_t* node = (reml_list_node_t*)list_ptr; node != NULL; node = node->tail) {
        args[0] = reml_box_i64(acc);
        args[1] = node->head;
        void* result = reml_call(closure, 2, args);
        dec_ref(args[0]);
        if (result == NULL) {
            break;
        }
        acc = reml_unbox_i64(result);
        dec_ref(result);
    }
    return acc;
}

/**
 * @brief Converts a list to an Iter adapter.
 *
 * @param[in] list_ptr List to convert.
 * @return Newly created Iter adapter.
 */
REML_WEAK void* List_u002Eiter(void* list_ptr) {
    reml_iter_adapter_t* iter =
        (reml_iter_adapter_t*)mem_alloc(sizeof(reml_iter_adapter_t));
    reml_set_type_tag(iter, REML_TAG_ITER_ADAPTER);
    reml_list_iter_state_t* state =
        (reml_list_iter_state_t*)mem_alloc(sizeof(reml_list_iter_state_t));
    state->owner = (reml_list_node_t*)list_ptr;
    state->current = (reml_list_node_t*)list_ptr;
    if (list_ptr != NULL) {
        inc_ref(list_ptr);
    }
    iter->magic = REML_ITER_MAGIC;
    iter->generator = reml_foreign_owner_new(state, (void*)reml_list_iter_state_release);
    iter->kind = REML_ITER_KIND_LIST;
    return iter;
}

/**
 * @brief Creates a Generator object from a closure.
 *
 * @param[in] closure Closure that produces elements. NULL skips construction.
 * @return Newly created Generator, or NULL if `closure == NULL`.
 */
REML_WEAK void* Generator_u002Efrom_fn(void* closure) {
    if (closure == NULL) {
        return NULL;
    }
    reml_generator_from_fn_t* gen =
        (reml_generator_from_fn_t*)mem_alloc(sizeof(reml_generator_from_fn_t));
    reml_set_type_tag(gen, REML_TAG_GENERATOR_FN);
    gen->magic = REML_FROM_FN_MAGIC;
    gen->closure = closure;
    gen->done = 0;
    inc_ref(closure);
    return gen;
}

bool reml_generator_from_fn_pull(void* generator, bool propagating, void** out) {
    reml_generator_from_fn_t* gen = generator;
    if (gen == NULL || gen->magic != REML_FROM_FN_MAGIC || gen->done || gen->closure == NULL) {
        return false;
    }
    uint64_t before = reml_panic_generation();
    void* option = propagating ? reml_call_propagating(gen->closure, 0, NULL)
                               : reml_call(gen->closure, 0, NULL);
    if (before != reml_panic_generation()) {
        gen->done = 1;
        dec_ref(option);
        return false;
    }
    if (option == NULL) {
        gen->done = 1;
        return false;
    }
    *out = reml_take_ctor_payload_Some(option);
    return true;
}

/**
 * @brief Converts a Generator to an Iter adapter.
 *
 * @param[in] generator Generator to convert.
 * @return Newly created Iter adapter, or NULL if `generator == NULL`.
 */
#if !defined(REML_RUNTIME_RUST_EMBEDDED)
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void* reml_std_collections_iter_from_generator(void* generator) {
    if (generator == NULL) {
        return NULL;
    }
    reml_iter_adapter_t* iter =
        (reml_iter_adapter_t*)mem_alloc(sizeof(reml_iter_adapter_t));
    reml_set_type_tag(iter, REML_TAG_ITER_ADAPTER);
    iter->magic = REML_ITER_MAGIC;
    iter->generator = generator;
    iter->kind = 0;
    if (reml_get_type_tag(generator) == REML_TAG_GENERATOR_FN) {
        iter->kind = 1;
    }
    inc_ref(generator);
    return iter;
}
#endif
#endif

/**
 * @brief Creates an adapter that reads at most the requested number of leading elements.
 *
 * @param[in] iter_ptr Pointer to the source Iter or Generator.
 * @param[in] count Maximum number of elements. Must be positive.
 * @return Newly created take adapter, or NULL for invalid input.
 */
#if !defined(REML_RUNTIME_RUST_EMBEDDED)
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void* reml_std_collections_iter_generator_take(void* iter_ptr, int64_t count) {
    if (iter_ptr == NULL) {
        return NULL;
    }
    if (count <= 0) {
        return NULL;
    }
    reml_iter_take_t* iter =
        (reml_iter_take_t*)mem_alloc(sizeof(reml_iter_take_t));
    reml_set_type_tag(iter, REML_TAG_ITER_ADAPTER);
    iter->magic = REML_ITER_TAKE_MAGIC;
    iter->inner = iter_ptr;
    iter->remaining = count;
    inc_ref(iter_ptr);
    return iter;
}
#endif
#endif

/**
 * @brief Gets the next value from an Iter adapter.
 *
 * @param[in] iter Iter adapter to advance.
 * @param[out] out Receives ownership of the next element, which can be NULL.
 * @return True if an element was produced, or false at end of input or on failure.
 */
static bool reml_iter_next_value(reml_iter_adapter_t* iter, void** out) {
    if (iter->kind == REML_ITER_KIND_LIST) {
        reml_list_iter_state_t* state =
            (reml_list_iter_state_t*)reml_foreign_owner_payload(iter->generator);
        if (state == NULL || state->current == NULL) {
            return false;
        }
        reml_list_node_t* node = state->current;
        state->current = node->tail;
        *out = node->head;
        inc_ref(*out);
        return true;
    }
    if (iter->kind == 1) {
        return reml_generator_from_fn_pull(iter->generator, true, out);
    }
    return reml_generator_pull(iter->generator, out);
}

/**
 * @brief Gets the next value from an Iter, take adapter, or Generator.
 *
 * @param[in] iter_ptr Iter adapter, take adapter, or Generator.
 * @param[out] out Receives ownership of the next element.
 * @return True if an element was produced, or false at end of input or on failure.
 */
static bool reml_iter_next_value_any(void* iter_ptr, void** out) {
    if (iter_ptr == NULL) {
        return false;
    }
    reml_iter_adapter_t* iter = (reml_iter_adapter_t*)iter_ptr;
    if (iter->magic == REML_ITER_TAKE_MAGIC) {
        reml_iter_take_t* take = (reml_iter_take_t*)iter_ptr;
        if (take->remaining <= 0 || !reml_iter_next_value_any(take->inner, out)) {
            return false;
        }
        take->remaining -= 1;
        return true;
    }
    if (iter->magic == REML_FROM_FN_MAGIC) {
        return reml_generator_from_fn_pull(iter_ptr, true, out);
    }
    if (iter->magic != REML_ITER_MAGIC) {
        reml_iter_adapter_t temp = {
            .magic = REML_ITER_MAGIC,
            .generator = iter_ptr,
            .kind = 0,
        };
        return reml_iter_next_value(&temp, out);
    }
    return reml_iter_next_value(iter, out);
}

/**
 * @brief Boxes the fold accumulator as a Reml value according to its tag.
 *
 * @param[in] value Raw value to box.
 * @param[in] acc_tag Runtime tag of the accumulator.
 * @return Boxed value corresponding to `acc_tag`.
 */
static void* reml_iter_fold_box(uintptr_t value, uint32_t acc_tag) {
    switch (acc_tag) {
        case REML_TAG_BOOL:
            return reml_box_bool((uint8_t)(value != 0));
        case REML_TAG_INT:
            return reml_box_i64((int64_t)value);
        case REML_TAG_FLOAT: {
            union {
                uint64_t raw;
                double value;
            } bits;
            bits.raw = (uint64_t)value;
            return reml_box_float(bits.value);
        }
        case REML_TAG_CHAR:
            return reml_box_char((reml_char_t)value);
        default:
            return (void*)value;
    }
}

/**
 * @brief Converts the fold closure's result to a raw value according to its tag.
 *
 * @param[in] value Reml value to convert.
 * @param[in] acc_tag Runtime tag of the accumulator.
 * @return Raw representation corresponding to `acc_tag`.
 */
static uintptr_t reml_iter_fold_unbox(void* value, uint32_t acc_tag) {
    switch (acc_tag) {
        case REML_TAG_BOOL:
            return (uintptr_t)reml_unbox_bool(value);
        case REML_TAG_INT:
            return (uintptr_t)reml_unbox_i64(value);
        case REML_TAG_FLOAT: {
            union {
                uint64_t raw;
                double value;
            } bits;
            bits.value = reml_unbox_float(value);
            return (uintptr_t)bits.raw;
        }
        case REML_TAG_CHAR:
            return (uintptr_t)reml_unbox_char(value);
        default:
            return (uintptr_t)value;
    }
}

#if !defined(REML_RUNTIME_RUST_EMBEDDED)
static void* reml_iter_fold_boxed(void* iter_ptr, void* init, void* closure,
                                 bool keep_acc_on_null) {
    inc_ref(init);
    void* acc = init;
    if (iter_ptr == NULL || closure == NULL) {
        return acc;
    }
    uint64_t before = reml_panic_generation();
    void* element;
    while (reml_iter_next_value_any(iter_ptr, &element)) {
        void* args[] = {acc, element};
        void* result = reml_call_propagating(closure, 2, args);
        dec_ref(element);
        if (before != reml_panic_generation()) {
            dec_ref(acc);
            return NULL;
        }
        if (result == NULL && keep_acc_on_null) {
            break;
        }
        dec_ref(acc);
        acc = result;
    }
    if (before != reml_panic_generation()) {
        dec_ref(acc);
        return NULL;
    }
    return acc;
}

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void* reml_iter_fold_propagating(void* iter_ptr, void* init, void* closure) {
    return reml_iter_fold_boxed(iter_ptr, init, closure, false);
}
#endif

/** Legacy fold ABI using a raw value and tag. Terminates at the C call boundary on failure. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK uint64_t reml_std_collections_iter_fold(void* iter_ptr,
                                                   uint64_t init,
                                                   uint32_t acc_tag,
                                                   void* closure) {
    if (iter_ptr == NULL || closure == NULL) {
        return init;
    }
    bool scalar = acc_tag == REML_TAG_BOOL || acc_tag == REML_TAG_INT ||
                  acc_tag == REML_TAG_FLOAT || acc_tag == REML_TAG_CHAR;
    uint64_t before = reml_panic_generation();
    void* initial = reml_iter_fold_box(init, acc_tag);
    void* result = reml_iter_fold_boxed(iter_ptr, initial, closure, true);
    if (scalar) {
        dec_ref(initial);
    }
    if (before != reml_panic_generation()) {
        reml_panic_finish();
    }
    uintptr_t acc = reml_iter_fold_unbox(result, acc_tag);
    if (scalar) {
        dec_ref(result);
    }
    return acc;
}
#endif
#endif

REML_WEAK void* reml_std_collections_list_empty(void) { return List_u002Eempty(); }

REML_WEAK void* reml_std_collections_list_push_front(void* list_ptr, void* value_ptr) {
    return List_u002Epush_front(list_ptr, value_ptr);
}

REML_WEAK void* reml_std_collections_list_push_back(void* list_ptr, void* value_ptr) {
    return List_u002Epush_back(list_ptr, value_ptr);
}

REML_WEAK void* reml_std_collections_list_singleton(void* value_ptr) {
    return List_u002Epush_front(NULL, value_ptr);
}

REML_WEAK void* reml_std_collections_list_append(void* left_ptr, void* right_ptr) {
    return List_u002Eappend(left_ptr, right_ptr);
}

REML_WEAK void* reml_std_collections_list_iter(void* list_ptr) { return List_u002Eiter(list_ptr); }

REML_WEAK void reml_std_collections_native_list_dispose(void* list_ptr) {
    dec_ref(list_ptr);
}

REML_WEAK void reml_std_collections_native_list_iter_dispose(void* iter_ptr) {
    reml_iter_adapter_t* iter = (reml_iter_adapter_t*)iter_ptr;
    if (iter == NULL) {
        return;
    }
    if (iter->magic != REML_ITER_MAGIC || iter->kind != REML_ITER_KIND_LIST) {
        panic("native list iterator dispose received incompatible adapter");
    }
    dec_ref(iter);
}
