#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>
#include <stdint.h>

static int predicate_calls = 0;
static int fold_calls = 0;
static int64_t visited_digits = 0;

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

static void* is_even(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    predicate_calls += 1;
    return reml_box_bool((uint8_t)(reml_unbox_i64(argv[0]) % 2 == 0));
}

static void* add(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 2);
    fold_calls += 1;
    return reml_box_i64(reml_unbox_i64(argv[0]) + reml_unbox_i64(argv[1]));
}

static void* visit(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    visited_digits = visited_digits * 10 + reml_unbox_i64(argv[0]);
    return NULL;
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* empty = reml_std_collections_list_empty();
    assert(std_u002Ecollections_u002Elist_u002Eis_empty(empty));
    assert(List_u002Ehead(empty) == NULL);
    dec_ref(empty);

    const int64_t values[] = {1, 2, 3, 4};
    void* input = int_list(values, 4);
    assert(!std_u002Ecollections_u002Elist_u002Eis_empty(input));

    void* predicate = reml_closure_new(NULL, (void*)is_even);
    predicate_calls = 0;
    void* filtered = std_u002Ecollections_u002Elist_u002Efilter(input, predicate);
    assert(predicate_calls == 4);
    const int64_t filtered_values[] = {2, 4};
    assert_list_values(filtered, filtered_values, 2);

    predicate_calls = 0;
    void* index = reml_std_collections_list_find_index(input, predicate);
    assert(reml_unbox_i64(index) == 1);
    assert(predicate_calls == 2);
    assert(reml_std_collections_list_find_index(NULL, predicate) == NULL);

    void* fold = reml_closure_new(NULL, (void*)add);
    void* init = reml_box_i64(10);
    fold_calls = 0;
    void* sum = reml_std_collections_list_fold(input, init, fold);
    assert(reml_unbox_i64(sum) == 20);
    assert(fold_calls == 4);
    void* retained_init = reml_std_collections_list_fold(NULL, init, fold);
    dec_ref(input);
    assert(reml_unbox_i64(retained_init) == 10);

    void* visitor = reml_closure_new(NULL, (void*)visit);
    assert(reml_std_collections_list_for_each(filtered, visitor) == NULL);
    assert(visited_digits == 24);

    void* second = reml_std_collections_list_get(filtered, 1);
    void* head = List_u002Ehead(filtered);
    assert(reml_std_collections_list_get(filtered, -1) == NULL);
    assert(reml_std_collections_list_get(filtered, 2) == NULL);
    dec_ref(filtered);
    assert(reml_unbox_i64(second) == 4);
    assert(reml_unbox_i64(head) == 2);

    dec_ref(head);
    dec_ref(second);
    dec_ref(visitor);
    dec_ref(retained_init);
    dec_ref(sum);
    dec_ref(init);
    dec_ref(fold);
    dec_ref(index);
    dec_ref(predicate);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
