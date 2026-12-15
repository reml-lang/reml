#include "reml_runtime.h"
#include "reml/stdlib/v3/concurrency.h"

#include <assert.h>
#include <stdint.h>

extern int64_t List_u002Elength(void* list);
extern void* List_u002Ehead(void* list);

static void* finite_stream(int64_t a, int64_t b, int64_t c) {
    void* values[3] = {reml_box_i64(a), reml_box_i64(b), reml_box_i64(c)};
    void* array = reml_array_from(3, values);
    for (size_t index = 0; index < 3; ++index) {
        dec_ref(values[index]);
    }
    void* stream = reml_std_concurrency_stream_from_iter(array);
    dec_ref(array);
    return stream;
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* stream = finite_stream(10, 20, 30);
    assert(stream != NULL);
    void* drop_oldest = reml_adt_new(1, NULL);
    void* plan_fields[4] = {NULL, drop_oldest, NULL, NULL};
    void* plan = reml_record_from(4, plan_fields);
    dec_ref(drop_oldest);
    void* planned = reml_std_concurrency_stream_with_plan(stream, plan);
    dec_ref(plan);
    assert(planned == stream);

    void* result = reml_std_concurrency_stream_request(planned, 2, 2);
    assert(reml_is_ctor_Ok(result));
    void* batch = reml_adt_payload(result);
    assert(reml_std_concurrency_stream_stream_batch_dropped(batch) == 1);
    assert(reml_std_concurrency_stream_stream_batch_pending(batch) == 0);
    assert(reml_std_concurrency_stream_stream_batch_max_buffered(batch) == 2);
    void* items = reml_std_concurrency_stream_stream_batch_items(batch);
    assert(items != NULL);
    assert(List_u002Elength(items) == 2);
    void* head = List_u002Ehead(items);
    assert(reml_unbox_i64(head) == 20);
    dec_ref(head);
    dec_ref(result);
    assert(List_u002Elength(items) == 2);
    dec_ref(items);
    dec_ref(planned);
    dec_ref(stream);

    void* limited_stream = finite_stream(1, 2, 3);
    void* memory_result = reml_std_concurrency_resource_memory_limit_hard(1);
    assert(reml_is_ctor_Ok(memory_result));
    void* limits = reml_std_concurrency_resource_resource_limit_set_new(
        reml_adt_payload(memory_result), NULL);
    dec_ref(memory_result);
    assert(limits != NULL);
    void* bounded = reml_std_concurrency_stream_with_resource_limits(
        limited_stream, limits);
    dec_ref(limits);
    assert(bounded == limited_stream);
    void* exceeded = reml_std_concurrency_stream_request(bounded, 1, 1);
    assert(reml_is_ctor_Err(exceeded));
    dec_ref(exceeded);
    dec_ref(bounded);
    dec_ref(limited_stream);

    assert(reml_std_concurrency_stream_stream_batch_items(NULL) == NULL);
    assert(reml_std_concurrency_stream_stream_batch_dropped(NULL) == -1);
    assert(reml_std_concurrency_stream_stream_batch_pending(NULL) == -1);
    assert(reml_std_concurrency_stream_stream_batch_max_buffered(NULL) == -1);
    assert(reml_std_concurrency_stream_with_plan(NULL, NULL) == NULL);
    assert(reml_std_concurrency_stream_with_resource_limits(NULL, NULL) == NULL);
    assert(reml_std_concurrency_task_future_map(NULL, NULL) == NULL);
    void* invalid_join = reml_std_concurrency_task_join_task(NULL);
    assert(reml_is_ctor_Err(invalid_join));
    dec_ref(invalid_join);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
