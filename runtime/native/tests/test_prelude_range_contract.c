#include "reml_runtime.h"

#include <assert.h>

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void *start = reml_box_i64(1);
    void *end = reml_box_i64(4);
    void *items[] = {start, end};
    void *range = reml_tuple_from(2, items);
    dec_ref(end);
    dec_ref(start);

    assert(range != NULL);
    assert(reml_get_type_tag(range) == REML_TAG_TUPLE);
    assert(reml_unbox_i64(reml_tuple_get(range, 0)) == 1);
    assert(reml_unbox_i64(reml_tuple_get(range, 1)) == 4);

    inc_ref(range);
    dec_ref(range);
    dec_ref(range);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
