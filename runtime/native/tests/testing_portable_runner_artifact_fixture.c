#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef void *reml_value;
typedef reml_value (*reml_callback)(reml_value, int64_t, reml_value *);
typedef struct {
  const uint8_t *data;
  int64_t length;
} reml_string_t;

extern reml_value reml_closure_new(reml_value, reml_value);
extern reml_value reml_result_ok_payload(reml_value);
extern void dec_ref(reml_value);

extern reml_value reml_std_testing_fixture_seeded_random_v1(reml_value, uint64_t);
extern reml_value reml_std_testing_fixture_temp_dir_v1(reml_value);
extern reml_value reml_std_testing_fixture_use_v1(reml_value, reml_value);
extern reml_value reml_std_testing_fixture_cleanup_v1(reml_value);
extern reml_value reml_std_testing_test_v1(reml_string_t, reml_value);
extern reml_value reml_std_testing_group_v1(reml_string_t, reml_value);
extern reml_value reml_std_testing_skip_v1(reml_string_t);
extern reml_value reml_std_testing_run_v1(reml_value, reml_value);
extern reml_value reml_std_testing_render_v1(reml_value, uint32_t);
extern reml_value reml_std_testing_assert_v1(bool, reml_string_t);
extern void reml_std_testing_group_release_v1(reml_value);

extern reml_value reml_std_testing_context_fixture_v1(uint64_t, size_t, uint64_t);
extern reml_value reml_std_testing_options_fixture_v1(uint64_t, size_t, size_t, uint64_t);
extern reml_value reml_std_testing_test_list_fixture_v1(reml_value, reml_value, reml_value);
extern reml_value reml_std_testing_result_take_ok_fixture_v1(reml_value);
extern bool reml_std_testing_result_is_ok_fixture_v1(reml_value);
extern uint64_t reml_std_testing_random_draw_fixture_v1(reml_value);
extern bool reml_std_testing_temp_dir_exists_fixture_v1(reml_value);
extern bool reml_std_testing_report_counts_fixture_v1(
    reml_value, size_t, size_t, size_t, size_t);
extern bool reml_std_testing_render_matches_fixture_v1(
    reml_value, uint32_t, reml_string_t);
extern size_t reml_std_testing_live_fixture_count_v1(void);
extern size_t reml_std_testing_live_runner_owner_count_v1(void);

static int use_calls = 0;
static int body_calls = 0;

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "std.testing runner fixture failure: %s\n", message);
    exit(1);
  }
}

static reml_value ok_callback(reml_value environment, int64_t argc, reml_value *argv) {
  (void)environment;
  require(argc == 1 && argv != NULL, "ok callback args");
  body_calls += 1;
  return reml_result_ok_payload(NULL);
}

static reml_value failure_callback(reml_value environment, int64_t argc, reml_value *argv) {
  (void)environment;
  require(argc == 1 && argv != NULL, "failure callback args");
  body_calls += 1;
  const reml_string_t message = {(const uint8_t *)"expected failure", 16};
  return reml_std_testing_assert_v1(false, message);
}

static reml_value skip_callback(reml_value environment, int64_t argc, reml_value *argv) {
  (void)environment;
  require(argc == 1 && argv != NULL, "skip callback args");
  body_calls += 1;
  const reml_string_t reason = {(const uint8_t *)"not applicable", 14};
  return reml_std_testing_skip_v1(reason);
}

static reml_value use_callback(reml_value environment, int64_t argc, reml_value *argv) {
  (void)environment;
  require(argc == 1 && argv != NULL && argv[0] != NULL, "use callback args");
  use_calls += 1;
  return reml_result_ok_payload(NULL);
}

static reml_string_t text(const char *value, int64_t length) {
  reml_string_t result = {(const uint8_t *)value, length};
  return result;
}

static void release_result(reml_value result, bool expected_ok, const char *message) {
  require(result != NULL, message);
  require(reml_std_testing_result_is_ok_fixture_v1(result) == expected_ok, message);
  dec_ref(result);
}

int main(void) {
  reml_value context = reml_std_testing_context_fixture_v1(17, 4096, 10000);
  require(context != NULL, "context fixture");

  reml_value random_left = reml_std_testing_fixture_seeded_random_v1(context, 91);
  reml_value random_right = reml_std_testing_fixture_seeded_random_v1(context, 91);
  require(random_left != NULL && random_right != NULL, "seeded random fixtures");
  require(reml_std_testing_random_draw_fixture_v1(random_left) ==
              reml_std_testing_random_draw_fixture_v1(random_right),
          "deterministic random draws");
  reml_value use = reml_closure_new(NULL, (reml_value)(reml_callback)use_callback);
  release_result(reml_std_testing_fixture_use_v1(random_left, use), true,
                 "fixture.use success");
  require(use_calls == 1, "fixture.use callback once");
  dec_ref(use);
  release_result(reml_std_testing_fixture_cleanup_v1(random_right), true,
                 "random cleanup");

  reml_value temp_result = reml_std_testing_fixture_temp_dir_v1(context);
  reml_value temp = reml_std_testing_result_take_ok_fixture_v1(temp_result);
  require(temp != NULL && reml_std_testing_temp_dir_exists_fixture_v1(temp),
          "temporary directory exists");
  release_result(reml_std_testing_fixture_cleanup_v1(temp), true, "temp cleanup");

  reml_value group_body = reml_closure_new(NULL, (reml_value)(reml_callback)ok_callback);
  reml_value group_case = reml_std_testing_test_v1(text("group-case", 10), group_body);
  reml_value group_list = reml_std_testing_test_list_fixture_v1(group_case, NULL, NULL);
  reml_value group = reml_std_testing_group_v1(text("group", 5), group_list);
  require(group != NULL, "group owner");
  reml_std_testing_group_release_v1(group);

  reml_value pass_body = reml_closure_new(NULL, (reml_value)(reml_callback)ok_callback);
  reml_value fail_body = reml_closure_new(NULL, (reml_value)(reml_callback)failure_callback);
  reml_value skip_body = reml_closure_new(NULL, (reml_value)(reml_callback)skip_callback);
  reml_value pass_case = reml_std_testing_test_v1(text("pass", 4), pass_body);
  reml_value fail_case = reml_std_testing_test_v1(text("fail", 4), fail_body);
  reml_value skip_case = reml_std_testing_test_v1(text("skip", 4), skip_body);
  reml_value tests = reml_std_testing_test_list_fixture_v1(pass_case, fail_case, skip_case);
  reml_value options = reml_std_testing_options_fixture_v1(23, 3, 4096, 10000);
  reml_value report = reml_std_testing_run_v1(tests, options);
  require(report != NULL, "test report");
  require(body_calls == 3, "group construction does not execute and runner calls three bodies");
  require(reml_std_testing_report_counts_fixture_v1(report, 3, 1, 1, 1),
          "pass failure skip counts");
  require(reml_std_testing_render_matches_fixture_v1(
              report, 0, text("tests: 3; passed: 1; failed: 1; skipped: 1", 42)),
          "human rendering");
  require(reml_std_testing_render_matches_fixture_v1(
              report, 1,
              text("{\"discovered\":3,\"passed\":1,\"failed\":1,\"skipped\":1}", 50)),
          "json rendering");

  dec_ref(report);
  dec_ref(options);
  dec_ref(context);
  require(reml_std_testing_live_fixture_count_v1() == 0, "fixture owner balance");
  require(reml_std_testing_live_runner_owner_count_v1() == 0, "runner owner balance");
  puts("std.testing portable runner AOT fixture: PASS");
  return 0;
}
