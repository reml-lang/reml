#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>
int main(void) {
    void* empty = reml_std_collections_list_empty();
    /* The native List uses a NULL sentinel for the empty list. */
    assert(empty == NULL);

    void* front_value = reml_box_i64(41);
    void* back_value = reml_box_i64(42);
    void* front = reml_std_collections_list_push_front(empty, front_value);
    void* back = reml_std_collections_list_push_back(empty, back_value);
    assert(front != NULL);
    assert(back != NULL);

    void* joined = reml_std_collections_list_append(front, back);
    assert(joined != NULL);
    void* iter = reml_std_collections_list_iter(joined);
    assert(iter != NULL);

    reml_std_collections_native_list_iter_dispose(iter);
    reml_std_collections_native_list_dispose(front);
    reml_std_collections_native_list_dispose(back);
    reml_std_collections_native_list_dispose(joined);
    dec_ref(front_value);
    dec_ref(back_value);
    return 0;
}
