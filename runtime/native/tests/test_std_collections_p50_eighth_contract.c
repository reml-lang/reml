#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>
#include <stdint.h>

static int sort_key_calls = 0;

static void* int_list(const int64_t* values, size_t len) {
    void* list = reml_std_collections_list_empty();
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

static void* int_pair(int64_t key_number, int64_t value_number) {
    void* key = reml_box_i64(key_number);
    void* value = reml_box_i64(value_number);
    void* fields[] = {key, value};
    void* pair = reml_tuple_from(2, fields);
    dec_ref(key);
    dec_ref(value);
    return pair;
}

static void* pair_list(const int64_t (*entries)[2], size_t len) {
    void* list = reml_std_collections_list_empty();
    for (size_t index = 0; index < len; index += 1) {
        void* pair = int_pair(entries[index][0], entries[index][1]);
        void* next = reml_std_collections_list_push_back(list, pair);
        dec_ref(list);
        dec_ref(pair);
        list = next;
    }
    return list;
}

static void* sort_key(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    sort_key_calls += 1;
    return reml_box_i64(reml_unbox_i64(argv[0]) % 10);
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    const int64_t input_values[] = {31, 12, 21, 14};
    void* input = int_list(input_values, 4);
    void* selector = reml_closure_new(NULL, (void*)sort_key);
    void* sorted = reml_std_collections_list_sort_by(input, selector);
    assert(sort_key_calls == 4);
    dec_ref(input);
    const int64_t sorted_values[] = {31, 21, 12, 14};
    assert_list_values(sorted, sorted_values, 4);

    const int64_t left_values[] = {1, 2, 3};
    const int64_t right_values[] = {10, 20};
    void* left = int_list(left_values, 3);
    void* right = int_list(right_values, 2);
    void* zipped = std_u002Ecollections_u002Elist_u002Ezip(left, right);
    reml_list_node_t* first = (reml_list_node_t*)zipped;
    reml_list_node_t* second = first->tail;
    assert(first != NULL && second != NULL && second->tail == NULL);
    assert(reml_unbox_i64(reml_tuple_get(first->head, 0)) == 1);
    assert(reml_unbox_i64(reml_tuple_get(first->head, 1)) == 10);
    assert(reml_unbox_i64(reml_tuple_get(second->head, 0)) == 2);
    assert(reml_unbox_i64(reml_tuple_get(second->head, 1)) == 20);

    void* empty = reml_std_collections_map_empty();
    void* key = reml_box_i64(7);
    void* value = reml_box_i64(70);
    void* inserted = reml_std_collections_map_insert(empty, key, value);
    void* equal_key = reml_box_i64(7);
    assert(reml_std_collections_map_contains_key(inserted, equal_key));
    void* retained = reml_std_collections_map_get(inserted, equal_key);
    dec_ref(inserted);
    assert(reml_unbox_i64(retained) == 70);

    const int64_t last_wins_entries[][2] = {{1, 10}, {1, 11}};
    void* last_wins_pairs = pair_list(last_wins_entries, 2);
    void* from_list = reml_std_collections_map_from_list(last_wins_pairs);
    void* one = reml_box_i64(1);
    void* last = reml_std_collections_map_get(from_list, one);
    assert(reml_unbox_i64(last) == 11);

    const int64_t unique_entries[][2] = {{2, 20}, {3, 30}};
    void* unique_pairs = pair_list(unique_entries, 2);
    void* result = reml_std_collections_map_from_pairs(unique_pairs);
    assert(reml_is_ctor_Ok(result));
    void* map = reml_adt_payload(result);
    inc_ref(map);
    dec_ref(unique_pairs);
    dec_ref(result);
    void* two = reml_box_i64(2);
    void* twenty = reml_std_collections_map_get(map, two);
    assert(reml_unbox_i64(twenty) == 20);

    const int64_t duplicate_entries[][2] = {{4, 40}, {4, 41}};
    void* duplicate_pairs = pair_list(duplicate_entries, 2);
    void* duplicate = reml_std_collections_map_from_pairs(duplicate_pairs);
    assert(reml_is_ctor_Err(duplicate));

    void* owners[] = {
        sorted, selector, left, right, zipped, empty, key, value, equal_key,
        retained, last_wins_pairs, from_list, one, last, map, two, twenty,
        duplicate_pairs, duplicate,
    };
    for (size_t index = 0; index < sizeof(owners) / sizeof(owners[0]); index += 1) {
        dec_ref(owners[index]);
    }

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
