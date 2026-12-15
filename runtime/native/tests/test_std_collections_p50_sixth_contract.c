#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>
#include <stdint.h>

static int map_calls = 0;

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

static void* times_ten(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    map_calls += 1;
    return reml_box_i64(reml_unbox_i64(argv[0]) * 10);
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    const int64_t values[] = {1, 2, 3};
    void* input = int_list(values, 3);
    void* closure = reml_closure_new(NULL, (void*)times_ten);
    void* mapped = reml_std_collections_list_map(input, closure);
    dec_ref(input);
    assert(map_calls == 3);
    const int64_t mapped_values[] = {10, 20, 30};
    assert_list_values(mapped, mapped_values, 3);

    void* popped_back = reml_std_collections_list_pop_back(mapped);
    dec_ref(mapped);
    const int64_t prefix_values[] = {10, 20};
    assert_list_values(reml_tuple_get(popped_back, 0), prefix_values, 2);
    assert(reml_unbox_i64(reml_tuple_get(popped_back, 1)) == 30);
    assert(reml_std_collections_list_pop_back(NULL) == NULL);
    dec_ref(popped_back);
    dec_ref(closure);

    input = int_list(values, 3);
    void* popped_front = std_u002Ecollections_u002Elist_u002Epop_front(input);
    dec_ref(input);
    assert(reml_unbox_i64(reml_tuple_get(popped_front, 0)) == 1);
    const int64_t tail_values[] = {2, 3};
    assert_list_values(reml_tuple_get(popped_front, 1), tail_values, 2);
    dec_ref(popped_front);

    void* nine = reml_box_i64(9);
    void* singleton = reml_std_collections_list_singleton(nine);
    dec_ref(nine);
    const int64_t singleton_values[] = {9};
    assert_list_values(singleton, singleton_values, 1);

    void* zero = reml_box_i64(0);
    void* pushed_front = reml_std_collections_list_push_front(singleton, zero);
    dec_ref(zero);
    const int64_t front_values[] = {0, 9};
    assert_list_values(pushed_front, front_values, 2);

    void* ten = reml_box_i64(10);
    void* pushed_back = reml_std_collections_list_push_back(singleton, ten);
    dec_ref(ten);
    const int64_t back_values[] = {9, 10};
    assert_list_values(pushed_back, back_values, 2);
    assert_list_values(singleton, singleton_values, 1);

    void* reversed = std_u002Ecollections_u002Elist_u002Ereverse(pushed_back);
    const int64_t reversed_values[] = {10, 9};
    assert_list_values(reversed, reversed_values, 2);

    void* range = List_u002Erange(-1, 2);
    const int64_t range_values[] = {-1, 0, 1};
    assert_list_values(range, range_values, 3);
    assert(List_u002Erange(2, 2) == NULL);

    dec_ref(range);
    dec_ref(reversed);
    dec_ref(pushed_back);
    dec_ref(pushed_front);
    dec_ref(singleton);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
