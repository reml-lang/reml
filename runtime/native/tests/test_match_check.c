/**
 * test_match_check.c - Basic checks for reml_match_check.
 */

#include "../include/reml_runtime.h"

#include <stdio.h>
#include <string.h>
#include <stdlib.h>

static int test_count = 0;
static int passed = 0;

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

#define ASSERT_TRUE(cond, msg)                           \
    do {                                                 \
        if (!(cond)) {                                   \
            fprintf(stderr, "FAILED: %s\n", msg);        \
            exit(1);                                     \
        }                                                \
    } while (0)

static void test_null_target_returns_false(void) {
    TEST_BEGIN("null target should be mismatch");
    ASSERT_TRUE(reml_match_check(NULL) == false, "null must return false");
    TEST_END();
}

static void test_boxed_int_returns_true(void) {
    TEST_BEGIN("boxed int should be matchable");
    void* boxed = reml_box_i64(42);
    ASSERT_TRUE(boxed != NULL, "boxed int allocation failed");
    ASSERT_TRUE(reml_match_check(boxed) == true, "boxed int must return true");
    dec_ref(boxed);
    TEST_END();
}

static void test_invalid_tuple_shape_returns_false(void) {
    TEST_BEGIN("tuple with null items and len>0 should be mismatch");
    reml_tuple_t* tuple = (reml_tuple_t*)mem_alloc(sizeof(reml_tuple_t));
    ASSERT_TRUE(tuple != NULL, "tuple allocation failed");
    reml_set_type_tag(tuple, REML_TAG_TUPLE);
    tuple->len = 1;
    tuple->items = NULL;
    ASSERT_TRUE(reml_match_check(tuple) == false, "invalid tuple shape must return false");
    dec_ref(tuple);
    TEST_END();
}

static void test_nested_tuple_returns_true(void) {
    TEST_BEGIN("tuple containing boxed values should be matchable");
    void* items[2];
    items[0] = reml_box_i64(1);
    items[1] = reml_box_bool(1);
    ASSERT_TRUE(items[0] != NULL && items[1] != NULL, "boxed values failed");

    void* tuple = reml_tuple_from(2, items);
    ASSERT_TRUE(tuple != NULL, "tuple creation failed");
    ASSERT_TRUE(reml_match_check(tuple) == true, "valid tuple should return true");

    dec_ref(tuple);
    dec_ref(items[0]);
    dec_ref(items[1]);
    TEST_END();
}

/** Writes the table of the pattern `a\0b`. */
static void fill_pattern_table(unsigned char table[294]) {
    enum { TRANSITIONS = 260, WIDTH = 4 };
    enum { ACCEPTED = 1, START = 1 + WIDTH, AFTER_A = 1 + 2 * WIDTH, AFTER_NUL = 1 + 3 * WIDTH };
    memset(table, 0, 294);
    table[0] = START;
    table[2] = ACCEPTED + WIDTH;
    table[4 + 'a'] = 1;
    table[4 + '\0'] = 2;
    table[4 + 'b'] = 3;
    table[TRANSITIONS + 2 * (START + 1)] = AFTER_A;
    table[TRANSITIONS + 2 * (AFTER_A + 2)] = AFTER_NUL;
    table[TRANSITIONS + 2 * (AFTER_NUL + 3)] = ACCEPTED;
}

static void test_pattern_table_matches_the_whole_input(void) {
    TEST_BEGIN("正規表現の表による全体一致とバイト長");
    const char bytes[] = {'a', '\0', 'b', 'b'};
    unsigned char table[294];
    fill_pattern_table(table);
    ASSERT_TRUE(reml_pattern_table_match(bytes, 3, table), "埋め込み NUL を含む全体一致");
    ASSERT_TRUE(!reml_pattern_table_match(bytes, 1, table), "途中までの入力は不一致");
    ASSERT_TRUE(!reml_pattern_table_match(bytes, 4, table), "余りのある入力は不一致");
    ASSERT_TRUE(!reml_pattern_table_match(bytes + 2, 1, table), "行き先のない入力は不一致");
    ASSERT_TRUE(!reml_pattern_table_match(NULL, 0, table), "空の入力はデータがなくてもよい");

    void* items[] = {reml_box_i64('a'), reml_box_i64(0), reml_box_i64('b')};
    void* array = reml_array_from(3, items);
    void* prefix = reml_array_from(1, items);
    ASSERT_TRUE(reml_pattern_table_match_boxed(array, table), "箱詰めバイト列を照合");
    ASSERT_TRUE(!reml_pattern_table_match_boxed(prefix, table), "箱詰めバイト列も全体一致");
    ASSERT_TRUE(!reml_pattern_table_match_boxed(items[0], table), "ほかの型は不一致");
    dec_ref(prefix);
    dec_ref(array);
    for (size_t i = 0; i < sizeof(items) / sizeof(items[0]); ++i) {
        dec_ref(items[i]);
    }
    TEST_END();
}

static void test_array_slice_survives_source_release(void) {
    TEST_BEGIN("配列から取り出した中央部分の所有権");
    void* items[] = {reml_box_i64(1), reml_box_i64(42), reml_box_i64(3)};
    void* array = reml_array_from(3, items);
    for (size_t i = 0; i < sizeof(items) / sizeof(items[0]); ++i) {
        dec_ref(items[i]);
    }
    void* slice = reml_array_slice(array, 1, 1);
    void* empty = reml_array_slice(array, 3, 0);
    dec_ref(array);
    ASSERT_TRUE(reml_array_length(slice) == 1, "中央部分の長さは1");
    ASSERT_TRUE(reml_unbox_i64(reml_array_get(slice, 0)) == 42, "元の配列を解放しても参照可能");
    ASSERT_TRUE(reml_array_length(empty) == 0, "中央部分を空にできる");
    dec_ref(empty);
    dec_ref(slice);
    TEST_END();
}

int main(void) {
    printf("==================================================\n");
    printf("Match Check Test Suite\n");
    printf("==================================================\n\n");

    test_null_target_returns_false();
    test_boxed_int_returns_true();
    test_invalid_tuple_shape_returns_false();
    test_nested_tuple_returns_true();
    test_pattern_table_matches_the_whole_input();
    test_array_slice_survives_source_release();

    printf("\n==================================================\n");
    printf("Test Summary: %d/%d passed\n", passed, test_count);
    printf("==================================================\n");

    return (passed == test_count) ? 0 : 1;
}
