#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>
#include <stdint.h>

void* Generator_u002Efrom_fn(void* closure);

static int filter_calls = 0;
static int flat_map_calls = 0;
static int fold_calls = 0;

static uint32_t refcount_of(void* value) {
    assert(value != NULL);
    return REML_GET_HEADER(value)->refcount;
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

static void* positive_filter(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    filter_calls += 1;
    return reml_box_bool(reml_unbox_i64(argv[0]) > 0);
}

static void* duplicate_with_offset(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    flat_map_calls += 1;
    int64_t value = reml_unbox_i64(argv[0]);
    const int64_t values[] = {value, value + 10};
    void* list = int_list(values, 2);
    void* iter = reml_std_collections_list_to_iter(list);
    dec_ref(list);
    return iter;
}

static void* add_fold(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 2);
    fold_calls += 1;
    return reml_box_i64(reml_unbox_i64(argv[0]) + reml_unbox_i64(argv[1]));
}

static void* empty_generator_step(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argc;
    (void)argv;
    return NULL;
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    const int64_t source_values[] = {-1, 2, 3};
    void* list = int_list(source_values, 3);
    void* source = reml_std_collections_list_to_iter(list);
    void* dropped = reml_std_collections_iter_drop(source, -3);
    dec_ref(source);
    dec_ref(list);
    assert_iter_values(dropped, source_values, 3);
    dec_ref(dropped);

    list = int_list(source_values, 3);
    source = reml_std_collections_list_to_iter(list);
    void* filter = reml_closure_new(NULL, (void*)positive_filter);
    filter_calls = 0;
    void* filtered = reml_std_collections_iter_filter(source, filter);
    assert(filter_calls == 3);
    dec_ref(filter);
    dec_ref(source);
    dec_ref(list);
    const int64_t filtered_values[] = {2, 3};
    assert_iter_values(filtered, filtered_values, 2);
    dec_ref(filtered);

    const int64_t flat_source_values[] = {1, 2};
    list = int_list(flat_source_values, 2);
    source = reml_std_collections_list_to_iter(list);
    void* flat_map = reml_closure_new(NULL, (void*)duplicate_with_offset);
    flat_map_calls = 0;
    void* flattened = reml_std_collections_iter_flat_map(source, flat_map);
    assert(flat_map_calls == 2);
    dec_ref(flat_map);
    dec_ref(source);
    dec_ref(list);
    const int64_t flattened_values[] = {1, 11, 2, 12};
    assert_iter_values(flattened, flattened_values, 4);
    dec_ref(flattened);

    const int64_t fold_source_values[] = {4, 5, 6};
    list = int_list(fold_source_values, 3);
    source = reml_std_collections_list_to_iter(list);
    void* fold = reml_closure_new(NULL, (void*)add_fold);
    fold_calls = 0;
    assert(reml_std_collections_iter_fold(source, 0, REML_TAG_INT, fold) == 15);
    assert(fold_calls == 3);
    dec_ref(source);
    dec_ref(list);

    void* generator_closure = reml_closure_new(NULL, (void*)empty_generator_step);
    void* generator = Generator_u002Efrom_fn(generator_closure);
    assert(refcount_of(generator_closure) == 2);
    void* generated = reml_std_collections_iter_from_generator(generator);
    assert(generated != NULL);
    assert(refcount_of(generator) == 2);
    dec_ref(generator);
    assert(refcount_of(generator_closure) == 2);
    assert(reml_std_collections_iter_fold(generated, 7, REML_TAG_INT, fold) == 7);
    dec_ref(generated);
    assert(refcount_of(generator_closure) == 1);
    dec_ref(generator_closure);
    dec_ref(fold);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
