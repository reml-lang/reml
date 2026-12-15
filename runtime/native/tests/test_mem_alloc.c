/**
 * test_mem_alloc.c - Memory allocator tests.
 *
 * Checks basic mem_alloc and mem_free behavior.
 * Phase 1 establishes the unit tests for expansion in Phase 2 and later.
 */

#include "../include/reml_runtime.h"
#include <stdio.h>
#include <assert.h>
#include <string.h>

// Test case number.
static int test_count = 0;
static int passed = 0;

#define TEST_BEGIN(name) \
    do { \
        test_count++; \
        printf("[TEST %d] %s ... ", test_count, name); \
        fflush(stdout); \
    } while(0)

#define TEST_END() \
    do { \
        printf("OK\n"); \
        passed++; \
    } while(0)

/**
 * Test 1: Basic allocation and release.
 */
void test_basic_alloc_free(void) {
    TEST_BEGIN("Basic allocation and free");

    // Allocate 64 bytes.
    void* ptr = mem_alloc(64);
    assert(ptr != NULL);

    // Check that the header was initialized correctly.
    reml_object_header_t* header = REML_GET_HEADER(ptr);
    assert(header->refcount == 1);

    // Free the allocation.
    mem_free(ptr);

    TEST_END();
}

/**
 * Test 2: Alignment to 8-byte boundaries.
 */
void test_alignment(void) {
    TEST_BEGIN("8-byte alignment");

    // Allocate several sizes to verify 8-byte alignment.
    size_t sizes[] = {1, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65};
    for (size_t i = 0; i < sizeof(sizes) / sizeof(sizes[0]); i++) {
        void* ptr = mem_alloc(sizes[i]);
        assert(ptr != NULL);

        // Check that the address is 8-byte aligned.
        uintptr_t addr = (uintptr_t)ptr;
        assert(addr % 8 == 0);

        mem_free(ptr);
    }

    TEST_END();
}

/**
 * Test 3: Releasing a null pointer.
 */
void test_free_null(void) {
    TEST_BEGIN("Free NULL pointer");

    // Check that releasing NULL is safe.
    mem_free(NULL);

    TEST_END();
}

/**
 * Test 4: Large allocation.
 */
void test_large_allocation(void) {
    TEST_BEGIN("Large memory allocation");

    // Allocate 1 MiB.
    void* ptr = mem_alloc(1024 * 1024);
    assert(ptr != NULL);

    // Verify that the memory is writable.
    memset(ptr, 0xFF, 1024 * 1024);

    mem_free(ptr);

    TEST_END();
}

/**
 * Test 5: Setting and retrieving a type tag.
 */
void test_type_tag(void) {
    TEST_BEGIN("Type tag set/get");

    void* ptr = mem_alloc(32);
    assert(ptr != NULL);

    // Set the type tag.
    reml_set_type_tag(ptr, REML_TAG_STRING);

    // Retrieve the type tag.
    uint32_t tag = reml_get_type_tag(ptr);
    assert(tag == REML_TAG_STRING);

    mem_free(ptr);

    TEST_END();
}

/**
 * Test 6: Multiple allocations.
 */
void test_multiple_allocations(void) {
    TEST_BEGIN("Multiple allocations");

    enum { count = 100 };
    void* ptrs[count];

    // Make several allocations.
    for (int i = 0; i < count; i++) {
        ptrs[i] = mem_alloc(64);
        assert(ptrs[i] != NULL);
    }

    // Free all allocations.
    for (int i = 0; i < count; i++) {
        mem_free(ptrs[i]);
    }

    TEST_END();
}

/**
 * Main function.
 */
int main(void) {
    printf("==================================================\n");
    printf("Memory Allocator Test Suite\n");
    printf("==================================================\n\n");

    test_basic_alloc_free();
    test_alignment();
    test_free_null();
    test_large_allocation();
    test_type_tag();
    test_multiple_allocations();

    printf("\n==================================================\n");
    printf("Test Results: %d/%d passed\n", passed, test_count);
    printf("==================================================\n");

#ifdef DEBUG
    printf("\n");
    reml_debug_print_alloc_stats();
#endif

    return (passed == test_count) ? 0 : 1;
}
