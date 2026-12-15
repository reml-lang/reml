#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>
#include <stdint.h>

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

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* empty = reml_std_collections_set_empty();
    assert(reml_std_collections_set_is_empty(empty));
    assert(reml_std_collections_set_len(empty) == 0);

    const int64_t input_values[] = {3, 1, 3, 2};
    void* input = int_list(input_values, 4);
    void* original = reml_std_collections_set_from_list(input);
    dec_ref(input);
    dec_ref(empty);
    assert(!reml_std_collections_set_is_empty(original));
    assert(reml_std_collections_set_len(original) == 3);
    void* original_list = reml_std_collections_set_to_list(original);
    const int64_t original_values[] = {1, 2, 3};
    assert_list_values(original_list, original_values, 3);
    dec_ref(original_list);

    void* four = reml_box_i64(4);
    void* inserted = reml_std_collections_set_insert(original, four);
    dec_ref(four);
    assert(reml_std_collections_set_len(original) == 3);
    assert(reml_std_collections_set_len(inserted) == 4);

    const int64_t right_values[] = {2, 4};
    void* right_input = int_list(right_values, 2);
    void* right = reml_std_collections_set_from_list(right_input);
    dec_ref(right_input);
    void* difference = reml_std_collections_set_difference(inserted, right);
    dec_ref(original);
    dec_ref(inserted);
    dec_ref(right);
    void* difference_list = reml_std_collections_set_to_list(difference);
    dec_ref(difference);
    const int64_t difference_values[] = {1, 3};
    assert_list_values(difference_list, difference_values, 2);
    dec_ref(difference_list);

    void* table = reml_table_new_checked_v2();
    reml_table_insert_checked_v2(table, reml_box_i64(1), reml_box_i64(10));
    reml_table_insert_checked_v2(table, reml_box_i64(1), reml_box_i64(20));
    void* removed = reml_table_remove_checked_v2(table, reml_box_i64(1));
    assert(removed != NULL && reml_unbox_i64(reml_option_payload(removed)) == 20);
    assert(reml_table_remove_checked_v2(table, reml_box_i64(1)) == NULL);
    dec_ref(removed);
    dec_ref(table);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
