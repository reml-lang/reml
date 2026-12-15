#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>
#include <stdint.h>

static int map_calls = 0;
static int any_calls = 0;
static int try_fold_calls = 0;
static int try_collect_push_calls = 0;
static int try_collect_fail_at = -1;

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

static void* add_ten(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    map_calls += 1;
    return reml_box_i64(reml_unbox_i64(argv[0]) + 10);
}

static void* equals_two(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    any_calls += 1;
    return reml_box_bool(reml_unbox_i64(argv[0]) == 2);
}

static void* checked_add(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 2);
    try_fold_calls += 1;
    int64_t value = reml_unbox_i64(argv[1]);
    if (value == 3) {
        return reml_result_err_payload(reml_box_string((reml_string_t){
            .data = "stop",
            .length = 4,
        }));
    }
    return reml_result_ok_payload(
        reml_box_i64(reml_unbox_i64(argv[0]) + value));
}

static void* collector_push(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argv;
    assert(argc == 2);
    int call = try_collect_push_calls++;
    if (call == try_collect_fail_at) {
        return reml_result_err_payload(reml_box_string((reml_string_t){
            .data = "collector",
            .length = 9,
        }));
    }
    return reml_result_ok_payload(NULL);
}

static void* collector_finish(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argv;
    assert(argc == 1);
    void* value = reml_box_i64(try_collect_push_calls);
    void* fields[] = {value, NULL};
    void* outcome = reml_record_from(2, fields);
    dec_ref(value);
    return outcome;
}

static void* result_list(const int64_t* values, size_t len, int error_index) {
    void* list = NULL;
    for (size_t index = 0; index < len; index += 1) {
        void* result;
        if ((int)index == error_index) {
            result = reml_result_err_payload(reml_box_string((reml_string_t){
                .data = "item",
                .length = 4,
            }));
        } else {
            result = reml_result_ok_payload(reml_box_i64(values[index]));
        }
        void* next = reml_std_collections_list_push_back(list, result);
        dec_ref(list);
        dec_ref(result);
        list = next;
    }
    return list;
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    const int64_t values[] = {1, 2, 3};
    void* list = int_list(values, 3);
    void* iter = reml_std_collections_list_to_iter(list);
    void* map = reml_closure_new(NULL, (void*)add_ten);
    map_calls = 0;
    void* mapped = reml_std_collections_iter_map(iter, map);
    dec_ref(iter);
    dec_ref(list);
    const int64_t mapped_values[] = {11, 12, 13};
    assert_iter_values(mapped, mapped_values, 3);
    assert(map_calls == 3);
    dec_ref(mapped);
    dec_ref(map);

    list = int_list(values, 3);
    iter = reml_std_collections_list_to_iter(list);
    void* taken = reml_std_collections_iter_take(iter, -1);
    dec_ref(iter);
    dec_ref(list);
    assert_iter_values(taken, NULL, 0);
    dec_ref(taken);

    const int64_t right_values[] = {10, 20};
    void* left = int_list(values, 3);
    void* right = int_list(right_values, 2);
    void* left_iter = reml_std_collections_list_to_iter(left);
    void* right_iter = reml_std_collections_list_to_iter(right);
    void* zipped = reml_std_collections_iter_zip(left_iter, right_iter);
    dec_ref(left_iter);
    dec_ref(right_iter);
    dec_ref(left);
    dec_ref(right);
    void* zipped_result = reml_std_collections_iter_collect_list(zipped);
    assert(reml_is_ctor_Ok(zipped_result));
    reml_record_t* zipped_outcome = (reml_record_t*)reml_adt_payload(zipped_result);
    reml_list_node_t* zipped_node = (reml_list_node_t*)zipped_outcome->values[0];
    assert(reml_unbox_i64(reml_tuple_get(zipped_node->head, 0)) == 1);
    assert(reml_unbox_i64(reml_tuple_get(zipped_node->head, 1)) == 10);
    zipped_node = zipped_node->tail;
    assert(reml_unbox_i64(reml_tuple_get(zipped_node->head, 0)) == 2);
    assert(reml_unbox_i64(reml_tuple_get(zipped_node->head, 1)) == 20);
    assert(zipped_node->tail == NULL);
    dec_ref(zipped_result);
    dec_ref(zipped);

    list = int_list(values, 3);
    void* predicate = reml_closure_new(NULL, (void*)equals_two);
    any_calls = 0;
    assert(reml_std_collections_list_any(list, predicate));
    assert(any_calls == 2);
    void* needle = reml_box_i64(3);
    void* missing = reml_box_i64(9);
    assert(reml_std_collections_list_contains(list, needle));
    assert(!reml_std_collections_list_contains(list, missing));
    dec_ref(needle);
    dec_ref(missing);
    dec_ref(predicate);
    dec_ref(list);

    left = int_list(values, 2);
    right = int_list(right_values, 2);
    void* appended = reml_std_collections_list_append(left, right);
    dec_ref(left);
    dec_ref(right);
    const int64_t appended_values[] = {1, 2, 10, 20};
    assert_list_values(appended, appended_values, 4);
    dec_ref(appended);

    list = int_list(values, 3);
    iter = reml_std_collections_list_to_iter(list);
    void* fold = reml_closure_new(NULL, (void*)checked_add);
    void* init = reml_box_i64(10);
    try_fold_calls = 0;
    void* folded = reml_std_collections_iter_try_fold(iter, init, fold);
    dec_ref(init);
    assert(reml_is_ctor_Err(folded));
    assert(try_fold_calls == 3);
    dec_ref(folded);
    dec_ref(fold);
    dec_ref(iter);
    dec_ref(list);

    const int64_t collect_values[] = {1, 2, 3};
    void* push = reml_closure_new(NULL, (void*)collector_push);
    void* finish = reml_closure_new(NULL, (void*)collector_finish);
    list = result_list(collect_values, 3, -1);
    iter = reml_std_collections_list_to_iter(list);
    try_collect_push_calls = 0;
    try_collect_fail_at = -1;
    void* collected = reml_std_collections_iter_try_collect_callbacks(
        iter, reml_box_i64(0), push, finish);
    assert(reml_is_ctor_Ok(collected));
    assert(reml_unbox_i64(reml_adt_payload(collected)) == 3);
    assert(try_collect_push_calls == 3);
    dec_ref(collected);
    dec_ref(iter);
    dec_ref(list);

    list = result_list(collect_values, 3, 1);
    iter = reml_std_collections_list_to_iter(list);
    try_collect_push_calls = 0;
    void* item_failure = reml_std_collections_iter_try_collect_callbacks(
        iter, reml_box_i64(0), push, finish);
    assert(reml_is_ctor_Err(item_failure));
    assert(reml_is_ctor_tag(reml_adt_payload(item_failure), 0));
    assert(try_collect_push_calls == 1);
    dec_ref(item_failure);
    dec_ref(iter);
    dec_ref(list);

    list = result_list(collect_values, 3, -1);
    iter = reml_std_collections_list_to_iter(list);
    try_collect_push_calls = 0;
    try_collect_fail_at = 1;
    void* collector_failure = reml_std_collections_iter_try_collect_callbacks(
        iter, reml_box_i64(0), push, finish);
    assert(reml_is_ctor_Err(collector_failure));
    assert(reml_is_ctor_tag(reml_adt_payload(collector_failure), 1));
    assert(try_collect_push_calls == 2);
    dec_ref(collector_failure);
    dec_ref(iter);
    dec_ref(list);
    dec_ref(push);
    dec_ref(finish);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
