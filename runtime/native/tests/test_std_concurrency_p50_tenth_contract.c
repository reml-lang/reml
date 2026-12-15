#include "reml_runtime.h"
#include "reml/stdlib/v3/concurrency.h"

#include <assert.h>
#include <stdint.h>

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

    void* delay = reml_box_i64(1);
    void* sleeping = reml_std_concurrency_task_sleep_async(delay);
    assert(sleeping != NULL);
    void* task = reml_std_concurrency_task_spawn(sleeping);
    assert(task != NULL);
    void* joined = reml_std_concurrency_task_join_task(task);
    assert(reml_is_ctor_Ok(joined));
    dec_ref(joined);
    dec_ref(task);
    dec_ref(sleeping);

    void* timeout_source = reml_std_concurrency_task_sleep_async(delay);
    void* timeout = reml_std_concurrency_task_timeout(timeout_source, within);
    assert(timeout != NULL);
    void* timeout_task = reml_std_concurrency_task_spawn(timeout);
    assert(timeout_task != NULL);
    void* timeout_joined = reml_std_concurrency_task_join_task(timeout_task);
    assert(reml_is_ctor_Ok(timeout_joined));
    assert(reml_is_ctor_Ok(reml_adt_payload(timeout_joined)));
    dec_ref(timeout_joined);
    dec_ref(timeout_task);
    dec_ref(timeout);
    dec_ref(timeout_source);

    void* supervised_source = reml_std_concurrency_task_sleep_async(delay);
    void* invalid_scheduler = reml_std_concurrency_task_spawn_supervised(
        supervised_source, strategy, NULL);
    assert(reml_is_ctor_Err(invalid_scheduler));
    dec_ref(invalid_scheduler);
    dec_ref(supervised_source);

    uint64_t scope_id = reml_std_concurrency_task_scope_begin("p50-tenth-join");
    void* scope = reml_box_i64((int64_t)scope_id);
    void* child_future = reml_std_concurrency_task_sleep_async(delay);
    void* child =
        reml_std_concurrency_task_task_scope_spawn(scope, child_future);
    assert(child != NULL);
    void* joined_all = reml_std_concurrency_task_task_scope_join_all(scope);
    assert(reml_is_ctor_Ok(joined_all));
    void* joined_twice = reml_std_concurrency_task_join_task(child);
    assert(reml_is_ctor_Err(joined_twice));
    dec_ref(joined_twice);
    dec_ref(joined_all);
    dec_ref(child);
    dec_ref(child_future);
    dec_ref(scope);
    reml_std_concurrency_task_scope_leave(scope_id);
    reml_std_concurrency_task_scope_end(scope_id);

    scope_id = reml_std_concurrency_task_scope_begin("p50-tenth-cancel");
    scope = reml_box_i64((int64_t)scope_id);
    child_future = reml_std_concurrency_task_sleep_async(delay);
    child = reml_std_concurrency_task_task_scope_spawn(scope, child_future);
    assert(child != NULL);
    void* cancelled =
        reml_std_concurrency_task_task_scope_cancel_all(scope, NULL);
    assert(reml_is_ctor_Ok(cancelled));
    void* cancelled_join = reml_std_concurrency_task_join_task(child);
    assert(reml_is_ctor_Err(cancelled_join));
    dec_ref(cancelled_join);
    dec_ref(cancelled);
    dec_ref(child);
    dec_ref(child_future);
    dec_ref(scope);
    reml_std_concurrency_task_scope_leave(scope_id);
    reml_std_concurrency_task_scope_end(scope_id);

    assert(reml_std_concurrency_task_spawn(NULL) == NULL);
    assert(reml_std_concurrency_task_timeout(NULL, within) == NULL);
    assert(reml_std_concurrency_task_task_scope_spawn(NULL, NULL) == NULL);

    dec_ref(strategy_result);
    dec_ref(within);
    dec_ref(delay);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
