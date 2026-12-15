#include "reml_runtime.h"
#include "reml/stdlib/v3/concurrency.h"

#include <assert.h>
#include <stdint.h>

static void assert_async_error_kind(void* error, int32_t expected) {
    reml_record_t* record = (reml_record_t*)error;
    assert(record != NULL);
    assert(record->field_count == 5);
    assert(reml_is_ctor_tag(record->values[0], expected));
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* relaxed = reml_adt_new(0, NULL);
    void* acquire = reml_adt_new(1, NULL);
    void* release = reml_adt_new(2, NULL);
    void* seq_cst = reml_adt_new(4, NULL);
    void* initial = reml_box_i64(11);
    void* atomic = reml_std_concurrency_atomic_new_v1(initial);
    dec_ref(initial);

    void* loaded = reml_std_concurrency_atomic_load(atomic, acquire);
    assert(reml_unbox_i64(loaded) == 11);
    dec_ref(loaded);
    assert(reml_std_concurrency_atomic_load(atomic, release) == NULL);

    void* expected = reml_box_i64(11);
    void* replacement = reml_box_i64(29);
    void* exchanged = reml_std_concurrency_atomic_compare_exchange(
        atomic, expected, replacement, seq_cst, acquire
    );
    assert(reml_is_ctor_Ok(exchanged));
    assert(reml_unbox_i64(reml_adt_payload(exchanged)) == 11);
    dec_ref(exchanged);
    dec_ref(expected);
    dec_ref(replacement);

    expected = reml_box_i64(7);
    replacement = reml_box_i64(31);
    void* rejected = reml_std_concurrency_atomic_compare_exchange(
        atomic, expected, replacement, relaxed, seq_cst
    );
    assert(reml_is_ctor_Err(rejected));
    assert(reml_unbox_i64(reml_adt_payload(rejected)) == 29);
    dec_ref(rejected);
    dec_ref(expected);
    dec_ref(replacement);
    dec_ref(atomic);

    void* endpoints = reml_std_concurrency_channel_bounded(1);
    assert(endpoints != NULL);
    void* sender = reml_tuple_get(endpoints, 0);
    void* receiver = reml_tuple_get(endpoints, 1);
    assert(reml_std_concurrency_channel_capacity(sender) == 1);
    assert(!reml_std_concurrency_channel_is_closed(receiver));

    void* first = reml_box_i64(41);
    void* sent = reml_std_concurrency_channel_send(sender, first, NULL);
    assert(reml_is_ctor_Ok(sent));
    dec_ref(sent);
    dec_ref(first);

    void* second = reml_box_i64(43);
    void* full = reml_std_concurrency_channel_send(sender, second, NULL);
    assert(reml_is_ctor_Err(full));
    reml_record_t* send_error = (reml_record_t*)reml_adt_payload(full);
    assert(send_error->field_count == 2);
    assert_async_error_kind(send_error->values[0], 6);
    assert(reml_unbox_i64(send_error->values[1]) == 43);
    dec_ref(full);
    dec_ref(second);

    void* received = reml_std_concurrency_channel_receive(receiver, NULL);
    assert(reml_is_ctor_Ok(received));
    assert(reml_unbox_i64(reml_adt_payload(received)) == 41);
    dec_ref(received);

    void* empty = reml_std_concurrency_channel_try_receive(receiver);
    assert(reml_is_ctor_Ok(empty));
    assert(reml_is_ctor_tag(reml_adt_payload(empty), 1)); /* Pending */
    dec_ref(empty);

    void* cancellation = reml_std_concurrency_task_cancel_token_new_handle();
    assert(reml_std_concurrency_task_cancel_token_cancel_handle(cancellation) == 0);
    void* cancelled_value = reml_box_i64(47);
    void* cancelled = reml_std_concurrency_channel_send(sender, cancelled_value, cancellation);
    assert(reml_is_ctor_Err(cancelled));
    send_error = (reml_record_t*)reml_adt_payload(cancelled);
    assert_async_error_kind(send_error->values[0], 1);
    assert(reml_unbox_i64(send_error->values[1]) == 47);
    dec_ref(cancelled);
    dec_ref(cancelled_value);
    assert(reml_std_concurrency_task_cancel_token_free_handle(cancellation) == 0);
    dec_ref(cancellation);

    reml_std_concurrency_channel_close(sender);
    assert(reml_std_concurrency_channel_is_closed(receiver));
    void* closed = reml_std_concurrency_channel_receive(receiver, NULL);
    assert(reml_is_ctor_Ok(closed));
    assert(reml_adt_payload(closed) == NULL);
    dec_ref(closed);
    dec_ref(endpoints);

    dec_ref(relaxed);
    dec_ref(acquire);
    dec_ref(release);
    dec_ref(seq_cst);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
