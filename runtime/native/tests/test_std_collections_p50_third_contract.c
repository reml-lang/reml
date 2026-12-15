#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>
#include <stdint.h>

static void* int_set(const int64_t* values, size_t len) {
    void* set = reml_std_collections_set_empty_set();
    for (size_t index = 0; index < len; index += 1) {
        void* value = reml_box_i64(values[index]);
        void* next = reml_std_collections_set_insert(set, value);
        dec_ref(set);
        dec_ref(value);
        set = next;
    }
    return set;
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

static void assert_set_values(void* set, const int64_t* expected, size_t len) {
    void* list = reml_std_collections_set_to_list(set);
    assert_list_values(list, expected, len);
    dec_ref(list);
}

static void assert_collect_error_kind(void* result, int32_t expected_tag) {
    assert(reml_is_ctor_Err(result));
    reml_record_t* error = (reml_record_t*)reml_adt_payload(result);
    assert(error->field_count == 6);
    assert(reml_is_ctor_tag(error->values[0], expected_tag));
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    const int64_t left_values[] = {3, 1, 2};
    const int64_t right_values[] = {4, 2, 3};
    void* left = int_set(left_values, 3);
    void* right = int_set(right_values, 3);
    void* intersection = reml_std_collections_set_intersection(left, right);
    void* union_set = reml_std_collections_set_union(left, right);
    dec_ref(left);
    dec_ref(right);

    const int64_t intersection_expected[] = {2, 3};
    const int64_t union_expected[] = {1, 2, 3, 4};
    assert_set_values(intersection, intersection_expected, 2);
    assert_set_values(union_set, union_expected, 4);
    dec_ref(intersection);
    dec_ref(union_set);

    void* reserved = reml_buffer_with_capacity_checked_v1(8);
    assert(reml_is_ctor_Ok(reserved));
    void* buffer = reml_adt_payload(reserved);
    assert(reml_buffer_len_checked_v1(buffer) == 0);

    reml_buffer_push_checked_v1(buffer, reml_box_i64(42));
    assert(reml_buffer_len_checked_v1(buffer) == 1);

    void* popped = reml_buffer_pop_checked_v1(buffer);
    assert(reml_buffer_len_checked_v1(buffer) == 0);
    assert(reml_buffer_pop_checked_v1(buffer) == NULL);
    dec_ref(reserved);
    assert(popped != NULL);
    assert(reml_unbox_i64(reml_option_payload(popped)) == 42);
    dec_ref(popped);

    void* rejected = reml_buffer_with_capacity_checked_v1(-1);
    assert_collect_error_kind(rejected, 1);
    dec_ref(rejected);
    rejected = reml_buffer_with_capacity_checked_v1(INT64_MAX);
    assert_collect_error_kind(rejected, 1);
    dec_ref(rejected);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
