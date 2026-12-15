#include "reml_runtime.h"
#include "reml/stdlib/v3/concurrency.h"

#include <assert.h>

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    reml_std_concurrency_task_yield_now();

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() == allocations_before);
    assert(reml_debug_get_free_count() == frees_before);
#endif
    return 0;
}
