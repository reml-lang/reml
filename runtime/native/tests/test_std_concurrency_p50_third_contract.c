#include "reml_runtime.h"
#include "reml/stdlib/v3/concurrency.h"

#include <assert.h>
#include <stdint.h>

static int once_calls = 0;

static void* initialize_once(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argv;
    assert(argc == 0);
    ++once_calls;
    return reml_box_i64(73);
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* source_endpoints = reml_std_concurrency_channel_bounded(3);
    void* source_sender = reml_tuple_get(source_endpoints, 0);
    void* source_receiver = reml_tuple_get(source_endpoints, 1);
    for (int64_t value = 11; value <= 13; value += 2) {
        void* boxed = reml_box_i64(value);
        void* sent = reml_std_concurrency_channel_try_send(source_sender, boxed);
        assert(reml_is_ctor_Ok(sent));
        dec_ref(sent);
        dec_ref(boxed);
    }
    reml_std_concurrency_channel_close(source_sender);

    void* stream = reml_std_concurrency_stream_from_receiver(source_receiver);
    void* first = reml_std_concurrency_stream_next(stream, NULL);
    assert(reml_is_ctor_Ok(first));
    assert(reml_unbox_i64(reml_adt_payload(first)) == 11);
    dec_ref(first);

    void* destination = reml_std_concurrency_channel_bounded(2);
    void* destination_sender = reml_tuple_get(destination, 0);
    void* destination_receiver = reml_tuple_get(destination, 1);
    void* piped = reml_std_concurrency_stream_pipe(stream, destination_sender, NULL);
    assert(reml_is_ctor_Ok(piped));
    dec_ref(piped);
    void* received = reml_std_concurrency_channel_try_receive(destination_receiver);
    assert(reml_is_ctor_Ok(received));
    void* item = reml_adt_payload(received);
    assert(reml_is_ctor_tag(item, 0)); /* Item */
    assert(reml_unbox_i64(reml_adt_payload(item)) == 13);
    dec_ref(received);
    dec_ref(stream);
    dec_ref(source_endpoints);
    dec_ref(destination);

    void* value = reml_box_i64(41);
    void* mutex = reml_std_concurrency_sync_mutex(value);
    dec_ref(value);
    void* guard = reml_std_concurrency_sync_lock(mutex, NULL);
    assert(reml_is_ctor_Ok(guard));
    void* contended = reml_std_concurrency_sync_try_lock(mutex);
    assert(reml_is_ctor_Ok(contended));
    assert(reml_adt_payload(contended) == NULL);
    dec_ref(contended);
    dec_ref(guard);
    void* reacquired = reml_std_concurrency_sync_lock(mutex, NULL);
    assert(reml_is_ctor_Ok(reacquired));
    dec_ref(reacquired);
    void* invalid_deadline = reml_box_i64(0);
    void* rejected_deadline = reml_std_concurrency_sync_lock(mutex, invalid_deadline);
    assert(reml_is_ctor_Err(rejected_deadline));
    dec_ref(rejected_deadline);
    dec_ref(invalid_deadline);
    dec_ref(mutex);

    void* barrier = reml_std_concurrency_sync_barrier(2);
    assert(barrier != NULL);
    assert(reml_std_concurrency_sync_barrier(0) == NULL);
    dec_ref(barrier);

    void* init = reml_closure_new(NULL, (void*)initialize_once);
    void* once = reml_std_concurrency_sync_once(init);
    assert(once != NULL);
    assert(once_calls == 1);
    dec_ref(once);
    dec_ref(init);

    void* invalid_acquire = reml_std_concurrency_sync_acquire(NULL, 1, NULL);
    assert(reml_is_ctor_Err(invalid_acquire));
    dec_ref(invalid_acquire);
    void* invalid_read = reml_std_concurrency_sync_read(NULL, NULL);
    assert(reml_is_ctor_Err(invalid_read));
    dec_ref(invalid_read);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
