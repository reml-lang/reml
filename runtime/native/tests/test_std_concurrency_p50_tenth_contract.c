#include "reml_runtime.h"
#include "reml/stdlib/v3/concurrency.h"

#include <assert.h>
#include <stdint.h>

static void* quick_work(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argc;
    (void)argv;
    void* delay = reml_box_i64(1);
    reml_std_concurrency_task_sleep_v1(delay);
    dec_ref(delay);
    return reml_box_i64(42);
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* within = reml_box_i64(50);
    void* strategy_result =
        reml_std_concurrency_task_restart_strategy_permanent(3, within);
    assert(reml_is_ctor_Ok(strategy_result));
    void* strategy = reml_adt_payload(strategy_result);

    void* invalid_strategy =
        reml_std_concurrency_task_restart_strategy_permanent(-1, within);
    assert(reml_is_ctor_Err(invalid_strategy));
    dec_ref(invalid_strategy);

    void* work = reml_closure_new(NULL, (void*)quick_work);
    void* timed = reml_std_concurrency_task_timeout_v2(within, work);
    assert(reml_is_ctor_Ok(timed));
    assert(reml_unbox_i64(reml_adt_payload(timed)) == 42);
    dec_ref(timed);

    void* invalid_scheduler = reml_std_concurrency_task_spawn_supervised(
        work, strategy, NULL);
    assert(reml_is_ctor_Err(invalid_scheduler));
    dec_ref(invalid_scheduler);

    uint64_t scope_id = reml_std_concurrency_task_scope_begin("p50-tenth-join");
    void* scope = reml_box_i64((int64_t)scope_id);
    void* child = reml_std_concurrency_task_task_scope_spawn(scope, work);
    assert(child != NULL);
    void* result = reml_std_concurrency_task_result_v1(child);
    assert(reml_is_ctor_Ok(result));
    assert(reml_unbox_i64(reml_adt_payload(result)) == 42);
    dec_ref(result);
    void* result_twice = reml_std_concurrency_task_result_v1(child);
    assert(reml_is_ctor_Err(result_twice));
    dec_ref(result_twice);
    void* joined_all = reml_std_concurrency_task_task_scope_join_all(scope);
    assert(reml_is_ctor_Ok(joined_all));
    dec_ref(joined_all);
    dec_ref(child);
    dec_ref(scope);
    reml_std_concurrency_task_scope_leave(scope_id);
    reml_std_concurrency_task_scope_end(scope_id);

    scope_id = reml_std_concurrency_task_scope_begin("p50-tenth-cancel");
    scope = reml_box_i64((int64_t)scope_id);
    child = reml_std_concurrency_task_task_scope_spawn(scope, work);
    assert(child != NULL);
    reml_std_concurrency_task_task_scope_cancel_v1(scope);
    void* cancelled = reml_std_concurrency_task_result_v1(child);
    assert(reml_is_ctor_Err(cancelled));
    dec_ref(cancelled);
    dec_ref(child);
    dec_ref(scope);
    reml_std_concurrency_task_scope_leave(scope_id);
    reml_std_concurrency_task_scope_end(scope_id);

    assert(reml_std_concurrency_task_task_scope_spawn(NULL, NULL) == NULL);

    dec_ref(work);
    dec_ref(strategy_result);
    dec_ref(within);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
