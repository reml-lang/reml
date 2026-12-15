#include "reml_runtime.h"
#include "reml/stdlib/v3/concurrency.h"

#include <assert.h>

extern void* Actor_u002Esnapshot_channel_metrics(void* metrics);
extern bool reml_std_concurrency_channel_metrics_release_v1(void* metrics);
extern bool reml_std_concurrency_actor_system_release_v1(void* system);
extern int reml_native_future_try_poll_v1(void* future, void** output);

static void* boxed_string(const char* text, int64_t length) {
    reml_string_t value = {text, length};
    return reml_box_string(value);
}

static void* duration(int64_t seconds, int64_t nanos) {
    void* fields[2] = {reml_box_i64(seconds), reml_box_i64(nanos)};
    void* value = reml_record_from(2, fields);
    dec_ref(fields[0]);
    dec_ref(fields[1]);
    return value;
}

static void* metric_options(void) {
    void* fields[4] = {reml_box_bool(true), reml_box_bool(true),
                       reml_box_bool(true), reml_box_bool(true)};
    void* value = reml_record_from(4, fields);
    for (size_t index = 0; index < 4; ++index) {
        dec_ref(fields[index]);
    }
    return value;
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* system = reml_std_concurrency_actor_in_memory_system();
    assert(system != NULL);
    assert(reml_std_concurrency_actor_system_release_v1(system));
    assert(!reml_std_concurrency_actor_system_release_v1(system));

    void* codec = boxed_string("identity", 8);
    void* created = reml_std_concurrency_actor_create_channel(2, codec);
    dec_ref(codec);
    assert(reml_is_ctor_Ok(created));
    void* endpoints = reml_adt_payload(created);
    void* sender = reml_tuple_get(endpoints, 0);
    void* receiver = reml_tuple_get(endpoints, 1);

    void* sent = reml_std_concurrency_actor_send(sender, reml_box_i64(17));
    assert(reml_is_ctor_Ok(sent));
    dec_ref(sent);

    void* channel_id = boxed_string("actor.typed", 11);
    void* options = metric_options();
    void* metrics_result =
        reml_std_concurrency_actor_channel_metrics(receiver, channel_id, options);
    dec_ref(channel_id);
    dec_ref(options);
    assert(reml_is_ctor_Ok(metrics_result));
    void* metrics = reml_adt_payload(metrics_result);
    inc_ref(metrics);
    dec_ref(metrics_result);

    void* snapshot = Actor_u002Esnapshot_channel_metrics(metrics);
    assert(reml_is_ctor_Ok(snapshot));
    void* sample = reml_adt_payload(snapshot);
    assert(reml_unbox_i64(reml_field_access(sample, "0")) == 1);
    void* dropped = reml_field_access(sample, "1");
    assert(reml_is_ctor_tag(dropped, 0)); /* Measurement.Measured */
    assert(reml_unbox_i64(reml_adt_payload(dropped)) == 0);
    assert(reml_is_ctor_tag(reml_field_access(sample, "2"), 2)); /* NoSamples */
    assert(reml_is_ctor_tag(reml_field_access(sample, "3"), 2));
    void* throughput = reml_field_access(sample, "4");
    if (reml_is_ctor_tag(throughput, 0)) {
        assert(reml_unbox_float(reml_adt_payload(throughput)) == 0.0);
    } else {
        assert(reml_is_ctor_tag(throughput, 2));
    }
    assert(reml_get_type_tag(reml_field_access(sample, "5")) == REML_TAG_RECORD);
    dec_ref(snapshot);
    assert(reml_std_concurrency_channel_metrics_release_v1(metrics));
    assert(!reml_std_concurrency_channel_metrics_release_v1(metrics));

    void* received = reml_std_concurrency_actor_receive(receiver);
    assert(reml_is_ctor_Ok(received));
    assert(reml_unbox_i64(reml_adt_payload(received)) == 17);
    dec_ref(received);
    void* closed = reml_std_concurrency_actor_close_channel(sender);
    assert(reml_is_ctor_Ok(closed));
    dec_ref(closed);
    dec_ref(created);

    void* invalid_codec = boxed_string("json", 4);
    void* rejected = reml_std_concurrency_actor_create_channel(1, invalid_codec);
    dec_ref(invalid_codec);
    assert(reml_is_ctor_Err(rejected));
    dec_ref(rejected);

    void* timeout = duration(1, 0);
    void* invalid_ask_future =
        reml_std_concurrency_actor_ask(NULL, NULL, timeout);
    void* invalid_ask = NULL;
    assert(reml_native_future_try_poll_v1(invalid_ask_future, &invalid_ask) == 1);
    assert(reml_is_ctor_Err(invalid_ask));
    dec_ref(invalid_ask);
    dec_ref(invalid_ask_future);
    void* invalid_decoder_future =
        reml_std_concurrency_actor_ask_with(NULL, NULL, NULL, timeout);
    void* invalid_decoder = NULL;
    assert(reml_native_future_try_poll_v1(invalid_decoder_future, &invalid_decoder) == 1);
    assert(reml_is_ctor_Err(invalid_decoder));
    dec_ref(invalid_decoder);
    dec_ref(invalid_decoder_future);
    dec_ref(timeout);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
