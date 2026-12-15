#include "reml_runtime.h"
#include "reml/stdlib/v3/concurrency.h"

#include <assert.h>
#include <math.h>
#include <stdint.h>
#include <stdatomic.h>
#include <time.h>

extern bool reml_std_concurrency_actor_system_release_v1(void* system);
extern bool reml_std_concurrency_channel_metrics_release_v1(void* metrics);

static int init_calls = 0;
static atomic_int handler_calls = 0;

static void* ready(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argv;
    assert(argc == 0);
    atomic_fetch_add(&handler_calls, 1);
    return NULL;
}

static void* actor_init(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argv;
    assert(argc == 0);
    ++init_calls;
    return reml_box_i64(41);
}

static void* actor_handler(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 3);
    assert(reml_unbox_i64(argv[0]) == 7);
    assert(reml_unbox_i64(argv[1]) == 41);
    assert(argv[2] != NULL);
    assert(reml_get_type_tag(argv[2]) == REML_TAG_FOREIGN_OWNER);
    return reml_closure_new(NULL, (void*)ready);
}

static void* boxed_string(const char* text, int64_t length) {
    reml_string_t value = {text, length};
    return reml_box_string(value);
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

    void* channel_id = boxed_string("actor.seventh", 13);
    void* options = metric_options();
    void* metrics_result =
        reml_std_concurrency_actor_channel_metrics(receiver, channel_id, options);
    dec_ref(channel_id);
    dec_ref(options);
    assert(reml_is_ctor_Ok(metrics_result));
    void* metrics = reml_adt_payload(metrics_result);
    inc_ref(metrics);
    dec_ref(metrics_result);
    void* snapshot = reml_std_concurrency_actor_snapshot_channel_metrics(metrics);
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
    void* stale_snapshot = reml_std_concurrency_actor_snapshot_channel_metrics(metrics);
    assert(reml_is_ctor_Err(stale_snapshot));
    dec_ref(stale_snapshot);
    dec_ref(created);

    void* system = reml_std_concurrency_actor_in_memory_system();
    void* init = reml_closure_new(NULL, (void*)actor_init);
    void* handler = reml_closure_new(NULL, (void*)actor_handler);
    void* spawned = reml_std_concurrency_actor_spawn_actor(system, init, handler);
    assert(reml_is_ctor_Ok(spawned));
    void* actor = reml_adt_payload(spawned);
    inc_ref(actor);
    dec_ref(spawned);
    dec_ref(init);
    dec_ref(handler);
    assert(init_calls == 1);
    void* told = reml_std_concurrency_actor_tell(actor, reml_box_i64(7));
    assert(reml_is_ctor_Ok(told));
    dec_ref(told);
    struct timespec delay = {0, 1000000};
    for (int attempt = 0; attempt < 1000 && atomic_load(&handler_calls) == 0; ++attempt) {
        nanosleep(&delay, NULL);
    }
    assert(atomic_load(&handler_calls) == 1);
    void* invalid_spawn = reml_std_concurrency_actor_spawn_actor(system, NULL, NULL);
    assert(reml_is_ctor_Err(invalid_spawn));
    dec_ref(invalid_spawn);
    assert(reml_std_concurrency_actor_system_release_v1(system));
    assert(!reml_std_concurrency_actor_system_release_v1(system));
    dec_ref(actor);

    void* cores = reml_std_concurrency_resource_cpu_quota_cores(2);
    assert(reml_is_ctor_Ok(cores));
    void* quota = reml_adt_payload(cores);
    inc_ref(quota);
    dec_ref(cores);
    void* normalized =
        reml_std_concurrency_resource_cpu_quota_normalize(quota, 8, 4);
    assert(reml_is_ctor_Ok(normalized));
    void* normalized_value = reml_adt_payload(normalized);
    assert(reml_field_access(normalized_value, "0") == quota);
    assert(reml_unbox_i64(reml_field_access(normalized_value, "1")) == 1);
    assert(fabs(reml_unbox_float(reml_field_access(normalized_value, "2")) - 0.25) <
           1e-12);
    dec_ref(normalized);

    void* fraction = reml_std_concurrency_resource_cpu_quota_fraction(0.5);
    assert(reml_is_ctor_Ok(fraction));
    dec_ref(fraction);
    void* milli = reml_std_concurrency_resource_cpu_quota_milli_cores(500);
    assert(reml_is_ctor_Ok(milli));
    dec_ref(milli);
    void* hard = reml_std_concurrency_resource_memory_limit_hard(1048576);
    assert(reml_is_ctor_Ok(hard));
    dec_ref(hard);

    void* errors[5] = {
        reml_std_concurrency_resource_cpu_quota_cores(0),
        reml_std_concurrency_resource_cpu_quota_fraction(NAN),
        reml_std_concurrency_resource_cpu_quota_milli_cores(-1),
        reml_std_concurrency_resource_cpu_quota_normalize(quota, 0, 4),
        reml_std_concurrency_resource_memory_limit_hard(0),
    };
    for (size_t index = 0; index < 5; ++index) {
        assert(reml_is_ctor_Err(errors[index]));
        dec_ref(errors[index]);
    }
    dec_ref(quota);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
