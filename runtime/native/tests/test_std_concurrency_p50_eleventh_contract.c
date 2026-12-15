#include "reml_runtime.h"
#include "reml/stdlib/v3/concurrency.h"

#include <assert.h>
#include <stdint.h>

static int callback_calls = 0;

#ifdef REML_NATIVE_STANDALONE_TEST
int reml_std_concurrency_task_scope_finish_registered(
    int64_t scope_id, int cancelled, void** error_out
) {
    (void)scope_id;
    (void)cancelled;
    (void)error_out;
    return 0;
}
#endif

static void* ok_body(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    assert(argv != NULL);
    assert(reml_get_type_tag(argv[0]) == REML_TAG_INT);
    assert(reml_unbox_i64(argv[0]) > 0);
    callback_calls++;
    void* value = reml_box_i64(41);
    return reml_result_ok_payload(value);
}

static void* err_body(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    assert(argv != NULL);
    callback_calls++;
    reml_string_t message = {"body failed", 11};
    void* value = reml_box_string(message);
    return reml_result_err_payload(value);
}

static void* non_result_body(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argv;
    assert(argc == 1);
    callback_calls++;
    return reml_box_i64(99);
}

static void* nested_body(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    uint64_t outer = (uint64_t)reml_unbox_i64(argv[0]);
    assert(reml_std_concurrency_task_scope_current() == outer);
    void* inner = reml_closure_new(NULL, (void*)ok_body);
    void* inner_result = reml_std_concurrency_task_scope_run_with_options(
        NULL,
        inner,
        "p50-eleventh-inner"
    );
    assert(reml_is_ctor_Ok(inner_result));
    assert(reml_std_concurrency_task_scope_current() == outer);
    dec_ref(inner_result);
    dec_ref(inner);
    void* value = reml_box_i64(43);
    return reml_result_ok_payload(value);
}

static void* valid_options(void) {
    void* cancel = reml_box_bool(true);
    void* seconds = reml_box_i64(0);
    void* nanos = reml_box_i64(5000000);
    void* duration_fields[2] = {seconds, nanos};
    void* duration = reml_record_from(2, duration_fields);
    reml_string_t origin_text = {"p50-eleventh", 14};
    void* origin = reml_box_string(origin_text);
    /* TaskScopeOptions layoutIndex: join_timeout, cancel_on_timeout, origin. */
    void* option_fields[3] = {duration, cancel, origin};
    void* options = reml_record_from(3, option_fields);
    dec_ref(cancel);
    dec_ref(seconds);
    dec_ref(nanos);
    dec_ref(duration);
    dec_ref(origin);
    return options;
}

static void* invalid_options(void) {
    void* cancel = reml_box_i64(1);
    void* option_fields[3] = {NULL, cancel, NULL};
    void* options = reml_record_from(3, option_fields);
    dec_ref(cancel);
    return options;
}

static void* negative_timeout_options(void) {
    void* seconds = reml_box_i64(-1);
    void* nanos = reml_box_i64(0);
    void* duration_fields[2] = {seconds, nanos};
    void* duration = reml_record_from(2, duration_fields);
    void* cancel = reml_box_bool(true);
    void* option_fields[3] = {duration, cancel, NULL};
    void* options = reml_record_from(3, option_fields);
    dec_ref(seconds);
    dec_ref(nanos);
    dec_ref(duration);
    dec_ref(cancel);
    return options;
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* body = reml_closure_new(NULL, (void*)ok_body);
    void* options = valid_options();
    void* result = reml_std_concurrency_task_scope_run_with_options(
        options,
        body,
        "p50-eleventh-default"
    );
    assert(reml_is_ctor_Ok(result));
    assert(reml_unbox_i64(reml_adt_payload(result)) == 41);
    assert(reml_std_concurrency_task_scope_current() == 0);
    dec_ref(result);
    dec_ref(options);
    dec_ref(body);

    int calls_before_invalid = callback_calls;
    body = reml_closure_new(NULL, (void*)ok_body);
    options = negative_timeout_options();
    result = reml_std_concurrency_task_scope_run_with_options(
        options,
        body,
        "p50-eleventh-negative-timeout"
    );
    assert(reml_is_ctor_Err(result));
    assert(callback_calls == calls_before_invalid);
    dec_ref(result);
    dec_ref(options);
    dec_ref(body);

    body = reml_closure_new(NULL, (void*)err_body);
    result = reml_std_concurrency_task_scope_run_with_options(
        NULL,
        body,
        "p50-eleventh-error"
    );
    assert(reml_is_ctor_Err(result));
    assert(reml_std_concurrency_task_scope_current() == 0);
    dec_ref(result);
    dec_ref(body);

    body = reml_closure_new(NULL, (void*)non_result_body);
    result = reml_std_concurrency_task_scope_run_with_options(
        NULL,
        body,
        "p50-eleventh-non-result"
    );
    assert(reml_is_ctor_Err(result));
    dec_ref(result);
    dec_ref(body);

    calls_before_invalid = callback_calls;
    body = reml_closure_new(NULL, (void*)ok_body);
    options = invalid_options();
    result = reml_std_concurrency_task_scope_run_with_options(
        options,
        body,
        "p50-eleventh-invalid"
    );
    assert(reml_is_ctor_Err(result));
    assert(callback_calls == calls_before_invalid);
    assert(reml_std_concurrency_task_scope_current() == 0);
    dec_ref(result);
    dec_ref(options);
    dec_ref(body);

    body = reml_closure_new(NULL, (void*)nested_body);
    result = reml_std_concurrency_task_scope_run_with_options(
        NULL,
        body,
        "p50-eleventh-outer"
    );
    assert(reml_is_ctor_Ok(result));
    assert(reml_unbox_i64(reml_adt_payload(result)) == 43);
    assert(reml_std_concurrency_task_scope_current() == 0);
    dec_ref(result);
    dec_ref(body);

    uint64_t ended_twice = reml_std_concurrency_task_scope_begin("p50-eleventh-double-end");
    assert(ended_twice > 0);
    reml_std_concurrency_task_scope_end(ended_twice);
    reml_std_concurrency_task_scope_end(ended_twice);
    assert(reml_std_concurrency_task_scope_current() == 0);
    int64_t total = -1;
    int64_t completed = -1;
    int64_t pending = -1;
    assert(reml_std_concurrency_task_scope_snapshot(
        ended_twice,
        &total,
        &completed,
        &pending
    ));
    assert(total == 0 && completed == 0 && pending == 0);

    assert(callback_calls == 4);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
