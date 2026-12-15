/**
 * test_generator_from_fn.c - Generator.from_fn ownership contract tests
 *
 * The language ABI uses the C runtime Generator.from_fn object. These tests
 * pin the closure retain/release contract and the Iter adapter ownership chain.
 */

#include "../include/reml_runtime.h"
#include <assert.h>
#include <stdint.h>
#include <stdio.h>

void* Generator_u002Efrom_fn(void* closure);
void* reml_std_collections_iter_from_generator(void* generator);

static void* unused_step(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argc;
    (void)argv;
    return NULL;
}

static uint32_t refcount_of(void* value) {
    assert(value != NULL);
    return REML_GET_HEADER(value)->refcount;
}

static void assert_provider(void* iterator) {
#ifdef REML_TEST_RUST_GENERATOR
    assert(reml_get_type_tag(iterator) == REML_TAG_FOREIGN_OWNER);
#else
    assert(reml_get_type_tag(iterator) == REML_TAG_ITER_ADAPTER);
#endif
}

static void test_null_inputs_are_rejected(void) {
    assert(Generator_u002Efrom_fn(NULL) == NULL);
    assert(reml_std_collections_iter_from_generator(NULL) == NULL);
}

static void test_generator_retains_and_releases_closure(void) {
    void* closure = reml_closure_new(NULL, (void*)unused_step);
    assert(refcount_of(closure) == 1);

    void* generator = Generator_u002Efrom_fn(closure);
    assert(generator != NULL);
    assert(reml_get_type_tag(generator) == REML_TAG_GENERATOR_FN);
    assert(refcount_of(generator) == 1);
    assert(refcount_of(closure) == 2);

    dec_ref(generator);
    assert(refcount_of(closure) == 1);
    dec_ref(closure);
}

static void test_iter_adapter_retains_generator_until_release(void) {
    void* closure = reml_closure_new(NULL, (void*)unused_step);
    void* generator = Generator_u002Efrom_fn(closure);
    assert(refcount_of(closure) == 2);
    assert(refcount_of(generator) == 1);

    void* iter = reml_std_collections_iter_from_generator(generator);
    assert(iter != NULL);
    assert_provider(iter);
    assert(refcount_of(iter) == 1);
    assert(refcount_of(generator) == 2);

    dec_ref(generator);
    assert(refcount_of(generator) == 1);
    assert(refcount_of(closure) == 2);

    dec_ref(iter);
    assert(refcount_of(closure) == 1);
    dec_ref(closure);
}


static int count_environment_release(void* context) {
    (*(unsigned*)context)++;
    return 0;
}
static void test_adapter_last_owner_releases_environment_once(void) {
    for (int from_fn = 0; from_fn < 2; from_fn++) {
        for (int repeat = 0; repeat < 1000; repeat++) {
            unsigned released = 0;
            void* child = reml_box_i64(42);
            assert(reml_object_register_finalizer(child, &released, count_environment_release));
            void* closure = reml_closure_new(child, (void*)unused_step);
            void* generator = from_fn ? Generator_u002Efrom_fn(closure) : reml_generator_new(closure);
            dec_ref(child);
            dec_ref(closure);
            void* iter = reml_std_collections_iter_from_generator(generator);
            assert(iter != NULL);
            assert_provider(iter);
            dec_ref(generator);
            inc_ref(iter);
            dec_ref(iter);
            assert(released == 0);
            dec_ref(iter);
            assert(released == 1);
        }
    }
}

static unsigned pulls;
static unsigned folds;
static unsigned fail_at;

static void* next_value(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argv;
    assert(argc == 0);
    pulls++;
    if (pulls == fail_at) {
        reml_panic_raise("generator", 9);
        return NULL;
    }
    return pulls <= 3 ? reml_option_some(reml_box_i64(pulls)) : NULL;
}

static void* keep_latest(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 2);
    folds++;
    inc_ref(argv[1]);
    return argv[1];
}

static void* make_counted_iter(unsigned* released) {
    void* state = reml_box_i64(0);
    assert(reml_object_register_finalizer(state, released, count_environment_release));
    void* closure = reml_closure_new(state, (void*)next_value);
    void* generator = Generator_u002Efrom_fn(closure);
    void* iter = reml_std_collections_iter_from_generator(generator);
    dec_ref(state);
    dec_ref(closure);
    dec_ref(generator);
    assert_provider(iter);
    return iter;
}

static void test_pulls_stop_at_limit_and_completion(void) {
    unsigned released = 0;
    pulls = folds = fail_at = 0;
    void* iter = make_counted_iter(&released);
    void* fold = reml_closure_new(NULL, (void*)keep_latest);
    void* zero = reml_std_collections_iter_generator_take(iter, 0);
    assert(reml_iter_fold_propagating(zero, NULL, fold) == NULL);
    assert(pulls == 0 && folds == 0);
    dec_ref(zero);

    void* one = reml_std_collections_iter_generator_take(iter, 1);
    void* first = reml_iter_fold_propagating(one, NULL, fold);
    assert(pulls == 1 && folds == 1);
    assert(reml_unbox_i64(first) == 1);
    dec_ref(one);

    void* last = reml_iter_fold_propagating(iter, NULL, fold);
    assert(reml_unbox_i64(last) == 3);
    assert(pulls == 4 && folds == 3);
    assert(reml_iter_fold_propagating(iter, NULL, fold) == NULL);
    assert(pulls == 4 && folds == 3);
    dec_ref(iter);
    assert(released == 1);
    assert(reml_unbox_i64(first) == 1);
    assert(reml_unbox_i64(last) == 3);
    dec_ref(first);
    dec_ref(last);
    dec_ref(fold);
}

static void test_early_drop_and_failure_release_state_once(void) {
    unsigned released = 0;
    pulls = folds = fail_at = 0;
    void* iter = make_counted_iter(&released);
    void* fold = reml_closure_new(NULL, (void*)keep_latest);
    void* one = reml_std_collections_iter_generator_take(iter, 1);
    dec_ref(iter);
    void* first = reml_iter_fold_propagating(one, NULL, fold);
    dec_ref(one);
    assert(pulls == 1 && folds == 1 && released == 1);
    assert(reml_unbox_i64(first) == 1);
    dec_ref(first);

    pulls = folds = 0;
    fail_at = 2;
    iter = make_counted_iter(&released);
    uint64_t before = reml_panic_generation();
    assert(reml_iter_fold_propagating(iter, NULL, fold) == NULL);
    assert(pulls == 2 && folds == 1);
    assert(reml_panic_generation() == before + 1);
    dec_ref(iter);
    dec_ref(fold);
    assert(released == 2);
}

int main(void) {
    test_null_inputs_are_rejected();
    test_generator_retains_and_releases_closure();
    test_iter_adapter_retains_generator_until_release();
    test_adapter_last_owner_releases_environment_once();
    test_pulls_stop_at_limit_and_completion();
    test_early_drop_and_failure_release_state_once();
    printf("Generator.from_fn ownership tests: 6/6 passed\n");
    return 0;
}
