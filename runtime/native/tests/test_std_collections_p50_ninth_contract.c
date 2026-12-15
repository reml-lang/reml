#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>
#include <stdint.h>

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* empty = reml_std_collections_map_empty();
    void* key_two = reml_box_i64(2);
    void* value_twenty = reml_box_i64(20);
    void* map_two = reml_std_collections_map_insert(empty, key_two, value_twenty);
    void* key_one = reml_box_i64(1);
    void* value_ten = reml_box_i64(10);
    void* map = reml_std_collections_map_insert(map_two, key_one, value_ten);
    dec_ref(empty);
    dec_ref(map_two);
    dec_ref(key_two);
    dec_ref(value_twenty);
    dec_ref(key_one);
    dec_ref(value_ten);

    void* pairs = reml_std_collections_map_to_list(map);
    dec_ref(map);
    reml_list_node_t* first_pair_node = (reml_list_node_t*)pairs;
    reml_list_node_t* second_pair_node = first_pair_node->tail;
    assert(first_pair_node != NULL && second_pair_node != NULL);
    assert(second_pair_node->tail == NULL);
    assert(reml_unbox_i64(reml_tuple_get(first_pair_node->head, 0)) == 1);
    assert(reml_unbox_i64(reml_tuple_get(first_pair_node->head, 1)) == 10);
    assert(reml_unbox_i64(reml_tuple_get(second_pair_node->head, 0)) == 2);
    assert(reml_unbox_i64(reml_tuple_get(second_pair_node->head, 1)) == 20);
    dec_ref(pairs);

    void* set_empty = reml_std_collections_set_empty_set();
    void* seven = reml_box_i64(7);
    void* set = reml_std_collections_set_insert(set_empty, seven);
    dec_ref(set_empty);
    dec_ref(seven);
    void* equal_seven = reml_box_i64(7);
    assert(reml_std_collections_set_contains(set, equal_seven));
    dec_ref(equal_seven);
    dec_ref(set);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
