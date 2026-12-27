#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>
#include <stdint.h>

static int resolver_calls = 0;

static void* merge_resolver(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 2);
    resolver_calls += 1;
    return reml_box_i64(reml_unbox_i64(argv[0]) + reml_unbox_i64(argv[1]));
}

static void* int_list(const int64_t* values, size_t len) {
    void* list = NULL;
    for (size_t index = 0; index < len; index += 1) {
        void* value = reml_box_i64(values[index]);
        void* next = reml_std_collections_list_push_back(list, value);
        dec_ref(list);
        dec_ref(value);
        list = next;
    }
    return list;
}

static void assert_list_values(void* list, const int64_t* expected, size_t len) {
    reml_list_node_t* node = (reml_list_node_t*)list;
    for (size_t index = 0; index < len; index += 1) {
        assert(node != NULL);
        assert(reml_unbox_i64(node->head) == expected[index]);
        node = node->tail;
    }
    assert(node == NULL);
}

static void assert_iter_values(void* iter, const int64_t* expected, size_t len) {
    void* result = reml_std_collections_iter_collect_list(iter);
    assert(reml_is_ctor_Ok(result));
    reml_record_t* outcome = (reml_record_t*)reml_adt_payload(result);
    assert(outcome->field_count == 2);
    assert_list_values(outcome->values[0], expected, len);
    dec_ref(result);
}

static void assert_bounds_kind(void* result, int32_t expected_tag) {
    assert(reml_is_ctor_Err(result));
    reml_record_t* error = (reml_record_t*)reml_adt_payload(result);
    assert(error->field_count == 4);
    assert(reml_is_ctor_tag(error->values[0], expected_tag));
}

static void* int_range(int64_t start, int64_t end) {
    void* start_value = reml_box_i64(start);
    void* end_value = reml_box_i64(end);
    void* fields[2] = {start_value, end_value};
    void* range = reml_tuple_from(2, fields);
    dec_ref(start_value);
    dec_ref(end_value);
    return range;
}

static void* int_map(const int64_t entries[][2], size_t len) {
    void* map = reml_std_collections_map_empty();
    for (size_t index = 0; index < len; index += 1) {
        void* key = reml_box_i64(entries[index][0]);
        void* value = reml_box_i64(entries[index][1]);
        void* next = reml_std_collections_map_insert(map, key, value);
        dec_ref(map);
        dec_ref(key);
        dec_ref(value);
        map = next;
    }
    return map;
}

/* The stored length must agree with the entries through node splits, merges and replacements. */
static void check_map_len(void) {
    void* map = reml_std_collections_map_empty();
    assert(reml_std_collections_map_len(NULL) == 0);
    for (int64_t step = 0; step < 1200; step += 1) {
        void* key = reml_box_i64((step * 7919) % 401);
        void* next = step % 3 == 2 ? reml_map_remove(map, (uintptr_t)key, NULL)
                                   : reml_std_collections_map_insert(map, key, key);
        dec_ref(map);
        dec_ref(key);
        map = next;
        int64_t entries = 0;
        for (reml_map_entry_t* entry = reml_map_entries(map); entry != NULL; entry = entry->next) {
            entries += 1;
        }
        assert(reml_std_collections_map_len(map) == entries);
    }
    assert(reml_std_collections_map_len(map) > 100);
    for (int64_t key_value = 0; key_value < 401; key_value += 1) {
        void* key = reml_box_i64(key_value);
        void* next = reml_map_remove(map, (uintptr_t)key, NULL);
        dec_ref(map);
        dec_ref(key);
        map = next;
    }
    assert(reml_std_collections_map_len(map) == 0);
    dec_ref(map);
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif
    check_map_len();
    const int64_t source_values[] = {10, 20, 30};
    void* list = int_list(source_values, 3);
    assert(reml_std_collections_list_len(list) == 3);

    void* removed = reml_std_collections_list_remove(list, 1);
    assert(reml_is_ctor_Ok(removed));
    void* removed_pair = reml_adt_payload(removed);

    void* range = int_range(0, 2);
    void* slice = reml_std_collections_list_slice(list, range);
    dec_ref(range);
    assert(reml_is_ctor_Ok(slice));

    void* list_iter = reml_std_collections_list_to_iter(list);
    dec_ref(list);

    assert(reml_unbox_i64(reml_tuple_get(removed_pair, 0)) == 20);
    const int64_t remainder_values[] = {10, 30};
    assert_list_values(reml_tuple_get(removed_pair, 1), remainder_values, 2);
    const int64_t sliced_values[] = {10, 20};
    assert_list_values(reml_adt_payload(slice), sliced_values, 2);
    assert_iter_values(list_iter, source_values, 3);
    dec_ref(removed);
    dec_ref(slice);
    dec_ref(list_iter);

    list = int_list(source_values, 3);
    void* invalid = reml_std_collections_list_remove(list, -1);
    assert_bounds_kind(invalid, 0);
    dec_ref(invalid);
    invalid = reml_std_collections_list_remove(list, 3);
    assert_bounds_kind(invalid, 1);
    dec_ref(invalid);
    range = int_range(2, 1);
    invalid = reml_std_collections_list_slice(list, range);
    assert_bounds_kind(invalid, 2);
    dec_ref(invalid);
    dec_ref(range);
    range = int_range(-1, 2);
    invalid = reml_std_collections_list_slice(list, range);
    assert_bounds_kind(invalid, 2);
    dec_ref(invalid);
    dec_ref(range);
    dec_ref(list);

    const int64_t base_entries[][2] = {{2, 20}, {1, 10}};
    const int64_t delta_entries[][2] = {{3, 30}, {2, 5}};
    void* projection_source = int_map(base_entries, 2);
    void* keys = reml_std_collections_map_keys(projection_source);
    void* values = reml_std_collections_map_values(projection_source);
    dec_ref(projection_source);
    const int64_t base_keys[] = {1, 2};
    const int64_t base_values[] = {10, 20};
    assert_iter_values(keys, base_keys, 2);
    assert_iter_values(values, base_values, 2);
    dec_ref(keys);
    dec_ref(values);

    void* base = int_map(base_entries, 2);
    void* delta = int_map(delta_entries, 2);
    void* resolver = reml_closure_new(NULL, (void*)merge_resolver);
    resolver_calls = 0;
    void* merged = reml_std_collections_map_merge(base, delta, resolver);
    assert(merged != NULL);
    assert(resolver_calls == 1);
    dec_ref(resolver);

    values = reml_std_collections_map_values(base);
    assert_iter_values(values, base_values, 2);
    dec_ref(values);
    dec_ref(base);
    dec_ref(delta);

    values = reml_std_collections_map_values(merged);
    const int64_t merged_values[] = {10, 25, 30};
    assert_iter_values(values, merged_values, 3);
    dec_ref(values);

    void* key = reml_box_i64(2);
    void* removed_map = reml_std_collections_map_remove(merged, key);
    dec_ref(key);
    dec_ref(merged);
    assert(reml_unbox_i64(reml_tuple_get(removed_map, 0)) == 25);
    void* remainder = reml_tuple_get(removed_map, 1);
    values = reml_std_collections_map_values(remainder);
    const int64_t map_remainder_values[] = {10, 30};
    assert_iter_values(values, map_remainder_values, 2);
    dec_ref(values);
    dec_ref(removed_map);

    void* missing_source = int_map(base_entries, 2);
    key = reml_box_i64(99);
    removed_map = reml_std_collections_map_remove(missing_source, key);
    dec_ref(key);
    dec_ref(missing_source);
    assert(reml_tuple_get(removed_map, 0) == NULL);
    remainder = reml_tuple_get(removed_map, 1);
    values = reml_std_collections_map_values(remainder);
    assert_iter_values(values, base_values, 2);
    dec_ref(values);
    dec_ref(removed_map);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
