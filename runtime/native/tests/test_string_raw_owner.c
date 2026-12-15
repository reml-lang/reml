#include "reml_runtime.h"
#include <assert.h>
#include <string.h>

#ifndef REML_PLATFORM_WINDOWS
#include <pthread.h>

static void* exercise_string_owners(void* context) {
    (void)context;
    for (int index = 0; index < 4096; ++index) {
        reml_string_t value = reml_str_concat((reml_string_t){"worker", 6}, (reml_string_t){" file", 5});
        reml_string_retain(value);
        dec_ref(reml_box_string(value));
        assert(memcmp(value.data, "worker file", 11) == 0);
        reml_string_release(value);
    }
    return NULL;
}
#endif

int main(void) {
#ifdef DEBUG
    size_t allocations = reml_debug_get_alloc_count();
    size_t frees = reml_debug_get_free_count();
#endif
    reml_string_t raw = reml_str_concat((reml_string_t){"yyyy", 4}, (reml_string_t){"-MM", 3});
    void* boxed = reml_box_string(raw);
    reml_string_t view = reml_unbox_string(boxed);
    reml_string_retain(view);
    dec_ref(boxed);
    assert(view.length == 7);
    assert(memcmp(view.data, "yyyy-MM", 7) == 0);
    reml_string_retain(view);
    reml_string_release(view);
    assert(memcmp(view.data, "yyyy-MM", 7) == 0);
    reml_string_release(view);
    reml_string_t literal = {"static", 6};
    reml_string_retain(literal);
    reml_string_release(literal);
    assert(memcmp(literal.data, "static", 6) == 0);
    reml_string_t empty = {"", 0};
    reml_string_t original = reml_str_concat(literal, literal);
    reml_string_t left_alias = reml_str_concat(original, empty);
    reml_string_t right_alias = reml_str_concat(empty, original);
    assert(!reml_string_release_checked(original));
    assert(!reml_string_release_checked(left_alias));
    assert(memcmp(right_alias.data, "staticstatic", 12) == 0);
    assert(reml_string_release_checked(right_alias));
    reml_string_t empty_result = reml_str_concat(empty, empty);
    assert(empty_result.length == 0);
    reml_string_release(empty_result);
#ifndef REML_PLATFORM_WINDOWS
    pthread_t worker;
    if (pthread_create(&worker, NULL, exercise_string_owners, NULL) != 0) {
        return 1;
    }
    exercise_string_owners(NULL);
    if (pthread_join(worker, NULL) != 0) {
        return 1;
    }
#endif
#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations == reml_debug_get_free_count() - frees);
#endif
    return 0;
}
