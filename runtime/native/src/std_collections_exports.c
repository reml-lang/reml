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

static int reml_compare_collection_values(uintptr_t lhs, uintptr_t rhs, key_comparison_t comparison) {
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
 * Map storage: a persistent AVL tree. Versions of a map share every subtree an update does not
 * touch, so insert copies O(log n) nodes and lookup is O(log n). Nodes are immutable once
 * published and reference counted, so versions can be read from several threads. A node owns
 * one reference to its key and value.
 */
struct reml_map_node {
    uintptr_t key;
    uintptr_t value;
    reml_map_node_t* left;
    reml_map_node_t* right;
    int32_t height;
    atomic_size_t refs;
};

static int32_t reml_map_height(const reml_map_node_t* node) {
    return node == NULL ? 0 : node->height;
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
        reml_map_node_t* left = node->left;
        reml_map_node_t* right = node->right;
        dec_ref((void*)node->key);
        dec_ref((void*)node->value);
        free(node);
        // Recurse on one side and loop on the other. The tree is balanced, so depth stays small.
        reml_map_tree_release(left);
        node = right;
    }
}

/** Creates a node that takes over the caller's references to `left` and `right`. */
static reml_map_node_t* reml_map_node_make(
    uintptr_t key, uintptr_t value, reml_map_node_t* left, reml_map_node_t* right
) {
    reml_map_node_t* node = (reml_map_node_t*)malloc(sizeof(reml_map_node_t));
    if (node == NULL) {
        panic("Map node allocation failed");
    }
    inc_ref((void*)key);
    inc_ref((void*)value);
    node->key = key;
    node->value = value;
    node->left = left;
    node->right = right;
    int32_t lh = reml_map_height(left);
    int32_t rh = reml_map_height(right);
    node->height = (lh > rh ? lh : rh) + 1;
    atomic_init(&node->refs, 1);
    return node;
}

/** Builds a balanced node from a key, value and two subtrees. Takes over `left` and `right`. */
static reml_map_node_t* reml_map_node_balance(
    uintptr_t key, uintptr_t value, reml_map_node_t* left, reml_map_node_t* right
) {
    int32_t lh = reml_map_height(left);
    int32_t rh = reml_map_height(right);
    if (lh > rh + 1) {
        reml_map_node_t* result;
        if (reml_map_height(left->left) >= reml_map_height(left->right)) {
            result = reml_map_node_make(
                left->key, left->value, reml_map_node_retain(left->left),
                reml_map_node_make(key, value, reml_map_node_retain(left->right), right));
        } else {
            reml_map_node_t* mid = left->right;
            result = reml_map_node_make(
                mid->key, mid->value,
                reml_map_node_make(
                    left->key, left->value, reml_map_node_retain(left->left),
                    reml_map_node_retain(mid->left)),
                reml_map_node_make(key, value, reml_map_node_retain(mid->right), right));
        }
        reml_map_tree_release(left);
        return result;
    }
    if (rh > lh + 1) {
        reml_map_node_t* result;
        if (reml_map_height(right->right) >= reml_map_height(right->left)) {
            result = reml_map_node_make(
                right->key, right->value,
                reml_map_node_make(key, value, left, reml_map_node_retain(right->left)),
                reml_map_node_retain(right->right));
        } else {
            reml_map_node_t* mid = right->left;
            result = reml_map_node_make(
                mid->key, mid->value,
                reml_map_node_make(key, value, left, reml_map_node_retain(mid->left)),
                reml_map_node_make(
                    right->key, right->value, reml_map_node_retain(mid->right),
                    reml_map_node_retain(right->right)));
        }
        reml_map_tree_release(right);
        return result;
    }
    return reml_map_node_make(key, value, left, right);
}

/** Returns a new tree with the key bound to the value. The input tree is not consumed. */
static reml_map_node_t* reml_map_node_insert(
    const reml_map_node_t* node, uintptr_t key, uintptr_t value,
    const reml_collection_key_layout_t* layout
) {
    if (node == NULL) {
        return reml_map_node_make(key, value, NULL, NULL);
    }
    int order = reml_collection_key_order_with_layout(layout, key, node->key);
    if (order == 0) {
        // Keep the stored key, as an update of an existing key always has.
        return reml_map_node_make(
            node->key, value, reml_map_node_retain(node->left), reml_map_node_retain(node->right));
    }
    if (order < 0) {
        return reml_map_node_balance(
            node->key, node->value, reml_map_node_insert(node->left, key, value, layout),
            reml_map_node_retain(node->right));
    }
    return reml_map_node_balance(
        node->key, node->value, reml_map_node_retain(node->left),
        reml_map_node_insert(node->right, key, value, layout));
}

static reml_map_node_t* reml_map_node_remove_min(
    const reml_map_node_t* node, uintptr_t* min_key, uintptr_t* min_value
) {
    if (node->left == NULL) {
        *min_key = node->key;
        *min_value = node->value;
        return reml_map_node_retain(node->right);
    }
    reml_map_node_t* new_left = reml_map_node_remove_min(node->left, min_key, min_value);
    return reml_map_node_balance(
        node->key, node->value, new_left, reml_map_node_retain(node->right));
}

static reml_map_node_t* reml_map_node_remove(
    const reml_map_node_t* node, uintptr_t key, const reml_collection_key_layout_t* layout,
    bool* found, uintptr_t* removed_value
) {
    if (node == NULL) {
        *found = false;
        *removed_value = 0;
        return NULL;
    }
    int order = reml_collection_key_order_with_layout(layout, key, node->key);
    if (order < 0) {
        reml_map_node_t* new_left =
            reml_map_node_remove(node->left, key, layout, found, removed_value);
        if (!*found) {
            return NULL;
        }
        return reml_map_node_balance(
            node->key, node->value, new_left, reml_map_node_retain(node->right));
    }
    if (order > 0) {
        reml_map_node_t* new_right =
            reml_map_node_remove(node->right, key, layout, found, removed_value);
        if (!*found) {
            return NULL;
        }
        return reml_map_node_balance(
            node->key, node->value, reml_map_node_retain(node->left), new_right);
    }
    *found = true;
    *removed_value = node->value;
    if (node->left == NULL) {
        return reml_map_node_retain(node->right);
    }
    if (node->right == NULL) {
        return reml_map_node_retain(node->left);
    }
    uintptr_t min_key = 0;
    uintptr_t min_value = 0;
    reml_map_node_t* new_right = reml_map_node_remove_min(node->right, &min_key, &min_value);
    return reml_map_node_balance(
        min_key, min_value, reml_map_node_retain(node->left), new_right);
}

reml_map_node_t* reml_map_tree_retain(reml_map_node_t* root) {
    return reml_map_node_retain(root);
}

reml_map_node_t* reml_map_tree_insert(
    const reml_map_node_t* root, uintptr_t key, uintptr_t value,
    const reml_collection_key_layout_t* layout
) {
    return reml_map_node_insert(root, key, value, layout);
}

bool reml_map_tree_find(
    const reml_map_node_t* node, uintptr_t key, const reml_collection_key_layout_t* layout,
    uintptr_t* value_out
) {
    while (node != NULL) {
        int order = reml_collection_key_order_with_layout(layout, key, node->key);
        if (order == 0) {
            if (value_out != NULL) {
                *value_out = node->value;
            }
            return true;
        }
        node = order < 0 ? node->left : node->right;
    }
    return false;
}

int64_t reml_map_tree_keys(const reml_map_node_t* node, uintptr_t* out) {
    if (node == NULL) {
        return 0;
    }
    int64_t count = reml_map_tree_keys(node->left, out);
    out[count++] = node->key;
    return count + reml_map_tree_keys(node->right, out + count);
}

bool reml_map_find(void* map_ptr, uintptr_t key, uintptr_t* value_out) {
    const reml_map_t* map = (const reml_map_t*)map_ptr;
    if (map == NULL) {
        return false;
    }
    const reml_collection_key_layout_t* layout = reml_collection_key_layout(map);
    const reml_map_node_t* node = map->root;
    while (node != NULL) {
        int order = reml_collection_key_order_with_layout(layout, key, node->key);
        if (order == 0) {
            if (value_out != NULL) {
                *value_out = node->value;
            }
            return true;
        }
        node = order < 0 ? node->left : node->right;
    }
    return false;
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
    reml_map_entries_append(node->left, tail);
    **tail = reml_map_entry_new(node->key, node->value);
    *tail = &(**tail)->next;
    reml_map_entries_append(node->right, tail);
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
    return map;
}

REML_WEAK void* Map_u002Einsert(void* map_ptr, uintptr_t key, uintptr_t value) {
    reml_map_t* source = (reml_map_t*)map_ptr;
    reml_map_t* result = (reml_map_t*)Map_u002Eempty_map();
    reml_collection_key_layout_inherit(result, source);
    const reml_collection_key_layout_t* layout = reml_collection_key_layout(source);
    result->root = reml_map_node_insert(source == NULL ? NULL : source->root, key, value, layout);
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
        if (removed_out != NULL) {
            *removed_out = (void*)removed_value;
        }
    } else {
        result->root = reml_map_node_retain(source->root);
    }
    return result;
}

REML_WEAK bool Map_u002Econtains_key(void* map_ptr, uintptr_t key) {
    return reml_map_find(map_ptr, key, NULL);
}

REML_WEAK void* Set_u002Eempty_set(void) {
    return reml_set_new();
}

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

REML_WEAK bool Set_u002Econtains(void* set_ptr, uintptr_t value) {
    return set_ptr != NULL && reml_set_contains(set_ptr, (void*)value) != 0;
}

REML_WEAK int64_t Set_u002Elen(void* set_ptr) {
    return set_ptr == NULL ? 0 : reml_set_len(set_ptr);
}

/*
 * Fallback for linking method dispatch in the standalone native archive.
 * When linked with the Rust runtime, the strong Rust implementation replaces this weak definition.
 */
#if !defined(REML_RUNTIME_RUST_EMBEDDED) || defined(__GNUC__) || defined(__clang__)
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

REML_WEAK void* reml_std_collections_set_empty_set(void) { return Set_u002Eempty_set(); }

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
REML_WEAK void* reml_std_collections_set_from_list(void* values) {
    return Set_u002Efrom_list(values);
}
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
