#include "reml_runtime.h"
#include "reml/stdlib/v3/concurrency.h"

#include <assert.h>
#include <math.h>
#include <stdint.h>

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* memory_result = reml_std_concurrency_resource_memory_limit_mebibytes(2);
    assert(reml_is_ctor_Ok(memory_result));
    void* memory = reml_adt_payload(memory_result);
    void* limits =
        reml_std_concurrency_resource_resource_limit_set_new(memory, NULL);
    assert(limits != NULL);
    dec_ref(memory_result);

    void* retained_memory = reml_field_access(limits, "0");
    void* total_physical = reml_box_i64(8 * 1024 * 1024);
    void* resolved = reml_std_concurrency_resource_memory_limit_resolve(
        retained_memory, total_physical);
    dec_ref(total_physical);
    assert(reml_is_ctor_Ok(resolved));
    void* resolved_value = reml_adt_payload(resolved);
    assert(reml_field_access(resolved_value, "0") == retained_memory);
    assert(reml_unbox_i64(reml_field_access(resolved_value, "1")) ==
           2 * 1024 * 1024);
    assert(reml_field_access(resolved_value, "2") == NULL);
    dec_ref(resolved);

    void* relative = reml_std_concurrency_resource_memory_limit_relative(0.5);
    assert(reml_is_ctor_Ok(relative));
    void* relative_limit = reml_adt_payload(relative);
    void* relative_resolved =
        reml_std_concurrency_resource_memory_limit_resolve(relative_limit, NULL);
    assert(reml_is_ctor_Err(relative_resolved));
    dec_ref(relative_resolved);
    dec_ref(relative);

    void* resource_errors[3] = {
        reml_std_concurrency_resource_memory_limit_mebibytes(0),
        reml_std_concurrency_resource_memory_limit_relative(NAN),
        reml_std_concurrency_resource_memory_limit_resolve(NULL, NULL),
    };
    for (size_t index = 0; index < 3; ++index) {
        assert(reml_is_ctor_Err(resource_errors[index]));
        dec_ref(resource_errors[index]);
    }
    void* invalid_memory = reml_box_i64(1);
    assert(reml_std_concurrency_resource_resource_limit_set_new(
               invalid_memory, NULL) == NULL);
    dec_ref(invalid_memory);
    dec_ref(limits);

    void* values[3] = {reml_box_i64(10), reml_box_i64(20), reml_box_i64(30)};
    void* array = reml_array_from(3, values);
    for (size_t index = 0; index < 3; ++index) {
        dec_ref(values[index]);
    }
    void* stream = reml_std_concurrency_stream_from_iter(array);
    dec_ref(array);
    assert(stream != NULL);

    void* stopped = reml_std_concurrency_stream_request(stream, 0, 2);
    assert(reml_is_ctor_Ok(stopped));
    assert(!reml_std_concurrency_stream_stream_batch_completed(
        reml_adt_payload(stopped)));
    dec_ref(stopped);

    void* first = reml_std_concurrency_stream_request(stream, 2, 2);
    assert(reml_is_ctor_Ok(first));
    assert(!reml_std_concurrency_stream_stream_batch_completed(
        reml_adt_payload(first)));
    dec_ref(first);

    void* final = reml_std_concurrency_stream_request(stream, 2, 2);
    assert(reml_is_ctor_Ok(final));
    assert(reml_std_concurrency_stream_stream_batch_completed(
        reml_adt_payload(final)));
    dec_ref(final);

    void* invalid_capacity = reml_std_concurrency_stream_request(stream, 1, 0);
    assert(reml_is_ctor_Err(invalid_capacity));
    dec_ref(invalid_capacity);
    void* closed = reml_std_concurrency_stream_close(stream);
    assert(reml_is_ctor_Ok(closed));
    dec_ref(closed);
    void* closed_again = reml_std_concurrency_stream_close(stream);
    assert(reml_is_ctor_Err(closed_again));
    dec_ref(closed_again);
    void* after_close = reml_std_concurrency_stream_request(stream, 1, 1);
    assert(reml_is_ctor_Err(after_close));
    dec_ref(after_close);
    dec_ref(stream);

    assert(!reml_std_concurrency_stream_stream_batch_completed(NULL));

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
