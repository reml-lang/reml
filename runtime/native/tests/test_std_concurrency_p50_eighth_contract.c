#include "reml_runtime.h"
#include "reml/stdlib/v3/concurrency.h"

#include <assert.h>
#include <stdint.h>

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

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
