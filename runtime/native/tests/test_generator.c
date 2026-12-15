/**
 * test_generator.c - Unit tests for generator resumption.
 *
 * Tests generator yield and resume directly in the native runtime.
 * Checks in particular that generators can resume across multiple steps.
 */

#include "../include/reml_runtime.h"
#include <assert.h>
#include <stdio.h>

static int test_count = 0;
static int passed = 0;
static int g_once_called = 0;
static void* g_multi_payloads[2] = {NULL, NULL};
static int g_complete_called = 0;

#define TEST_BEGIN(name)                                 \
    do {                                                 \
        test_count++;                                    \
        printf("[TEST %d] %s ... ", test_count, name);   \
        fflush(stdout);                                  \
    } while (0)

#define TEST_END()                                       \
    do {                                                 \
        printf("OK\n");                                  \
        passed++;                                        \
    } while (0)

static void* test_generator_once_closure(void* env, int64_t argc, void** argv) {
    (void)argc;
    (void)argv;
    if (g_once_called != 0) {
        return NULL;
    }
    g_once_called = 1;
    return reml_perform1("Generator.yield", env);
}

static void* test_generator_multi_closure(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argc;
    (void)argv;
    (void)reml_perform1("Generator.yield", g_multi_payloads[0]);
    (void)reml_perform1("Generator.yield", g_multi_payloads[1]);
    return NULL;
}

static void* test_generator_complete_closure(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argc;
    (void)argv;
    g_complete_called++;
    return NULL;
}

static void test_generator_single_step(void) {
    TEST_BEGIN("generator single-step yield/resume");

    uint8_t stack_base = 0;
    reml_effect_stack_set_stack_base(&stack_base);
    g_once_called = 0;

    void* payload = reml_box_i64(11);
    void* closure = reml_closure_new(payload, (void*)test_generator_once_closure);
    void* generator = reml_generator_new(closure);
    dec_ref(closure);
    dec_ref(payload);

    void* first = reml_generator_next(generator);
    assert(first != NULL);
    assert(reml_get_type_tag(first) == REML_TAG_INT);
    assert(reml_unbox_i64(first) == 11);
    dec_ref(first);

    void* done = reml_generator_next(generator);
    assert(done == NULL);

    reml_generator_drop(generator);
    dec_ref(generator);

    TEST_END();
}

static void test_generator_multi_step(void) {
    TEST_BEGIN("generator multi-step yield/resume");

    uint8_t stack_base = 0;
    reml_effect_stack_set_stack_base(&stack_base);
    g_multi_payloads[0] = reml_box_i64(21);
    g_multi_payloads[1] = reml_box_i64(34);

    void* closure = reml_closure_new(NULL, (void*)test_generator_multi_closure);
    void* generator = reml_generator_new(closure);
    dec_ref(closure);

    void* first = reml_generator_next(generator);
    assert(first != NULL);
    assert(reml_get_type_tag(first) == REML_TAG_INT);
    assert(reml_unbox_i64(first) == 21);
    dec_ref(first);

    void* second = reml_generator_next(generator);
    assert(second != NULL);
    assert(reml_get_type_tag(second) == REML_TAG_INT);
    assert(reml_unbox_i64(second) == 34);
    dec_ref(second);

    void* done = reml_generator_next(generator);
    assert(done == NULL);

    reml_generator_drop(generator);
    dec_ref(generator);
    dec_ref(g_multi_payloads[0]);
    dec_ref(g_multi_payloads[1]);
    g_multi_payloads[0] = NULL;
    g_multi_payloads[1] = NULL;

    TEST_END();
}

static void test_generator_completion_without_yield(void) {
    TEST_BEGIN("generator completion without yield");

    uint8_t stack_base = 0;
    reml_effect_stack_set_stack_base(&stack_base);
    g_complete_called = 0;

    void* closure = reml_closure_new(NULL, (void*)test_generator_complete_closure);
    void* generator = reml_generator_new(closure);
    dec_ref(closure);

    void* done = reml_generator_next(generator);
    assert(done == NULL);
    assert(g_complete_called == 1);

    void* done_again = reml_generator_next(generator);
    assert(done_again == NULL);

    reml_generator_drop(generator);
    dec_ref(generator);

    TEST_END();
}

static void test_generator_next_after_completion_returns_null(void) {
    TEST_BEGIN("generator next after completion returns null");

    uint8_t stack_base = 0;
    reml_effect_stack_set_stack_base(&stack_base);
    g_multi_payloads[0] = reml_box_i64(377);
    g_multi_payloads[1] = reml_box_i64(610);

    void* closure = reml_closure_new(NULL, (void*)test_generator_multi_closure);
    void* generator = reml_generator_new(closure);
    dec_ref(closure);

    void* first = reml_generator_next(generator);
    assert(first != NULL);
    assert(reml_unbox_i64(first) == 377);
    dec_ref(first);

    void* second = reml_generator_next(generator);
    assert(second != NULL);
    assert(reml_unbox_i64(second) == 610);
    dec_ref(second);

    void* done = reml_generator_next(generator);
    assert(done == NULL);

    void* done_again = reml_generator_next(generator);
    assert(done_again == NULL);

    reml_generator_drop(generator);
    dec_ref(generator);
    dec_ref(g_multi_payloads[0]);
    dec_ref(g_multi_payloads[1]);
    g_multi_payloads[0] = NULL;
    g_multi_payloads[1] = NULL;

    TEST_END();
}

static void test_generator_payload_survives_completion(void) {
    TEST_BEGIN("generator payload survives completion");

    uint8_t stack_base = 0;
    reml_effect_stack_set_stack_base(&stack_base);
    g_once_called = 0;

    void* payload = reml_box_i64(987);
    void* closure = reml_closure_new(payload, (void*)test_generator_once_closure);
    void* generator = reml_generator_new(closure);
    dec_ref(closure);
    dec_ref(payload);

    void* first = reml_generator_next(generator);
    assert(first != NULL);
    assert(reml_get_type_tag(first) == REML_TAG_INT);
    assert(reml_unbox_i64(first) == 987);

    void* done = reml_generator_next(generator);
    assert(done == NULL);

    assert(reml_get_type_tag(first) == REML_TAG_INT);
    assert(reml_unbox_i64(first) == 987);
    dec_ref(first);

    reml_generator_drop(generator);
    dec_ref(generator);

    TEST_END();
}

static void test_generator_drop_before_resume(void) {
    TEST_BEGIN("generator drop before first resume");

    uint8_t stack_base = 0;
    reml_effect_stack_set_stack_base(&stack_base);
    g_complete_called = 0;

    void* closure = reml_closure_new(NULL, (void*)test_generator_complete_closure);
    void* generator = reml_generator_new(closure);
    dec_ref(closure);

    reml_generator_drop(generator);
    dec_ref(generator);
    assert(g_complete_called == 0);

    TEST_END();
}

static void test_generator_drop_mid_sequence(void) {
    TEST_BEGIN("generator drop after partial resume");

    uint8_t stack_base = 0;
    reml_effect_stack_set_stack_base(&stack_base);
    g_multi_payloads[0] = reml_box_i64(55);
    g_multi_payloads[1] = reml_box_i64(89);

    void* closure = reml_closure_new(NULL, (void*)test_generator_multi_closure);
    void* generator = reml_generator_new(closure);
    dec_ref(closure);

    void* first = reml_generator_next(generator);
    assert(first != NULL);
    assert(reml_unbox_i64(first) == 55);
    dec_ref(first);

    reml_generator_drop(generator);
    dec_ref(generator);
    dec_ref(g_multi_payloads[0]);
    dec_ref(g_multi_payloads[1]);
    g_multi_payloads[0] = NULL;
    g_multi_payloads[1] = NULL;

    TEST_END();
}

static void test_generator_payload_survives_drop(void) {
    TEST_BEGIN("generator payload survives drop");

    uint8_t stack_base = 0;
    reml_effect_stack_set_stack_base(&stack_base);
    g_multi_payloads[0] = reml_box_i64(1597);
    g_multi_payloads[1] = reml_box_i64(2584);

    void* closure = reml_closure_new(NULL, (void*)test_generator_multi_closure);
    void* generator = reml_generator_new(closure);
    dec_ref(closure);

    void* first = reml_generator_next(generator);
    assert(first != NULL);
    assert(reml_get_type_tag(first) == REML_TAG_INT);
    assert(reml_unbox_i64(first) == 1597);

    reml_generator_drop(generator);

    assert(reml_get_type_tag(first) == REML_TAG_INT);
    assert(reml_unbox_i64(first) == 1597);
    dec_ref(first);

    dec_ref(generator);
    dec_ref(g_multi_payloads[0]);
    dec_ref(g_multi_payloads[1]);
    g_multi_payloads[0] = NULL;
    g_multi_payloads[1] = NULL;

    TEST_END();
}

static void test_generator_next_after_drop_returns_null(void) {
    TEST_BEGIN("generator next after drop returns null");

    uint8_t stack_base = 0;
    reml_effect_stack_set_stack_base(&stack_base);
    g_multi_payloads[0] = reml_box_i64(144);
    g_multi_payloads[1] = reml_box_i64(233);

    void* closure = reml_closure_new(NULL, (void*)test_generator_multi_closure);
    void* generator = reml_generator_new(closure);
    dec_ref(closure);

    reml_generator_drop(generator);
    void* done = reml_generator_next(generator);
    assert(done == NULL);

    dec_ref(generator);
    dec_ref(g_multi_payloads[0]);
    dec_ref(g_multi_payloads[1]);
    g_multi_payloads[0] = NULL;
    g_multi_payloads[1] = NULL;

    TEST_END();
}

static void test_generator_double_drop_is_idempotent(void) {
    TEST_BEGIN("generator double drop is idempotent");

    uint8_t stack_base = 0;
    reml_effect_stack_set_stack_base(&stack_base);

    void* closure = reml_closure_new(NULL, (void*)test_generator_complete_closure);
    void* generator = reml_generator_new(closure);
    dec_ref(closure);

    reml_generator_drop(generator);
    reml_generator_drop(generator);
    dec_ref(generator);

    TEST_END();
}


// The finalizer counts actual release of the last native owner without reading freed payloads.
static int count_final_owner(void* context) {
    (*(unsigned*)context)++;
    return 0;
}
static void* final_owner_yield(void* env, int64_t argc, void** argv) {
    (void)argc;
    (void)argv;
    (void)reml_perform1("Generator.yield", env);
    return NULL;
}
static void test_generator_final_owner_in_each_resume_state(void) {
    TEST_BEGIN("generator の共有最終 owner（未開始/中断/完了）");
    for (int state = 0; state < 3; state++) {
#ifdef DEBUG
        size_t allocations = reml_debug_get_alloc_count();
        size_t frees = reml_debug_get_free_count();
#endif
        for (int repeat = 0; repeat < 1000; repeat++) {
            uint8_t stack_base = 0;
            reml_effect_stack_set_stack_base(&stack_base);
            unsigned released = 0;
            void* child = reml_box_i64(42);
            assert(reml_object_register_finalizer(child, &released, count_final_owner));
            void* closure = reml_closure_new(child, (void*)final_owner_yield);
            void* generator = reml_generator_new(closure);
            dec_ref(closure);
            dec_ref(child);
            void* yielded = NULL;
            reml_generator_t* view = (reml_generator_t*)generator;
            if (state != 0) {
                yielded = reml_generator_next(generator);
                assert(yielded != NULL && reml_unbox_i64(yielded) == 42);
                assert(view->resume_slot != NULL);
                assert(view->resume_to_dispose == NULL && view->last_value == NULL);
                if (state == 2) {
                    assert(reml_generator_next(generator) == NULL);
                    assert(view->done == 1 && view->resume_slot == NULL);
                    assert(view->resume_to_dispose == NULL && view->last_value == NULL);
                }
            }
            inc_ref(generator);
            dec_ref(generator);
            assert(released == 0);
            dec_ref(generator);
            // The returned owner stays valid after the generator finishes or is dropped early.
            if (yielded != NULL) {
                assert(released == 0);
                assert(reml_unbox_i64(yielded) == 42);
                dec_ref(yielded);
            }
            assert(released == 1);
        }
#ifdef DEBUG
        size_t allocated = reml_debug_get_alloc_count() - allocations;
        size_t freed = reml_debug_get_free_count() - frees;
        assert(allocated == freed);
        printf("state=%d Native確保=%zu 解放=%zu ", state, allocated, freed);
#endif
    }
    TEST_END();
}

int main(void) {
    printf("==================================================\n");
    printf("Generator Resume Test Suite\n");
    printf("==================================================\n\n");

    test_generator_single_step();
    test_generator_multi_step();
    test_generator_completion_without_yield();
    test_generator_next_after_completion_returns_null();
    test_generator_payload_survives_completion();
    test_generator_drop_before_resume();
    test_generator_drop_mid_sequence();
    test_generator_payload_survives_drop();
    test_generator_next_after_drop_returns_null();
    test_generator_double_drop_is_idempotent();
    test_generator_final_owner_in_each_resume_state();

    printf("\n==================================================\n");
    printf("Test Summary: %d/%d passed\n", passed, test_count);
    printf("==================================================\n");

    return (passed == test_count) ? 0 : 1;
}
