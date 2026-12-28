#include "../include/reml_runtime.h"
#include <math.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// Native bridge for the current std.collections surface. The initial Map, Set, and Vec
// exports still share this file with the Table, Cell, Ref, and Box extensions.
// std_collections_iter_exports.c remains responsible for List.iter, iterators,
// and Generator bridges.
// The source path follows the canonical namespace. Changes to public header
// symbols and further splitting of the collection exports are deferred.

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

/* Defined below, or by the Rust runtime in the Windows embedded build. */
void* Set_u002Eempty_set(void);

REML_WEAK void* Map_u002Eempty_map(void);
REML_WEAK void* Map_u002Einsert(void* map_ptr, uintptr_t key, uintptr_t value);

REML_WEAK int reml_collection_value_compare(uintptr_t lhs, uintptr_t rhs) {
    if (lhs == rhs) {
        return 0;
    }
    if (lhs == 0 || rhs == 0) {
        return lhs < rhs ? -1 : 1;
    }
    void* lptr = (void*)lhs;
    void* rptr = (void*)rhs;
    uint32_t ltag = reml_get_type_tag(lptr);
    uint32_t rtag = reml_get_type_tag(rptr);
    if (ltag != rtag) {
        return ltag < rtag ? -1 : 1;
    }
    switch (ltag) {
        case REML_TAG_INT: {
            int64_t lvalue = reml_unbox_i64(lptr);
            int64_t rvalue = reml_unbox_i64(rptr);
            bool lunsigned = reml_boxed_int_is_unsigned(lptr);
            bool runsigned = reml_boxed_int_is_unsigned(rptr);
            if (lunsigned || runsigned) {
                if (!lunsigned && lvalue < 0) {
                    return -1;
                }
                if (!runsigned && rvalue < 0) {
                    return 1;
                }
                uint64_t left = (uint64_t)lvalue;
                uint64_t right = (uint64_t)rvalue;
                return (left > right) - (left < right);
            }
            return (lvalue > rvalue) - (lvalue < rvalue);
        }
        case REML_TAG_BOOL: {
            bool lvalue = reml_unbox_bool(lptr);
            bool rvalue = reml_unbox_bool(rptr);
            return (lvalue > rvalue) - (lvalue < rvalue);
        }
        case REML_TAG_CHAR: {
            uint32_t lvalue = reml_unbox_char(lptr);
            uint32_t rvalue = reml_unbox_char(rptr);
            return (lvalue > rvalue) - (lvalue < rvalue);
        }
        case REML_TAG_FLOAT: {
            double lvalue = reml_unbox_float(lptr);
            double rvalue = reml_unbox_float(rptr);
            return (lvalue > rvalue) - (lvalue < rvalue);
        }
        case REML_TAG_STRING: {
            bool left_native_style = reml_path_has_native_style(lptr);
            bool right_native_style = reml_path_has_native_style(rptr);
            if (left_native_style != right_native_style) {
                return left_native_style ? -1 : 1;
            }
            reml_string_t ls = reml_unbox_string(lptr);
            reml_string_t rs = reml_unbox_string(rptr);
            int compared = string_compare(&ls, &rs);
            return (compared > 0) - (compared < 0);
        }
        case REML_TAG_C_ADDRESS: {
            uintptr_t lvalue = (uintptr_t)*(void* const*)lptr;
            uintptr_t rvalue = (uintptr_t)*(void* const*)rptr;
            return (lvalue > rvalue) - (lvalue < rvalue);
        }
        default:
            return lhs < rhs ? -1 : 1;
    }
}

static int reml_key_text_compare(reml_string_t left, reml_string_t right) {
    size_t common = (size_t)(left.length < right.length ? left.length : right.length);
    int result = memcmp(left.data, right.data, common);
    if (result != 0) {
        return result;
    }
    return (left.length > right.length) - (left.length < right.length);
}

static int reml_record_field_name_compare(const void* lhs, const void* rhs) {
    const reml_named_record_field_t* left = lhs;
    const reml_named_record_field_t* right = rhs;
    return reml_key_text_compare(left->name, right->name);
}

static bool reml_read_named_record_fields(
    const reml_record_t* record, reml_string_t schema, reml_named_record_field_t* fields
) {
    if (record->field_count == 0) {
        return schema.length == 0;
    }
    if (record->field_count < 0 || record->values == NULL || fields == NULL
        || schema.data == NULL || schema.length <= 0 || (uint64_t)schema.length > SIZE_MAX) {
        return false;
    }
    const char* start = schema.data;
    size_t remaining = (size_t)schema.length;
    bool sorted = true;
    for (int64_t i = 0; i < record->field_count; ++i) {
        const char* separator = memchr(start, 0x1f, remaining);
        if ((separator != NULL) != (i + 1 < record->field_count)) {
            return false;
        }
        size_t length = separator == NULL ? remaining : (size_t)(separator - start);
        if (length == 0) {
            return false;
        }
        fields[i] = (reml_named_record_field_t){{start, (int64_t)length}, record->values[i]};
        if (i > 0 && reml_record_field_name_compare(&fields[i - 1], &fields[i]) > 0) {
            sorted = false;
        }
        if (separator != NULL) {
            start = separator + 1;
            remaining -= length + 1;
        }
    }
    if (!sorted) {
        qsort(fields, (size_t)record->field_count, sizeof(*fields), reml_record_field_name_compare);
    }
    for (int64_t i = 1; i < record->field_count; ++i) {
        if (reml_record_field_name_compare(&fields[i - 1], &fields[i]) == 0) {
            return false;
        }
    }
    return true;
}

REML_WEAK bool reml_record_named_fields(void* value, int64_t count, reml_named_record_field_t* fields) {
    if (reml_get_type_tag(value) != REML_TAG_RECORD) {
        return false;
    }
    const reml_record_t* record = value;
    reml_string_t schema;
    return count == record->field_count
        && reml_source_metadata_record(value, &schema)
        && reml_read_named_record_fields(record, schema, fields);
}

enum { REML_RECORD_KEY_INLINE_FIELDS = 8 };

typedef struct {
    reml_named_record_field_t local[REML_RECORD_KEY_INLINE_FIELDS];
    reml_named_record_field_t* fields;
    int64_t count;
} reml_record_key_fields_t;

static bool reml_record_key_fields(void* value, reml_record_key_fields_t* key) {
    const reml_record_t* record = value;
    reml_string_t schema;
    key->count = record->field_count;
    key->fields = key->local;
    if (!reml_source_metadata_record(value, &schema)) {
        return false;
    }
    if (key->count > REML_RECORD_KEY_INLINE_FIELDS) {
        if ((uint64_t)key->count > SIZE_MAX / sizeof(*key->fields)) {
            key->fields = NULL;
            return false;
        }
        key->fields = malloc((size_t)key->count * sizeof(*key->fields));
        if (key->fields == NULL) {
            return false;
        }
    }
    return reml_read_named_record_fields(record, schema, key->fields);
}

typedef enum {
    REML_KEY_ORDER,
    REML_KEY_EQUALITY,
    REML_VALUE_EQUALITY,
} key_comparison_t;

static int reml_compare_collection_values(uintptr_t lhs, uintptr_t rhs, key_comparison_t comparison);

static int reml_record_key_compare(void* lhs, void* rhs, key_comparison_t comparison) {
    reml_record_key_fields_t left;
    reml_record_key_fields_t right;
    bool left_named = reml_record_key_fields(lhs, &left);
    bool right_named = reml_record_key_fields(rhs, &right);
    bool allocation_failed = left.fields == NULL || right.fields == NULL;
    int result = (left_named > right_named) - (left_named < right_named);
    if (left_named && right_named) {
        int64_t common = left.count < right.count ? left.count : right.count;
        for (int64_t i = 0; i < common; ++i) {
            result = reml_record_field_name_compare(&left.fields[i], &right.fields[i]);
            if (result != 0) {
                break;
            }
            uintptr_t lvalue = (uintptr_t)left.fields[i].value;
            uintptr_t rvalue = (uintptr_t)right.fields[i].value;
            result = reml_compare_collection_values(lvalue, rvalue, comparison);
            if (result != 0) {
                break;
            }
        }
        if (result == 0) {
            result = (left.count > right.count) - (left.count < right.count);
        }
    } else if (!left_named && !right_named) {
        result = reml_collection_value_compare((uintptr_t)lhs, (uintptr_t)rhs);
    }
    if (left.fields != left.local) {
        free(left.fields);
    }
    if (right.fields != right.local) {
        free(right.fields);
    }
    if (allocation_failed) {
        panic("record key field allocation failed");
    }
    return result;
}

static int reml_variant_key_compare(void* lhs, void* rhs, key_comparison_t comparison) {
    reml_source_variant_t left;
    reml_source_variant_t right;
    bool left_named = reml_source_metadata_variant(lhs, &left);
    bool right_named = reml_source_metadata_variant(rhs, &right);
    if (!left_named || !right_named) {
        if (left_named != right_named) {
            return left_named ? 1 : -1;
        }
        return reml_collection_value_compare((uintptr_t)lhs, (uintptr_t)rhs);
    }
    int order = reml_key_text_compare(left.owner, right.owner);
    if (order == 0) {
        order = reml_key_text_compare(left.name, right.name);
    }
    if (order != 0) {
        return order;
    }
    if (left.arity != right.arity) {
        return left.arity < right.arity ? -1 : 1;
    }
    if (left.arity == 0) {
        return 0;
    }
    uintptr_t left_payload = (uintptr_t)reml_adt_payload(lhs);
    uintptr_t right_payload = (uintptr_t)reml_adt_payload(rhs);
    return reml_compare_collection_values(left_payload, right_payload, comparison);
}

static bool reml_value_equal(void* lhs, void* rhs) {
    return reml_compare_collection_values((uintptr_t)lhs, (uintptr_t)rhs, REML_VALUE_EQUALITY) == 0;
}

static bool reml_items_equal(void* const* lhs, void* const* rhs, int64_t count) {
    for (int64_t i = 0; i < count; ++i) {
        if (!reml_value_equal(lhs[i], rhs[i])) {
            return false;
        }
    }
    return true;
}

/*
 * Compares the contents of two values with the same tag when source metadata cannot decide.
 * Records and variants that the runtime builds carry no names, so their static type fixes the order
 * of the fields and the tags. Values with identity, such as closures and references, compare by address.
 */
static bool reml_contents_equal(void* lhs, void* rhs, uint32_t tag) {
    switch (tag) {
        case REML_TAG_RECORD: {
            const reml_record_t* left = lhs;
            const reml_record_t* right = rhs;
            return left->field_count == right->field_count
                && reml_items_equal(left->values, right->values, left->field_count);
        }
        case REML_TAG_ADT:
            return ((const reml_adt_t*)lhs)->tag == ((const reml_adt_t*)rhs)->tag
                && reml_value_equal(reml_adt_payload(lhs), reml_adt_payload(rhs));
        case REML_TAG_ARRAY: {
            const reml_array_t* left = lhs;
            const reml_array_t* right = rhs;
            return left->len == right->len && reml_items_equal(left->items, right->items, left->len);
        }
        case REML_TAG_LIST: {
            const reml_list_node_t* left = lhs;
            const reml_list_node_t* right = rhs;
            while (left != NULL && right != NULL && left != right) {
                if (!reml_value_equal(left->head, right->head)) {
                    return false;
                }
                left = left->tail;
                right = right->tail;
            }
            return left == right;
        }
        case REML_TAG_SET: {
            const reml_set_t* left = lhs;
            const reml_set_t* right = rhs;
            return left->len == right->len
                && (left->len == 0
                    || reml_items_equal(reml_set_items(lhs), reml_set_items(rhs), left->len));
        }
        case REML_TAG_MAP: {
            const reml_map_entry_t* left = reml_map_entries(lhs);
            const reml_map_entry_t* right = reml_map_entries(rhs);
            while (left != NULL && right != NULL) {
                if (!reml_value_equal((void*)left->key, (void*)right->key)
                    || !reml_value_equal((void*)left->value, (void*)right->value)) {
                    return false;
                }
                left = left->next;
                right = right->next;
            }
            return left == right;
        }
        default:
            return reml_collection_value_compare((uintptr_t)lhs, (uintptr_t)rhs) == 0;
    }
}

static int reml_compare_collection_values(uintptr_t lhs, uintptr_t rhs, key_comparison_t comparison) {
    if (comparison == REML_VALUE_EQUALITY && (lhs == 0 || rhs == 0)) {
        return lhs != rhs;
    }
    uint32_t tag = reml_get_type_tag((void*)lhs);
    if (tag != reml_get_type_tag((void*)rhs)) {
        return comparison == REML_KEY_ORDER ? reml_collection_value_compare(lhs, rhs) : 1;
    }
    if (tag == REML_TAG_FLOAT) {
        double left = reml_unbox_float((void*)lhs);
        double right = reml_unbox_float((void*)rhs);
        if (comparison == REML_VALUE_EQUALITY) {
            return left != right;
        }
        bool left_nan = isnan(left);
        bool right_nan = isnan(right);
        if (left_nan || right_nan) {
            return (left_nan > right_nan) - (left_nan < right_nan);
        }
        return (left > right) - (left < right);
    }
    if (comparison == REML_VALUE_EQUALITY && tag != REML_TAG_TUPLE) {
        reml_string_t schema;
        reml_source_variant_t variant;
        bool named = tag == REML_TAG_RECORD
            ? reml_source_metadata_record((void*)lhs, &schema)
                && reml_source_metadata_record((void*)rhs, &schema)
            : tag == REML_TAG_ADT && reml_source_metadata_variant((void*)lhs, &variant)
                && reml_source_metadata_variant((void*)rhs, &variant);
        if (!named) {
            return !reml_contents_equal((void*)lhs, (void*)rhs, tag);
        }
    }
    if (tag == REML_TAG_RECORD) {
        return reml_record_key_compare((void*)lhs, (void*)rhs, comparison);
    }
    if (tag == REML_TAG_ADT) {
        return reml_variant_key_compare((void*)lhs, (void*)rhs, comparison);
    }
    if (tag == REML_TAG_TUPLE) {
        const reml_tuple_t* left = (const reml_tuple_t*)lhs;
        const reml_tuple_t* right = (const reml_tuple_t*)rhs;
        if (comparison != REML_KEY_ORDER && left->len != right->len) {
            return 1;
        }
        int64_t common = left->len < right->len ? left->len : right->len;
        for (int64_t i = 0; i < common; ++i) {
            int order = reml_compare_collection_values(
                (uintptr_t)left->items[i], (uintptr_t)right->items[i], comparison
            );
            if (order != 0) {
                return order;
            }
        }
        return (left->len > right->len) - (left->len < right->len);
    }
    return reml_collection_value_compare(lhs, rhs);
}

REML_WEAK bool reml_structural_value_equals(uintptr_t lhs, uintptr_t rhs) {
    return reml_compare_collection_values(lhs, rhs, REML_VALUE_EQUALITY) == 0;
}

REML_WEAK bool reml_collection_key_equals(uintptr_t lhs, uintptr_t rhs) {
    return reml_compare_collection_values(lhs, rhs, REML_KEY_EQUALITY) == 0;
}

REML_WEAK int reml_collection_key_order(uintptr_t lhs, uintptr_t rhs) {
    return reml_compare_collection_values(lhs, rhs, REML_KEY_ORDER);
}

REML_WEAK const reml_collection_key_layout_t* reml_collection_key_layout(const void* collection) {
    void* owner = reml_collection_key_layout_owner(collection);
    return reml_foreign_owner_payload(owner);
}

REML_WEAK bool reml_collection_key_equals_in(const void* collection, uintptr_t lhs, uintptr_t rhs) {
    return reml_collection_key_equals_with_layout(reml_collection_key_layout(collection), lhs, rhs);
}

REML_WEAK int reml_collection_key_order_in(const void* collection, uintptr_t lhs, uintptr_t rhs) {
    return reml_collection_key_order_with_layout(reml_collection_key_layout(collection), lhs, rhs);
}

/*
 * Map/Set storage: a persistent B-tree (max 11 keys / 12 children per node).
 * Versions share every subtree an update does not touch, so insert/remove copy O(log_B n) nodes
 * and lookup is O(log n) with cache-local binary search inside each node.
 * Leaf nodes omit the `children` array to save memory. Nodes are immutable once published and
 * reference counted; each node owns one reference to its keys, values, and children.
 */
enum {
    REML_BTREE_MAX = 11,
    REML_BTREE_MIN = 5,
    REML_BTREE_MID = 6,
};

struct reml_map_node {
    atomic_size_t refs;
    uint16_t count;
    uint8_t is_leaf;
    uintptr_t keys[REML_BTREE_MAX];
    uintptr_t values[REML_BTREE_MAX];
    reml_map_node_t* children[REML_BTREE_MAX + 1];
};

static reml_map_node_t* reml_map_node_alloc(bool is_leaf, uint16_t count) {
    size_t size = is_leaf
        ? offsetof(reml_map_node_t, children)
        : sizeof(reml_map_node_t);
    reml_map_node_t* node = (reml_map_node_t*)malloc(size);
    if (node == NULL) {
        panic("Map node allocation failed");
    }
    atomic_init(&node->refs, 1);
    node->count = count;
    node->is_leaf = is_leaf ? 1 : 0;
    return node;
}

static reml_map_node_t* reml_map_node_retain(reml_map_node_t* node) {
    if (node != NULL) {
        atomic_fetch_add_explicit(&node->refs, 1, memory_order_relaxed);
    }
    return node;
}

void reml_map_tree_release(reml_map_node_t* node) {
    while (node != NULL) {
        if (atomic_fetch_sub_explicit(&node->refs, 1, memory_order_acq_rel) != 1) {
            return;
        }
        uint16_t count = node->count;
        for (uint16_t i = 0; i < count; ++i) {
            dec_ref((void*)node->keys[i]);
            dec_ref((void*)node->values[i]);
        }
        if (node->is_leaf) {
            free(node);
            return;
        }
        for (uint16_t i = 0; i < count; ++i) {
            reml_map_tree_release(node->children[i]);
        }
        reml_map_node_t* tail = node->children[count];
        free(node);
        node = tail;
    }
}

static uint16_t reml_map_node_search(
    const reml_map_node_t* node, uintptr_t key,
    const reml_collection_key_layout_t* layout, bool* found
) {
    uint16_t lo = 0;
    uint16_t hi = node->count;
    while (lo < hi) {
        uint16_t mid = lo + (uint16_t)((hi - lo) >> 1);
        int order = reml_collection_key_order_with_layout(layout, key, node->keys[mid]);
        if (order == 0) {
            *found = true;
            return mid;
        }
        if (order < 0) {
            hi = mid;
        } else {
            lo = (uint16_t)(mid + 1);
        }
    }
    *found = false;
    return lo;
}

static reml_map_node_t* reml_btree_clone_replace_value(
    const reml_map_node_t* node, uint16_t pos, uintptr_t value
) {
    uint16_t count = node->count;
    bool is_leaf = node->is_leaf != 0;
    reml_map_node_t* copy = reml_map_node_alloc(is_leaf, count);
    for (uint16_t i = 0; i < count; ++i) {
        copy->keys[i] = node->keys[i];
        inc_ref((void*)copy->keys[i]);
        copy->values[i] = i == pos ? value : node->values[i];
        inc_ref((void*)copy->values[i]);
    }
    if (!is_leaf) {
        for (uint16_t i = 0; i <= count; ++i) {
            copy->children[i] = reml_map_node_retain(node->children[i]);
        }
    }
    return copy;
}

/** Replaces `children[pos]` with `new_child` (transfers caller's reference to `new_child`). */
static reml_map_node_t* reml_btree_clone_replace_child(
    const reml_map_node_t* node, uint16_t pos, reml_map_node_t* new_child
) {
    uint16_t count = node->count;
    reml_map_node_t* copy = reml_map_node_alloc(false, count);
    for (uint16_t i = 0; i < count; ++i) {
        copy->keys[i] = node->keys[i];
        copy->values[i] = node->values[i];
        inc_ref((void*)copy->keys[i]);
        inc_ref((void*)copy->values[i]);
    }
    for (uint16_t i = 0; i <= count; ++i) {
        copy->children[i] = i == pos ? new_child : reml_map_node_retain(node->children[i]);
    }
    return copy;
}

typedef struct {
    reml_map_node_t* node;
    bool split;
    uintptr_t split_key;
    uintptr_t split_value;
    reml_map_node_t* right;
    bool replaced; ///< The key was already present, so the number of entries is unchanged.
} reml_btree_insert_res_t;

static reml_btree_insert_res_t reml_btree_insert(
    const reml_map_node_t* node, uintptr_t key, uintptr_t value,
    const reml_collection_key_layout_t* layout
) {
    reml_btree_insert_res_t res = {NULL, false, 0, 0, NULL, false};
    if (node == NULL) {
        reml_map_node_t* leaf = reml_map_node_alloc(true, 1);
        inc_ref((void*)key);
        inc_ref((void*)value);
        leaf->keys[0] = key;
        leaf->values[0] = value;
        res.node = leaf;
        return res;
    }

    bool found = false;
    uint16_t pos = reml_map_node_search(node, key, layout, &found);
    if (found) {
        // Keep the stored key, as an update of an existing key always has.
        res.node = reml_btree_clone_replace_value(node, pos, value);
        res.replaced = true;
        return res;
    }

    uint16_t count = node->count;
    if (node->is_leaf) {
        if (count < REML_BTREE_MAX) {
            reml_map_node_t* leaf = reml_map_node_alloc(true, (uint16_t)(count + 1));
            for (uint16_t i = 0; i < pos; ++i) {
                leaf->keys[i] = node->keys[i];
                leaf->values[i] = node->values[i];
                inc_ref((void*)leaf->keys[i]);
                inc_ref((void*)leaf->values[i]);
            }
            inc_ref((void*)key);
            inc_ref((void*)value);
            leaf->keys[pos] = key;
            leaf->values[pos] = value;
            for (uint16_t i = pos; i < count; ++i) {
                leaf->keys[i + 1] = node->keys[i];
                leaf->values[i + 1] = node->values[i];
                inc_ref((void*)leaf->keys[i + 1]);
                inc_ref((void*)leaf->values[i + 1]);
            }
            res.node = leaf;
            return res;
        }

        uintptr_t tmp_keys[REML_BTREE_MAX + 1];
        uintptr_t tmp_vals[REML_BTREE_MAX + 1];
        for (uint16_t i = 0; i < pos; ++i) {
            tmp_keys[i] = node->keys[i];
            tmp_vals[i] = node->values[i];
            inc_ref((void*)tmp_keys[i]);
            inc_ref((void*)tmp_vals[i]);
        }
        inc_ref((void*)key);
        inc_ref((void*)value);
        tmp_keys[pos] = key;
        tmp_vals[pos] = value;
        for (uint16_t i = pos; i < count; ++i) {
            tmp_keys[i + 1] = node->keys[i];
            tmp_vals[i + 1] = node->values[i];
            inc_ref((void*)tmp_keys[i + 1]);
            inc_ref((void*)tmp_vals[i + 1]);
        }

        reml_map_node_t* left = reml_map_node_alloc(true, REML_BTREE_MID);
        for (uint16_t i = 0; i < REML_BTREE_MID; ++i) {
            left->keys[i] = tmp_keys[i];
            left->values[i] = tmp_vals[i];
        }
        uint16_t right_count = (uint16_t)(REML_BTREE_MAX + 1 - REML_BTREE_MID - 1);
        reml_map_node_t* right = reml_map_node_alloc(true, right_count);
        for (uint16_t i = 0; i < right_count; ++i) {
            right->keys[i] = tmp_keys[REML_BTREE_MID + 1 + i];
            right->values[i] = tmp_vals[REML_BTREE_MID + 1 + i];
        }
        res.node = left;
        res.split = true;
        res.split_key = tmp_keys[REML_BTREE_MID];
        res.split_value = tmp_vals[REML_BTREE_MID];
        res.right = right;
        return res;
    }

    reml_btree_insert_res_t child_res =
        reml_btree_insert(node->children[pos], key, value, layout);
    if (!child_res.split) {
        res.node = reml_btree_clone_replace_child(node, pos, child_res.node);
        res.replaced = child_res.replaced;
        return res;
    }

    if (count < REML_BTREE_MAX) {
        reml_map_node_t* internal = reml_map_node_alloc(false, (uint16_t)(count + 1));
        for (uint16_t i = 0; i < pos; ++i) {
            internal->keys[i] = node->keys[i];
            internal->values[i] = node->values[i];
            inc_ref((void*)internal->keys[i]);
            inc_ref((void*)internal->values[i]);
            internal->children[i] = reml_map_node_retain(node->children[i]);
        }
        internal->keys[pos] = child_res.split_key;
        internal->values[pos] = child_res.split_value;
        internal->children[pos] = child_res.node;
        internal->children[pos + 1] = child_res.right;
        for (uint16_t i = pos; i < count; ++i) {
            internal->keys[i + 1] = node->keys[i];
            internal->values[i + 1] = node->values[i];
            inc_ref((void*)internal->keys[i + 1]);
            inc_ref((void*)internal->values[i + 1]);
            internal->children[i + 2] = reml_map_node_retain(node->children[i + 1]);
        }
        res.node = internal;
        return res;
    }

    uintptr_t tmp_keys[REML_BTREE_MAX + 1];
    uintptr_t tmp_vals[REML_BTREE_MAX + 1];
    reml_map_node_t* tmp_children[REML_BTREE_MAX + 2];
    for (uint16_t i = 0; i < pos; ++i) {
        tmp_keys[i] = node->keys[i];
        tmp_vals[i] = node->values[i];
        inc_ref((void*)tmp_keys[i]);
        inc_ref((void*)tmp_vals[i]);
        tmp_children[i] = reml_map_node_retain(node->children[i]);
    }
    tmp_keys[pos] = child_res.split_key;
    tmp_vals[pos] = child_res.split_value;
    tmp_children[pos] = child_res.node;
    tmp_children[pos + 1] = child_res.right;
    for (uint16_t i = pos; i < count; ++i) {
        tmp_keys[i + 1] = node->keys[i];
        tmp_vals[i + 1] = node->values[i];
        inc_ref((void*)tmp_keys[i + 1]);
        inc_ref((void*)tmp_vals[i + 1]);
        tmp_children[i + 2] = reml_map_node_retain(node->children[i + 1]);
    }

    reml_map_node_t* left = reml_map_node_alloc(false, REML_BTREE_MID);
    for (uint16_t i = 0; i < REML_BTREE_MID; ++i) {
        left->keys[i] = tmp_keys[i];
        left->values[i] = tmp_vals[i];
        left->children[i] = tmp_children[i];
    }
    left->children[REML_BTREE_MID] = tmp_children[REML_BTREE_MID];

    uint16_t right_count = (uint16_t)(REML_BTREE_MAX + 1 - REML_BTREE_MID - 1);
    reml_map_node_t* right = reml_map_node_alloc(false, right_count);
    for (uint16_t i = 0; i < right_count; ++i) {
        right->keys[i] = tmp_keys[REML_BTREE_MID + 1 + i];
        right->values[i] = tmp_vals[REML_BTREE_MID + 1 + i];
        right->children[i] = tmp_children[REML_BTREE_MID + 1 + i];
    }
    right->children[right_count] = tmp_children[REML_BTREE_MAX + 1];

    res.node = left;
    res.split = true;
    res.split_key = tmp_keys[REML_BTREE_MID];
    res.split_value = tmp_vals[REML_BTREE_MID];
    res.right = right;
    return res;
}

/**
 * Returns a new tree with the key bound to the value. The input tree is not consumed.
 * Adds one to `len` when the key is new.
 */
static reml_map_node_t* reml_map_node_insert(
    const reml_map_node_t* node, uintptr_t key, uintptr_t value,
    const reml_collection_key_layout_t* layout, int64_t* len
) {
    reml_btree_insert_res_t res = reml_btree_insert(node, key, value, layout);
    *len += res.replaced ? 0 : 1;
    if (!res.split) {
        return res.node;
    }
    reml_map_node_t* root = reml_map_node_alloc(false, 1);
    root->keys[0] = res.split_key;
    root->values[0] = res.split_value;
    root->children[0] = res.node;
    root->children[1] = res.right;
    return root;
}

/**
 * Rebalances `parent` after `children[idx]` was replaced by `child` (which may have
 * `child->count < REML_BTREE_MIN`). Takes ownership of `child`.
 */
static reml_map_node_t* reml_btree_fix_underflow(
    const reml_map_node_t* parent, uint16_t idx, reml_map_node_t* child
) {
    if (child->count >= REML_BTREE_MIN) {
        return reml_btree_clone_replace_child(parent, idx, child);
    }

    uint16_t pcount = parent->count;
    bool child_leaf = child->is_leaf != 0;

    // 1. Borrow from left sibling if it has > REML_BTREE_MIN keys.
    if (idx > 0 && parent->children[idx - 1]->count > REML_BTREE_MIN) {
        const reml_map_node_t* left = parent->children[idx - 1];
        uint16_t lcount = left->count;
        uint16_t ccount = child->count;

        reml_map_node_t* new_left = reml_map_node_alloc(child_leaf, (uint16_t)(lcount - 1));
        for (uint16_t i = 0; i < lcount - 1; ++i) {
            new_left->keys[i] = left->keys[i];
            new_left->values[i] = left->values[i];
            inc_ref((void*)new_left->keys[i]);
            inc_ref((void*)new_left->values[i]);
        }
        if (!child_leaf) {
            for (uint16_t i = 0; i <= lcount - 1; ++i) {
                new_left->children[i] = reml_map_node_retain(left->children[i]);
            }
        }

        reml_map_node_t* new_child = reml_map_node_alloc(child_leaf, (uint16_t)(ccount + 1));
        new_child->keys[0] = parent->keys[idx - 1];
        new_child->values[0] = parent->values[idx - 1];
        inc_ref((void*)new_child->keys[0]);
        inc_ref((void*)new_child->values[0]);
        for (uint16_t i = 0; i < ccount; ++i) {
            new_child->keys[i + 1] = child->keys[i];
            new_child->values[i + 1] = child->values[i];
            inc_ref((void*)new_child->keys[i + 1]);
            inc_ref((void*)new_child->values[i + 1]);
        }
        if (!child_leaf) {
            new_child->children[0] = reml_map_node_retain(left->children[lcount]);
            for (uint16_t i = 0; i <= ccount; ++i) {
                new_child->children[i + 1] = reml_map_node_retain(child->children[i]);
            }
        }

        reml_map_node_t* new_parent = reml_map_node_alloc(false, pcount);
        for (uint16_t i = 0; i < pcount; ++i) {
            if (i == idx - 1) {
                new_parent->keys[i] = left->keys[lcount - 1];
                new_parent->values[i] = left->values[lcount - 1];
            } else {
                new_parent->keys[i] = parent->keys[i];
                new_parent->values[i] = parent->values[i];
            }
            inc_ref((void*)new_parent->keys[i]);
            inc_ref((void*)new_parent->values[i]);
        }
        for (uint16_t i = 0; i <= pcount; ++i) {
            if (i == idx - 1) {
                new_parent->children[i] = new_left;
            } else if (i == idx) {
                new_parent->children[i] = new_child;
            } else {
                new_parent->children[i] = reml_map_node_retain(parent->children[i]);
            }
        }
        reml_map_tree_release(child);
        return new_parent;
    }

    // 2. Borrow from right sibling if it has > REML_BTREE_MIN keys.
    if (idx < pcount && parent->children[idx + 1]->count > REML_BTREE_MIN) {
        const reml_map_node_t* right = parent->children[idx + 1];
        uint16_t rcount = right->count;
        uint16_t ccount = child->count;

        reml_map_node_t* new_child = reml_map_node_alloc(child_leaf, (uint16_t)(ccount + 1));
        for (uint16_t i = 0; i < ccount; ++i) {
            new_child->keys[i] = child->keys[i];
            new_child->values[i] = child->values[i];
            inc_ref((void*)new_child->keys[i]);
            inc_ref((void*)new_child->values[i]);
        }
        new_child->keys[ccount] = parent->keys[idx];
        new_child->values[ccount] = parent->values[idx];
        inc_ref((void*)new_child->keys[ccount]);
        inc_ref((void*)new_child->values[ccount]);
        if (!child_leaf) {
            for (uint16_t i = 0; i <= ccount; ++i) {
                new_child->children[i] = reml_map_node_retain(child->children[i]);
            }
            new_child->children[ccount + 1] = reml_map_node_retain(right->children[0]);
        }

        reml_map_node_t* new_right = reml_map_node_alloc(child_leaf, (uint16_t)(rcount - 1));
        for (uint16_t i = 0; i < rcount - 1; ++i) {
            new_right->keys[i] = right->keys[i + 1];
            new_right->values[i] = right->values[i + 1];
            inc_ref((void*)new_right->keys[i]);
            inc_ref((void*)new_right->values[i]);
        }
        if (!child_leaf) {
            for (uint16_t i = 0; i <= rcount - 1; ++i) {
                new_right->children[i] = reml_map_node_retain(right->children[i + 1]);
            }
        }

        reml_map_node_t* new_parent = reml_map_node_alloc(false, pcount);
        for (uint16_t i = 0; i < pcount; ++i) {
            if (i == idx) {
                new_parent->keys[i] = right->keys[0];
                new_parent->values[i] = right->values[0];
            } else {
                new_parent->keys[i] = parent->keys[i];
                new_parent->values[i] = parent->values[i];
            }
            inc_ref((void*)new_parent->keys[i]);
            inc_ref((void*)new_parent->values[i]);
        }
        for (uint16_t i = 0; i <= pcount; ++i) {
            if (i == idx) {
                new_parent->children[i] = new_child;
            } else if (i == idx + 1) {
                new_parent->children[i] = new_right;
            } else {
                new_parent->children[i] = reml_map_node_retain(parent->children[i]);
            }
        }
        reml_map_tree_release(child);
        return new_parent;
    }

    // 3. Merge with a sibling + separator key from parent.
    uint16_t merge_idx = idx > 0 ? (uint16_t)(idx - 1) : idx;
    const reml_map_node_t* left = idx > 0 ? parent->children[idx - 1] : child;
    const reml_map_node_t* right = idx > 0 ? child : parent->children[idx + 1];
    uint16_t lcount = left->count;
    uint16_t rcount = right->count;
    uint16_t mcount = (uint16_t)(lcount + 1 + rcount);

    reml_map_node_t* merged = reml_map_node_alloc(child_leaf, mcount);
    for (uint16_t i = 0; i < lcount; ++i) {
        merged->keys[i] = left->keys[i];
        merged->values[i] = left->values[i];
        inc_ref((void*)merged->keys[i]);
        inc_ref((void*)merged->values[i]);
    }
    merged->keys[lcount] = parent->keys[merge_idx];
    merged->values[lcount] = parent->values[merge_idx];
    inc_ref((void*)merged->keys[lcount]);
    inc_ref((void*)merged->values[lcount]);
    for (uint16_t i = 0; i < rcount; ++i) {
        merged->keys[lcount + 1 + i] = right->keys[i];
        merged->values[lcount + 1 + i] = right->values[i];
        inc_ref((void*)merged->keys[lcount + 1 + i]);
        inc_ref((void*)merged->values[lcount + 1 + i]);
    }
    if (!child_leaf) {
        for (uint16_t i = 0; i <= lcount; ++i) {
            merged->children[i] = reml_map_node_retain(left->children[i]);
        }
        for (uint16_t i = 0; i <= rcount; ++i) {
            merged->children[lcount + 1 + i] = reml_map_node_retain(right->children[i]);
        }
    }

    reml_map_node_t* new_parent = reml_map_node_alloc(false, (uint16_t)(pcount - 1));
    for (uint16_t i = 0; i < merge_idx; ++i) {
        new_parent->keys[i] = parent->keys[i];
        new_parent->values[i] = parent->values[i];
        inc_ref((void*)new_parent->keys[i]);
        inc_ref((void*)new_parent->values[i]);
        new_parent->children[i] = reml_map_node_retain(parent->children[i]);
    }
    new_parent->children[merge_idx] = merged;
    for (uint16_t i = merge_idx + 1; i < pcount; ++i) {
        new_parent->keys[i - 1] = parent->keys[i];
        new_parent->values[i - 1] = parent->values[i];
        inc_ref((void*)new_parent->keys[i - 1]);
        inc_ref((void*)new_parent->values[i - 1]);
        new_parent->children[i] = reml_map_node_retain(parent->children[i + 1]);
    }
    reml_map_tree_release(child);
    return new_parent;
}

static reml_map_node_t* reml_btree_remove_min(
    const reml_map_node_t* node, uintptr_t* min_key, uintptr_t* min_value
) {
    uint16_t count = node->count;
    if (node->is_leaf) {
        *min_key = node->keys[0];
        *min_value = node->values[0];
        reml_map_node_t* leaf = reml_map_node_alloc(true, (uint16_t)(count - 1));
        for (uint16_t i = 1; i < count; ++i) {
            leaf->keys[i - 1] = node->keys[i];
            leaf->values[i - 1] = node->values[i];
            inc_ref((void*)leaf->keys[i - 1]);
            inc_ref((void*)leaf->values[i - 1]);
        }
        return leaf;
    }
    reml_map_node_t* new_left = reml_btree_remove_min(node->children[0], min_key, min_value);
    return reml_btree_fix_underflow(node, 0, new_left);
}

static reml_map_node_t* reml_btree_remove(
    const reml_map_node_t* node, uintptr_t key, const reml_collection_key_layout_t* layout,
    bool* found, uintptr_t* removed_value
) {
    if (node == NULL) {
        *found = false;
        *removed_value = 0;
        return NULL;
    }
    bool hit = false;
    uint16_t pos = reml_map_node_search(node, key, layout, &hit);
    uint16_t count = node->count;
    if (node->is_leaf) {
        if (!hit) {
            *found = false;
            *removed_value = 0;
            return NULL;
        }
        *found = true;
        *removed_value = node->values[pos];
        reml_map_node_t* leaf = reml_map_node_alloc(true, (uint16_t)(count - 1));
        for (uint16_t i = 0; i < pos; ++i) {
            leaf->keys[i] = node->keys[i];
            leaf->values[i] = node->values[i];
            inc_ref((void*)leaf->keys[i]);
            inc_ref((void*)leaf->values[i]);
        }
        for (uint16_t i = pos + 1; i < count; ++i) {
            leaf->keys[i - 1] = node->keys[i];
            leaf->values[i - 1] = node->values[i];
            inc_ref((void*)leaf->keys[i - 1]);
            inc_ref((void*)leaf->values[i - 1]);
        }
        return leaf;
    }

    if (hit) {
        *found = true;
        *removed_value = node->values[pos];
        uintptr_t succ_key = 0;
        uintptr_t succ_val = 0;
        reml_map_node_t* new_right =
            reml_btree_remove_min(node->children[pos + 1], &succ_key, &succ_val);
        reml_map_node_t* replaced = reml_map_node_alloc(false, count);
        for (uint16_t i = 0; i < count; ++i) {
            if (i == pos) {
                replaced->keys[i] = succ_key;
                replaced->values[i] = succ_val;
            } else {
                replaced->keys[i] = node->keys[i];
                replaced->values[i] = node->values[i];
            }
            inc_ref((void*)replaced->keys[i]);
            inc_ref((void*)replaced->values[i]);
        }
        for (uint16_t i = 0; i <= count; ++i) {
            replaced->children[i] =
                i == pos + 1 ? new_right : reml_map_node_retain(node->children[i]);
        }
        if (new_right->count < REML_BTREE_MIN) {
            reml_map_node_t* fixed =
                reml_btree_fix_underflow(replaced, (uint16_t)(pos + 1), reml_map_node_retain(new_right));
            reml_map_tree_release(replaced);
            return fixed;
        }
        return replaced;
    }

    reml_map_node_t* new_child =
        reml_btree_remove(node->children[pos], key, layout, found, removed_value);
    if (!*found) {
        return NULL;
    }
    return reml_btree_fix_underflow(node, pos, new_child);
}

static reml_map_node_t* reml_map_node_remove(
    const reml_map_node_t* node, uintptr_t key, const reml_collection_key_layout_t* layout,
    bool* found, uintptr_t* removed_value
) {
    reml_map_node_t* new_root = reml_btree_remove(node, key, layout, found, removed_value);
    if (!*found || new_root == NULL) {
        return NULL;
    }
    if (new_root->count == 0) {
        reml_map_node_t* promoted =
            new_root->is_leaf ? NULL : reml_map_node_retain(new_root->children[0]);
        reml_map_tree_release(new_root);
        return promoted;
    }
    return new_root;
}

reml_map_node_t* reml_map_tree_retain(reml_map_node_t* root) {
    return reml_map_node_retain(root);
}

reml_map_node_t* reml_map_tree_insert(
    const reml_map_node_t* root, uintptr_t key, uintptr_t value,
    const reml_collection_key_layout_t* layout
) {
    int64_t added = 0;
    return reml_map_node_insert(root, key, value, layout, &added);
}

bool reml_map_tree_find(
    const reml_map_node_t* node, uintptr_t key, const reml_collection_key_layout_t* layout,
    uintptr_t* value_out
) {
    while (node != NULL) {
        bool found = false;
        uint16_t pos = reml_map_node_search(node, key, layout, &found);
        if (found) {
            if (value_out != NULL) {
                *value_out = node->values[pos];
            }
            return true;
        }
        if (node->is_leaf) {
            return false;
        }
        node = node->children[pos];
    }
    return false;
}

int64_t reml_map_tree_keys(const reml_map_node_t* node, uintptr_t* out) {
    if (node == NULL) {
        return 0;
    }
    uint16_t count = node->count;
    if (node->is_leaf) {
        for (uint16_t i = 0; i < count; ++i) {
            out[i] = node->keys[i];
        }
        return count;
    }
    int64_t total = 0;
    for (uint16_t i = 0; i < count; ++i) {
        total += reml_map_tree_keys(node->children[i], out + total);
        out[total++] = node->keys[i];
    }
    return total + reml_map_tree_keys(node->children[count], out + total);
}

bool reml_map_find(void* map_ptr, uintptr_t key, uintptr_t* value_out) {
    const reml_map_t* map = (const reml_map_t*)map_ptr;
    if (map == NULL) {
        return false;
    }
    const reml_collection_key_layout_t* layout = reml_collection_key_layout(map);
    return reml_map_tree_find(map->root, key, layout, value_out);
}

static reml_map_entry_t* reml_map_entry_new(uintptr_t key, uintptr_t value) {
    reml_map_entry_t* entry = (reml_map_entry_t*)malloc(sizeof(reml_map_entry_t));
    if (entry == NULL) {
        panic("Map entry allocation failed");
    }
    inc_ref((void*)key);
    inc_ref((void*)value);
    entry->key = key;
    entry->value = value;
    entry->next = NULL;
    return entry;
}

static void reml_map_entries_append(const reml_map_node_t* node, reml_map_entry_t*** tail) {
    if (node == NULL) {
        return;
    }
    uint16_t count = node->count;
    if (node->is_leaf) {
        for (uint16_t i = 0; i < count; ++i) {
            **tail = reml_map_entry_new(node->keys[i], node->values[i]);
            *tail = &(**tail)->next;
        }
        return;
    }
    for (uint16_t i = 0; i < count; ++i) {
        reml_map_entries_append(node->children[i], tail);
        **tail = reml_map_entry_new(node->keys[i], node->values[i]);
        *tail = &(**tail)->next;
    }
    reml_map_entries_append(node->children[count], tail);
}

reml_map_entry_t* reml_map_entries(void* map_ptr) {
    reml_map_t* map = (reml_map_t*)map_ptr;
    if (map == NULL) {
        return NULL;
    }
    reml_map_entry_t* current = __atomic_load_n(&map->head, __ATOMIC_ACQUIRE);
    if (current != NULL || map->root == NULL) {
        return current;
    }
    reml_map_entry_t* built = NULL;
    reml_map_entry_t** tail = &built;
    reml_map_entries_append(map->root, &tail);
    reml_map_entry_t* expected = NULL;
    if (__atomic_compare_exchange_n(
            &map->head, &expected, built, false, __ATOMIC_RELEASE, __ATOMIC_ACQUIRE)) {
        return built;
    }
    // Another thread published its list first. Drop ours and use theirs.
    while (built != NULL) {
        reml_map_entry_t* next = built->next;
        dec_ref((void*)built->key);
        dec_ref((void*)built->value);
        free(built);
        built = next;
    }
    return expected;
}

REML_WEAK void* Map_u002Efrom_pairs(void* pairs_ptr, int32_t duplicate_key_ctor_tag) {
    reml_map_t* map = (reml_map_t*)Map_u002Eempty_map();
    reml_list_node_t* node = (reml_list_node_t*)pairs_ptr;
    while (node != NULL) {
        void* pair_ptr = node->head;
        if (pair_ptr == NULL) {
            panic("Map.from_pairs pair is null");
        }
        uintptr_t key = (uintptr_t)reml_tuple_get(pair_ptr, 0);
        uintptr_t value = (uintptr_t)reml_tuple_get(pair_ptr, 1);

        if (reml_map_find(map, key, NULL)) {
            // Returns CollectError::DuplicateKey(key) as an Err payload.
            dec_ref(map);
            void* duplicate_key = reml_adt_new(duplicate_key_ctor_tag, (void*)key);
            return reml_result_err_payload(duplicate_key);
        }

        void* next_map = Map_u002Einsert(map, key, value);
        dec_ref(map);
        map = (reml_map_t*)next_map;
        node = node->tail;
    }
    return reml_result_ok_payload(map);
}

REML_WEAK void* Map_u002Eempty_map(void) {
    reml_map_t* map = (reml_map_t*)mem_alloc(sizeof(reml_map_t));
    reml_set_type_tag(map, REML_TAG_MAP);
    map->head = NULL;
    map->root = NULL;
    map->len = 0;
    return map;
}

REML_WEAK void* Map_u002Einsert(void* map_ptr, uintptr_t key, uintptr_t value) {
    reml_map_t* source = (reml_map_t*)map_ptr;
    reml_map_t* result = (reml_map_t*)Map_u002Eempty_map();
    reml_collection_key_layout_inherit(result, source);
    const reml_collection_key_layout_t* layout = reml_collection_key_layout(source);
    result->len = source == NULL ? 0 : source->len;
    result->root = reml_map_node_insert(
        source == NULL ? NULL : source->root, key, value, layout, &result->len);
    return result;
}

void* reml_map_remove(void* map_ptr, uintptr_t key, void** removed_out) {
    if (removed_out != NULL) {
        *removed_out = NULL;
    }
    reml_map_t* source = (reml_map_t*)map_ptr;
    if (source == NULL || reml_get_type_tag(source) != REML_TAG_MAP) {
        return NULL;
    }
    reml_map_t* result = (reml_map_t*)Map_u002Eempty_map();
    reml_collection_key_layout_inherit(result, source);
    const reml_collection_key_layout_t* layout = reml_collection_key_layout(source);
    bool found = false;
    uintptr_t removed_value = 0;
    reml_map_node_t* new_root =
        reml_map_node_remove(source->root, key, layout, &found, &removed_value);
    if (found) {
        result->root = new_root;
        result->len = source->len - 1;
        if (removed_out != NULL) {
            *removed_out = (void*)removed_value;
        }
    } else {
        result->root = reml_map_node_retain(source->root);
        result->len = source->len;
    }
    return result;
}

REML_WEAK bool Map_u002Econtains_key(void* map_ptr, uintptr_t key) {
    return reml_map_find(map_ptr, key, NULL);
}

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void* Set_u002Eempty_set(void) {
    return reml_set_new();
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void* Set_u002Einsert(void* set_ptr, uintptr_t value) {
    void* source = set_ptr;
    if (source == NULL) {
        source = reml_set_new();
    }
    void* next = reml_set_insert(source, (void*)value);
    if (set_ptr == NULL) {
        dec_ref(source);
    }
    return next;
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK bool Set_u002Econtains(void* set_ptr, uintptr_t value) {
    return set_ptr != NULL && reml_set_contains(set_ptr, (void*)value) != 0;
}
#endif

REML_WEAK int64_t Set_u002Elen(void* set_ptr) {
    return set_ptr == NULL ? 0 : reml_set_len(set_ptr);
}

/*
 * Fallback for linking method dispatch in the standalone native archive.
 * When linked with the Rust runtime, the strong Rust implementation replaces this weak definition.
 */
#if !defined(REML_RUNTIME_RUST_EMBEDDED) || defined(__GNUC__) || defined(__clang__)
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void* Set_u002Efrom_list(void* values) {
    void* set = Set_u002Eempty_set();
    if (values == NULL) {
        return set;
    }

    if (reml_get_type_tag(values) == REML_TAG_ARRAY) {
        reml_array_t* array = (reml_array_t*)values;
        for (int64_t i = 0; i < array->len; i++) {
            void* next = reml_set_insert_collected(set, array->items[i]);
            dec_ref(set);
            set = next;
        }
        return set;
    }

    for (reml_list_node_t* node = (reml_list_node_t*)values; node != NULL; node = node->tail) {
        void* next = reml_set_insert_collected(set, node->head);
        dec_ref(set);
        set = next;
    }
    return set;
}
#endif
#endif  // standalone native runtime or weak-symbol toolchain

REML_WEAK void* reml_std_collections_map_empty_map(void) { return Map_u002Eempty_map(); }

/* P30-018 canonical spelling. The historical empty_map export remains available. */
REML_WEAK void* reml_std_collections_map_empty(void) { return Map_u002Eempty_map(); }

REML_WEAK void* reml_std_collections_map_insert(void* map_ptr, void* key, void* value) {
    return Map_u002Einsert(map_ptr, (uintptr_t)key, (uintptr_t)value);
}

REML_WEAK bool reml_std_collections_map_contains_key(void* map_ptr, void* key) {
    return Map_u002Econtains_key(map_ptr, (uintptr_t)key);
}

REML_WEAK int64_t reml_std_collections_map_len(void* map_ptr) {
    return map_ptr == NULL ? 0 : ((const reml_map_t*)map_ptr)->len;
}

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void* reml_std_collections_set_empty_set(void) { return Set_u002Eempty_set(); }
#endif

/* P30-018 canonical spelling. The historical empty_set export remains available. */
REML_WEAK void* reml_std_collections_set_empty(void) { return Set_u002Eempty_set(); }

REML_WEAK int64_t reml_std_collections_set_len(void* set_ptr) { return Set_u002Elen(set_ptr); }

REML_WEAK void reml_std_collections_native_map_dispose(void* map_ptr) {
    dec_ref(map_ptr);
}

REML_WEAK void reml_std_collections_native_set_dispose(void* set_ptr) {
    dec_ref(set_ptr);
}

#if !defined(REML_RUNTIME_RUST_EMBEDDED)
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void* reml_std_collections_set_from_list(void* values) {
    return Set_u002Efrom_list(values);
}
#endif
#endif

#if defined(__GNUC__) || defined(__clang__)
__attribute__((visibility("hidden")))
#endif
void* reml_private_table_new(void) {
    reml_table_t* table = (reml_table_t*)mem_alloc(sizeof(reml_table_t));
    reml_set_type_tag(table, REML_TAG_TABLE);
    table->head = NULL;
    table->tail = NULL;
    table->buckets = NULL;
    table->bucket_count = 0;
    table->len = 0;
    return table;
}

static uint64_t reml_table_mix64(uint64_t x) {
    x += 0x9e3779b97f4a7c15ULL;
    x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9ULL;
    x = (x ^ (x >> 27)) * 0x94d049bb133111ebULL;
    return x ^ (x >> 31);
}

static uint64_t reml_table_hash_bytes(const void* data, size_t len, uint64_t seed) {
    uint64_t hash = 0xcbf29ce484222325ULL ^ seed;
    const uint8_t* bytes = (const uint8_t*)data;
    for (size_t i = 0; i < len; ++i) {
        hash ^= bytes[i];
        hash *= 0x100000001b3ULL;
    }
    return reml_table_mix64(hash);
}

static uint64_t reml_table_key_hash(uintptr_t key, int depth) {
    if (key == 0 || depth > 32) {
        return 0x517cc1b727220a95ULL;
    }
    void* ptr = (void*)key;
    uint32_t tag = reml_get_type_tag(ptr);
    switch (tag) {
        case REML_TAG_INT:
            return reml_table_mix64((uint64_t)reml_unbox_i64(ptr));
        case REML_TAG_BOOL:
            return reml_table_mix64(reml_unbox_bool(ptr) ? 1ULL : 0ULL);
        case REML_TAG_CHAR:
            return reml_table_mix64((uint64_t)reml_unbox_char(ptr));
        case REML_TAG_FLOAT: {
            double d = reml_unbox_float(ptr);
            if (isnan(d)) {
                return reml_table_mix64(0x7ff8000000000000ULL);
            }
            if (d == 0.0) {
                d = 0.0;
            }
            uint64_t bits = 0;
            memcpy(&bits, &d, sizeof(bits));
            return reml_table_mix64(bits);
        }
        case REML_TAG_STRING: {
            uint64_t seed = reml_path_has_native_style(ptr) ? 1ULL : 0ULL;
            reml_string_t s = reml_unbox_string(ptr);
            size_t len = s.length > 0 ? (size_t)s.length : 0;
            return reml_table_hash_bytes(s.data, len, seed);
        }
        case REML_TAG_ARRAY: {
            // A Bytes key is stored either as a string or as an array of byte values, and the
            // two compare equal, so hash an array of bytes like the string with the same content.
            // A plain string uses seed 1: reml_path_has_native_style is true for it.
            const reml_array_t* array = (const reml_array_t*)ptr;
            uint64_t hash = 0xcbf29ce484222325ULL ^ 1ULL;
            for (int64_t i = 0; i < array->len; ++i) {
                void* item = array->items[i];
                if (item == NULL || reml_get_type_tag(item) != REML_TAG_INT) {
                    return reml_table_mix64(tag);
                }
                int64_t byte = reml_unbox_i64(item);
                if (byte < 0 || byte > UINT8_MAX) {
                    return reml_table_mix64(tag);
                }
                hash ^= (uint8_t)byte;
                hash *= 0x100000001b3ULL;
            }
            return reml_table_mix64(hash);
        }
        case REML_TAG_TUPLE: {
            const reml_tuple_t* tuple = (const reml_tuple_t*)ptr;
            uint64_t acc = reml_table_mix64((uint64_t)tuple->len);
            for (int64_t i = 0; i < tuple->len; ++i) {
                acc = reml_table_mix64(acc ^ reml_table_key_hash((uintptr_t)tuple->items[i], depth + 1));
            }
            return acc;
        }
        case REML_TAG_RECORD: {
            reml_record_key_fields_t fields;
            if (!reml_record_key_fields(ptr, &fields)) {
                if (fields.fields != fields.local) {
                    free(fields.fields);
                }
                return reml_table_mix64(REML_TAG_RECORD);
            }
            uint64_t acc = reml_table_mix64((uint64_t)fields.count);
            for (int64_t i = 0; i < fields.count; ++i) {
                size_t name_len = fields.fields[i].name.length > 0 ? (size_t)fields.fields[i].name.length : 0;
                uint64_t nh = reml_table_hash_bytes(fields.fields[i].name.data, name_len, 0);
                uint64_t vh = reml_table_key_hash((uintptr_t)fields.fields[i].value, depth + 1);
                acc = reml_table_mix64(acc ^ nh ^ vh);
            }
            if (fields.fields != fields.local) {
                free(fields.fields);
            }
            return acc;
        }
        case REML_TAG_ADT: {
            uintptr_t payload = (uintptr_t)reml_adt_payload(ptr);
            return reml_table_mix64(REML_TAG_ADT) ^ reml_table_key_hash(payload, depth + 1);
        }
        default:
            return reml_table_mix64(tag);
    }
}

static bool reml_table_rehash(reml_table_t* table, size_t new_bucket_count) {
    reml_table_entry_t** new_buckets =
        (reml_table_entry_t**)calloc(new_bucket_count, sizeof(reml_table_entry_t*));
    if (new_buckets == NULL) {
        return false;
    }
    size_t mask = new_bucket_count - 1;
    for (reml_table_entry_t* entry = table->head; entry != NULL; entry = entry->next) {
        size_t idx = (size_t)entry->hash & mask;
        entry->hash_next = new_buckets[idx];
        new_buckets[idx] = entry;
    }
    free(table->buckets);
    table->buckets = new_buckets;
    table->bucket_count = new_bucket_count;
    return true;
}

#if defined(__GNUC__) || defined(__clang__)
__attribute__((visibility("hidden")))
#endif
bool reml_private_table_insert(void* table_ptr, void* key_ptr, void* value_ptr, void** previous) {
    reml_table_t* table = (reml_table_t*)table_ptr;
    *previous = NULL;
    if (table == NULL || reml_get_type_tag(table) != REML_TAG_TABLE) {
        return false;
    }

    uintptr_t key = (uintptr_t)key_ptr;
    uintptr_t value = (uintptr_t)value_ptr;
    const reml_collection_key_layout_t* layout = reml_collection_key_layout(table);
    uint64_t hash = reml_table_key_hash(key, 0);

    if (table->bucket_count > 0) {
        size_t idx = (size_t)hash & (table->bucket_count - 1);
        for (reml_table_entry_t* current = table->buckets[idx]; current != NULL;
             current = current->hash_next) {
            if (current->hash == hash
                && reml_collection_key_equals_with_layout(layout, current->key, key)) {
                inc_ref((void*)value);
                *previous = (void*)current->value;
                current->value = value;
                return true;
            }
        }
    }

    if (table->bucket_count == 0) {
        if (!reml_table_rehash(table, 16)) {
            return false;
        }
    } else if (table->len >= table->bucket_count) {
        if (!reml_table_rehash(table, table->bucket_count * 2)) {
            return false;
        }
    }

    reml_table_entry_t* entry = (reml_table_entry_t*)malloc(sizeof(reml_table_entry_t));
    if (entry == NULL) {
        return false;
    }
    inc_ref((void*)key);
    inc_ref((void*)value);
    entry->key = key;
    entry->value = value;
    entry->next = NULL;
    entry->prev = table->tail;
    entry->hash = hash;

    size_t idx = (size_t)hash & (table->bucket_count - 1);
    entry->hash_next = table->buckets[idx];
    table->buckets[idx] = entry;

    if (table->tail != NULL) {
        table->tail->next = entry;
    } else {
        table->head = entry;
    }
    table->tail = entry;
    table->len += 1;
    return true;
}

#if defined(__GNUC__) || defined(__clang__)
__attribute__((visibility("hidden")))
#endif
/** 指定したキーの値の格納位置を返す。キーがなければ NULL を返し、所有権は動かさない。 */
void** reml_private_table_find(void* table_ptr, void* key_ptr) {
    reml_table_t* table = (reml_table_t*)table_ptr;
    if (table == NULL || reml_get_type_tag(table) != REML_TAG_TABLE || table->bucket_count == 0) {
        return NULL;
    }
    uintptr_t key = (uintptr_t)key_ptr;
    const reml_collection_key_layout_t* layout = reml_collection_key_layout(table);
    uint64_t hash = reml_table_key_hash(key, 0);
    size_t idx = (size_t)hash & (table->bucket_count - 1);
    for (reml_table_entry_t* entry = table->buckets[idx]; entry != NULL; entry = entry->hash_next) {
        if (entry->hash == hash
            && reml_collection_key_equals_with_layout(layout, entry->key, key)) {
            return (void**)&entry->value;
        }
    }
    return NULL;
}

#if defined(__GNUC__) || defined(__clang__)
__attribute__((visibility("hidden")))
#endif
int64_t reml_private_table_len(void* table_ptr) {
    const reml_table_t* table = (const reml_table_t*)table_ptr;
    return table == NULL || reml_get_type_tag((void*)table) != REML_TAG_TABLE
        ? 0
        : (int64_t)table->len;
}

#if defined(__GNUC__) || defined(__clang__)
__attribute__((visibility("hidden")))
#endif
bool reml_private_table_remove(
    void* table_ptr, void* key_ptr, void** removed_key, void** removed_value
) {
    *removed_key = NULL;
    *removed_value = NULL;
    reml_table_t* table = (reml_table_t*)table_ptr;
    if (table == NULL || reml_get_type_tag(table) != REML_TAG_TABLE || table->len == 0
        || table->bucket_count == 0) {
        return false;
    }

    uintptr_t key = (uintptr_t)key_ptr;
    const reml_collection_key_layout_t* layout = reml_collection_key_layout(table);
    uint64_t hash = reml_table_key_hash(key, 0);
    size_t idx = (size_t)hash & (table->bucket_count - 1);

    reml_table_entry_t** link = &table->buckets[idx];
    while (*link != NULL) {
        reml_table_entry_t* entry = *link;
        if (entry->hash == hash
            && reml_collection_key_equals_with_layout(layout, entry->key, key)) {
            *link = entry->hash_next;
            if (entry->prev != NULL) {
                entry->prev->next = entry->next;
            } else {
                table->head = entry->next;
            }
            if (entry->next != NULL) {
                entry->next->prev = entry->prev;
            } else {
                table->tail = entry->prev;
            }
            table->len -= 1;
            *removed_key = (void*)entry->key;
            *removed_value = (void*)entry->value;
            free(entry);
            return true;
        }
        link = &entry->hash_next;
    }
    return false;
}

REML_WEAK void* Box_u002Eof(uintptr_t value) {
    reml_box_t* boxed = (reml_box_t*)mem_alloc(sizeof(reml_box_t));
    reml_set_type_tag(boxed, REML_TAG_BOX);
    boxed->value = value;
    boxed->owns_payload = 0;
    boxed->occupied = 1;
    return boxed;
}

REML_WEAK uintptr_t Box_u002Eunbox(void* box_ptr) {
    reml_box_t* boxed = (reml_box_t*)box_ptr;
    if (boxed == NULL || reml_get_type_tag(boxed) != REML_TAG_BOX) {
        panic("Box.unbox target is null or has a mismatched type tag");
    }
    if (!boxed->occupied) {
        panic("Box.unbox target has already been consumed");
    }
    uintptr_t value = boxed->value;
    boxed->value = 0;
    boxed->owns_payload = 0;
    boxed->occupied = 0;
    return value;
}

REML_WEAK void* reml_box_from_owned(void* value) {
    reml_box_t* boxed = (reml_box_t*)mem_alloc(sizeof(reml_box_t));
    reml_set_type_tag(boxed, REML_TAG_BOX);
    boxed->value = (uintptr_t)value;
    boxed->owns_payload = 1;
    boxed->occupied = 1;
    return boxed;
}

REML_WEAK void* reml_box_take_owned(void* box_ptr) {
    reml_box_t* boxed = (reml_box_t*)box_ptr;
    if (boxed == NULL || reml_get_type_tag(boxed) != REML_TAG_BOX) {
        panic("Box take target is null or has a mismatched type tag");
    }
    if (!boxed->occupied || !boxed->owns_payload) {
        panic("Box take target has no owned payload");
    }
    void* value = (void*)boxed->value;
    boxed->value = 0;
    boxed->owns_payload = 0;
    boxed->occupied = 0;
    return value;
}

void* List_u002Ehead(void* list) {
    if (list == NULL) {
        return NULL;
    }
    void* value = NULL;
    reml_type_tag_t tag = reml_get_type_tag(list);
    if (tag == REML_TAG_ARRAY) {
        const reml_array_t* array = (const reml_array_t*)list;
        if (array->len <= 0 || array->items == NULL) {
            return NULL;
        }
        value = array->items[0];
    } else if (tag == REML_TAG_LIST) {
        const reml_list_node_t* node = (const reml_list_node_t*)list;
        value = node->head;
    } else {
        return NULL;
    }
    inc_ref(value);
    return value;
}

bool List_u002Eis_empty(void* list) {
    if (list == NULL) {
        return true;
    }
    if (reml_get_type_tag(list) == REML_TAG_ARRAY) {
        const reml_array_t* array = (const reml_array_t*)list;
        return array->len <= 0;
    }
    return false;
}

bool std_u002Ecollections_u002Elist_u002Eis_empty(void* list) {
    return List_u002Eis_empty(list);
}

int64_t reml_std_collections_list_len(void* list) {
    if (list == NULL) {
        return 0;
    }
    if (reml_get_type_tag(list) == REML_TAG_ARRAY) {
        const reml_array_t* array = (const reml_array_t*)list;
        return array->len > 0 ? array->len : 0;
    }
    const reml_list_node_t* node = (const reml_list_node_t*)list;
    int64_t len = 0;
    while (node != NULL) {
        len++;
        node = node->tail;
    }
    return len;
}

int64_t List_u002Elength(void* list) {
    return reml_std_collections_list_len(list);
}

int64_t std_u002Ecollections_u002Elist_u002Elength(void* list) {
    return reml_std_collections_list_len(list);
}

void* reml_list_from_ptrs(void* const* values, size_t count) {
    void* list = List_u002Eempty();
    if (values == NULL || count == 0) {
        return list;
    }
    for (size_t i = count; i > 0; i--) {
        void* next = List_u002Epush_front(list, values[i - 1]);
        dec_ref(list);
        list = next;
    }
    return list;
}

void* reml_list_from_owned(void** values, size_t count) {
    void* list = reml_list_from_ptrs(values, count);
    if (values != NULL && count > 0) {
        for (size_t i = 0; i < count; i++) {
            if (values[i] != NULL) {
                dec_ref(values[i]);
            }
        }
    }
    return list;
}

void* reml_std_collections_list_singleton(void* value) {
    return List_u002Epush_front(NULL, value);
}

void* List_u002Erange(int64_t start, int64_t end) {
    void* list = List_u002Eempty();
    if (end <= start) {
        return list;
    }
    for (int64_t value = end - 1; value >= start; value--) {
        void* boxed = reml_box_i64(value);
        void* next = List_u002Epush_front(list, boxed);
        dec_ref(list);
        dec_ref(boxed);
        list = next;
        if (value == INT64_MIN) {
            break;
        }
    }
    return list;
}

void* List_u002Epop_front(void* list) {
    if (list == NULL) {
        return NULL;
    }
    if (reml_get_type_tag(list) == REML_TAG_ARRAY) {
        const reml_array_t* array = (const reml_array_t*)list;
        if (array->len <= 0 || array->items == NULL) {
            return NULL;
        }
        void* head = array->items[0];
        int64_t tail_len = array->len - 1;
        void* tail = reml_array_from(tail_len, tail_len == 0 ? NULL : array->items + 1);
        void* values[2] = { head, tail };
        void* result = reml_tuple_from(2, values);
        dec_ref(tail);
        return result;
    }
    const reml_list_node_t* node = (const reml_list_node_t*)list;
    void* values[2] = { node->head, (void*)node->tail };
    return reml_tuple_from(2, values);
}

void* std_u002Ecollections_u002Elist_u002Epop_front(void* list) {
    return List_u002Epop_front(list);
}
