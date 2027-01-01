/**
 * test_parse_stub.c - Tests for the minimal native std.parse implementation.
 */

#include "../include/reml_parse.h"

#include <assert.h>
#include <stdio.h>
#include <string.h>

static int test_count = 0;
static int passed = 0;

#define TEST_BEGIN(name)                               \
    do {                                               \
        test_count++;                                  \
        printf("[TEST %d] %s ... ", test_count, name);\
        fflush(stdout);                                \
    } while (0)

#define TEST_END()             \
    do {                       \
        printf("OK\n");        \
        passed++;              \
    } while (0)

static reml_string_t make_str(const char* text) {
    reml_string_t value;
    value.data = text;
    value.length = (int64_t)strlen(text);
    return value;
}

static void test_symbol_success_and_failure(void) {
    TEST_BEGIN("symbol parser consumes matching input");

    reml_std_parse_parser_t* parser = reml_std_parse_symbol(NULL, &(reml_string_t){.data = "abc", .length = 3});
    reml_string_t input_ok = make_str("abc");
    reml_std_parse_result_t ok = reml_std_parse_run(parser, &input_ok, reml_std_parse_run_config_default());
    assert(ok.value != NULL);
    assert(ok.diagnostics == NULL);

    reml_string_t input_ng = make_str("abx");
    reml_std_parse_result_t ng = reml_std_parse_run(parser, &input_ng, reml_std_parse_run_config_default());
    assert(ng.value == NULL);
    reml_string_t msg = reml_std_parse_diagnostics_first_message(ng);
    assert(msg.length > 0);
    reml_std_parse_error_release((reml_std_parse_error_t*)ng.diagnostics);

    reml_std_parse_parser_release(parser);
    TEST_END();
}

static void test_then_map_pipeline(void) {
    TEST_BEGIN("then/map parser composes and succeeds");

    reml_std_parse_parser_t* space = reml_std_parse_whitespace_v1();
    reml_std_parse_parser_t* symbol = reml_std_parse_symbol(space, &(reml_string_t){.data = "token", .length = 5});
    reml_std_parse_parser_t* mapped = reml_std_parse_map(symbol, NULL);
    reml_std_parse_parser_t* ok = reml_std_parse_ok();
    reml_std_parse_parser_t* seq = reml_std_parse_then(ok, mapped);

    reml_string_t input = make_str("   token");
    reml_std_parse_result_t result = reml_std_parse_run(seq, &input, reml_std_parse_run_config_default());
    assert(result.value != NULL);
    assert(result.diagnostics == NULL);

    reml_std_parse_parser_release(seq);
    reml_std_parse_parser_release(ok);
    reml_std_parse_parser_release(mapped);
    reml_std_parse_parser_release(symbol);
    reml_std_parse_parser_release(space);
    TEST_END();
}

static void test_fail_produces_diagnostics(void) {
    TEST_BEGIN("fail parser returns diagnostics message");

    reml_string_t fail_message = make_str("expected identifier");
    reml_std_parse_parser_t* fail = reml_std_parse_fail(&fail_message);
    reml_string_t input = make_str("x");
    reml_std_parse_result_t result = reml_std_parse_run(fail, &input, reml_std_parse_run_config_default());

    assert(result.value == NULL);
    reml_string_t message = reml_std_parse_diagnostics_first_message(result);
    assert(message.length == fail_message.length);
    assert(strncmp(message.data, fail_message.data, (size_t)message.length) == 0);

    reml_std_parse_error_release((reml_std_parse_error_t*)result.diagnostics);
    reml_std_parse_parser_release(fail);
    TEST_END();
}

int main(void) {
    printf("==================================================\n");
    printf("Parse Stub Test Suite\n");
    printf("==================================================\n\n");

    test_symbol_success_and_failure();
    test_then_map_pipeline();
    test_fail_produces_diagnostics();

    printf("\n==================================================\n");
    printf("Test Summary: %d/%d passed\n", passed, test_count);
    printf("==================================================\n");

    return (passed == test_count) ? 0 : 1;
}
