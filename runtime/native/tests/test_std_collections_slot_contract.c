#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>

int main(void) {
    void* initial = reml_box_i64(41);
    void* original = reml_slot_new_checked_v1(initial);
    dec_ref(initial);
    assert(original != NULL);

    void* shared = reml_slot_share_checked_v1(original);
    assert(shared != NULL);
    void* initial_snapshot = reml_slot_get_checked_v1(shared);
    assert(reml_unbox_i64(initial_snapshot) == 41);

    void* next = reml_box_i64(42);
    reml_slot_set_checked_v1(original, next);
    dec_ref(next);
    dec_ref(original);

    void* current = reml_slot_get_checked_v1(shared);
    assert(reml_unbox_i64(current) == 42);
    dec_ref(current);
    dec_ref(shared);
    assert(reml_unbox_i64(initial_snapshot) == 41);
    dec_ref(initial_snapshot);

    return 0;
}
