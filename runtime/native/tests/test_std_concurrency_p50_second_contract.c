#include "reml_runtime.h"
#include "reml/stdlib/v3/concurrency.h"

#include <assert.h>
#include <stdint.h>

static void* keep_odd(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    return reml_box_bool((uint8_t)(reml_unbox_i64(argv[0]) % 2 != 0));
}

static void* times_ten(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    return reml_box_i64(reml_unbox_i64(argv[0]) * 10);
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* endpoints = reml_std_concurrency_channel_bounded(4);
    void* sender = reml_tuple_get(endpoints, 0);
    void* receiver = reml_tuple_get(endpoints, 1);

    void* empty = reml_std_concurrency_channel_try_receive(receiver);
    assert(reml_is_ctor_Ok(empty));
    assert(reml_is_ctor_tag(reml_adt_payload(empty), 1)); /* Pending */
    dec_ref(empty);

    for (int64_t value = 1; value <= 3; ++value) {
        void* boxed = reml_box_i64(value);
        void* sent = reml_std_concurrency_channel_try_send(sender, boxed);
        assert(reml_is_ctor_Ok(sent));
        dec_ref(sent);
        dec_ref(boxed);
    }
    reml_std_concurrency_channel_close(sender);

    void* stream = reml_std_concurrency_stream_from_receiver(receiver);
    void* predicate = reml_closure_new(NULL, (void*)keep_odd);
    void* filtered = reml_std_concurrency_stream_filter(stream, predicate);
    void* transform = reml_closure_new(NULL, (void*)times_ten);
    void* mapped = reml_std_concurrency_stream_map(filtered, transform);
    void* preserve = reml_adt_new(0, NULL);
    void* buffered = reml_std_concurrency_stream_buffer(mapped, 2, preserve);
    assert(buffered != NULL);

    dec_ref(stream);
    dec_ref(predicate);
    dec_ref(filtered);
    dec_ref(transform);
    dec_ref(mapped);
    dec_ref(preserve);

    void* collected = reml_std_concurrency_stream_collect(buffered, 8, NULL);
    assert(reml_is_ctor_Ok(collected));
    reml_list_node_t* list = (reml_list_node_t*)reml_adt_payload(collected);
    assert(list != NULL);
    assert(reml_unbox_i64(list->head) == 10);
    list = list->tail;
    assert(list != NULL);
    assert(reml_unbox_i64(list->head) == 30);
    assert(list->tail == NULL);
    dec_ref(collected);
    dec_ref(buffered);

    void* closed = reml_std_concurrency_channel_try_receive(receiver);
    assert(reml_is_ctor_Ok(closed));
    assert(reml_is_ctor_tag(reml_adt_payload(closed), 2)); /* Closed */
    dec_ref(closed);

    void* cancelled_stream = reml_std_concurrency_stream_from_receiver(receiver);
    reml_std_concurrency_stream_cancel(cancelled_stream, NULL);
    void* cancelled = reml_std_concurrency_stream_collect(cancelled_stream, 1, NULL);
    assert(reml_is_ctor_Err(cancelled));
    dec_ref(cancelled);
    dec_ref(cancelled_stream);
    dec_ref(endpoints);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
