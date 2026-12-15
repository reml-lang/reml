/**
 * test_boxing.c - Tests for primitive boxing.
 *
 * Checks that values round-trip through reml_box_* and reml_unbox_*.
 */

#include "../include/reml_runtime.h"
#include <stdio.h>
#include <stdlib.h>
#include <assert.h>

/* Satisfies the weak Rust task scope hook reference in standalone C tests. */
int reml_std_concurrency_task_scope_finish_registered(
    int64_t scope_id, int cancelled, void** error_out
) {
    (void)scope_id;
    (void)cancelled;
    (void)error_out;
    return 0;
}

/* ========== Test helpers ========== */

static int test_count = 0;
static int test_passed = 0;

#define TEST(name) \
    do { \
        printf("  [%d] %s ... ", ++test_count, name); \
        fflush(stdout); \
    } while (0)

#define PASS() \
    do { \
        printf("OK\n"); \
        test_passed++; \
    } while (0)

#define FAIL(msg) \
    do { \
        printf("FAILED: %s\n", msg); \
        exit(1); \
    } while (0)

#define ASSERT(cond, msg) \
    do { \
        if (!(cond)) { \
            FAIL(msg); \
        } \
    } while (0)

/* ========== Test cases ========== */

static void test_box_unsigned_roundtrip(void) {
    TEST("符号なし整数の boxing/unboxing");

    void* negative = reml_box_i64(-1);
    void* maximum = reml_box_u64(UINT64_MAX);
    ASSERT(reml_get_type_tag(maximum) == REML_TAG_INT, "public integer tag changed");
    ASSERT(reml_boxed_int_is_unsigned(maximum), "unsigned tag missing");
    ASSERT(!reml_boxed_int_is_unsigned(negative), "signed value marked as unsigned");
    ASSERT((uint64_t)reml_unbox_i64(maximum) == UINT64_MAX, "unsigned bits changed");
    dec_ref(negative);
    dec_ref(maximum);

    PASS();
}

void test_box_float_roundtrip(void) {
    TEST("Float の boxing/unboxing");

    double value = 1.5;
    void* boxed = reml_box_float(value);
    ASSERT(boxed != NULL, "reml_box_float returned null");
    ASSERT(reml_get_type_tag(boxed) == REML_TAG_FLOAT, "type tag should be float");
    double roundtrip = reml_unbox_float(boxed);
    ASSERT(roundtrip == value, "float roundtrip mismatch");
    dec_ref(boxed);

    PASS();
}

void test_box_char_roundtrip(void) {
    TEST("Char の boxing/unboxing");

    reml_char_t value = 0x41;
    void* boxed = reml_box_char(value);
    ASSERT(boxed != NULL, "reml_box_char returned null");
    ASSERT(reml_get_type_tag(boxed) == REML_TAG_CHAR, "type tag should be char");
    reml_char_t roundtrip = reml_unbox_char(boxed);
    ASSERT(roundtrip == value, "char roundtrip mismatch");
    dec_ref(boxed);

    PASS();
}

/* ========== Main ========== */

int main(void) {
    printf("Running boxing tests...\n\n");

    test_box_unsigned_roundtrip();
    test_box_float_roundtrip();
    test_box_char_roundtrip();

    printf("\n========================================\n");
    printf("All %d tests passed!\n", test_passed);
    printf("========================================\n");

    return 0;
}
