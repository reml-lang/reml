#include "reml_runtime.h"
#include "reml/stdlib/v3/concurrency.h"

#include <assert.h>
#include <stdint.h>

static void* deadline_body(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    assert(argv[0] != NULL);
    return reml_result_ok_payload(reml_box_i64(101));
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* value = reml_box_i64(79);
    void* lock = reml_std_concurrency_sync_rw_lock(value);
    dec_ref(value);
    assert(lock != NULL);

    void* write = reml_std_concurrency_sync_write(lock, NULL);
    assert(reml_is_ctor_Ok(write));
    void* contended_read = reml_std_concurrency_sync_try_read(lock);
    // 競合は失敗ではなく `Ok(None)` になる。
    assert(reml_is_ctor_Ok(contended_read));
    assert(reml_adt_payload(contended_read) == NULL);
    dec_ref(contended_read);
    dec_ref(write);
    void* read = reml_std_concurrency_sync_read(lock, NULL);
    assert(reml_is_ctor_Ok(read));
    void* contended_write = reml_std_concurrency_sync_try_write(lock);
    assert(reml_is_ctor_Ok(contended_write));
    assert(reml_adt_payload(contended_write) == NULL);
    dec_ref(contended_write);
    dec_ref(read);
    dec_ref(lock);

    void* semaphore_result = reml_std_concurrency_sync_semaphore(2);
    assert(reml_is_ctor_Ok(semaphore_result));
    void* semaphore = reml_adt_payload(semaphore_result);
    inc_ref(semaphore);
    dec_ref(semaphore_result);
    void* permit = reml_std_concurrency_sync_acquire(semaphore, 2, NULL);
    assert(reml_is_ctor_Ok(permit));
    dec_ref(permit);
    dec_ref(semaphore);
    void* invalid_semaphore = reml_std_concurrency_sync_semaphore(-1);
    assert(reml_is_ctor_Err(invalid_semaphore));
    dec_ref(invalid_semaphore);

    void* barrier = reml_std_concurrency_sync_barrier(2);
    void* first = reml_std_concurrency_sync_wait(barrier, NULL);
    void* second = reml_std_concurrency_sync_wait(barrier, NULL);
    assert(reml_is_ctor_Ok(first));
    assert(reml_is_ctor_Ok(second));
    assert(reml_unbox_i64(reml_adt_payload(first)) == 0);
    assert(reml_unbox_i64(reml_adt_payload(second)) == 1);
    dec_ref(first);
    dec_ref(second);
    dec_ref(barrier);

    reml_std_concurrency_task_cancel(NULL, NULL);
    assert(reml_std_concurrency_task_cancellation(NULL) == NULL);
    void* no_winner = reml_std_concurrency_task_race_index_v1(NULL, NULL);
    assert(reml_is_ctor_Err(no_winner));
    dec_ref(no_winner);

    void* body = reml_closure_new(NULL, (void*)deadline_body);
    void* completed = reml_std_concurrency_task_with_deadline(NULL, body);
    assert(reml_is_ctor_Ok(completed));
    assert(reml_unbox_i64(reml_adt_payload(completed)) == 101);
    dec_ref(completed);
    dec_ref(body);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
