#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void *reml_value;
typedef reml_value (*reml_callback)(reml_value, int64_t, reml_value *);

extern reml_value reml_closure_new(reml_value environment, reml_value code);
extern reml_value reml_result_ok_payload(reml_value payload);
extern reml_value reml_result_err_payload(reml_value payload);
extern int64_t reml_unbox_i64(reml_value value);
extern void dec_ref(reml_value value);

extern reml_value reml_official_testing_benchmark_v1(reml_value, reml_value, reml_value);
extern reml_value reml_official_testing_doctest_discover_v1(reml_value, reml_value);
extern reml_value reml_official_testing_doctest_run_v1(reml_value, reml_value);
extern reml_value reml_official_testing_fuzz_target_v1(reml_value, reml_value);
extern reml_value reml_official_testing_property_v1(reml_value, reml_value, reml_value);
extern reml_value reml_official_testing_property_run_v1(reml_value, reml_value);
extern reml_value reml_official_testing_assert_snapshot_v1(reml_value, reml_value, reml_value);
extern bool reml_official_testing_value_release_v1(reml_value);

extern reml_value reml_official_testing_generator_fixture_v1(const int64_t *, size_t);
extern reml_value reml_official_testing_string_fixture_v1(const uint8_t *, size_t);
extern reml_value reml_official_testing_singleton_list_fixture_v1(reml_value);
extern reml_value reml_official_testing_benchmark_context_fixture_v1(size_t, size_t, size_t);
extern reml_value reml_official_testing_test_options_fixture_v1(size_t, size_t, size_t);
extern reml_value reml_official_testing_property_options_fixture_v1(size_t, size_t, size_t, size_t);
extern reml_value reml_official_testing_snapshot_policy_fixture_v1(bool);
extern bool reml_official_testing_result_is_ok_v1(reml_value);
extern reml_value reml_official_testing_result_payload_v1(reml_value);
extern int64_t reml_official_testing_record_int_v1(reml_value, size_t, size_t);
extern size_t reml_official_testing_live_result_count_v1(void);

static int benchmark_calls = 0;
static int property_calls = 0;

static reml_value string_value(const char *value) {
  return reml_official_testing_string_fixture_v1((const uint8_t *)value, strlen(value));
}

static reml_value benchmark_body(reml_value environment, int64_t argc, reml_value *argv) {
  (void)environment;
  if (argc != 1 || argv == NULL || argv[0] == NULL) abort();
  benchmark_calls += 1;
  return NULL;
}

static reml_value property_check(reml_value environment, int64_t argc, reml_value *argv) {
  (void)environment;
  if (argc != 1 || argv == NULL || argv[0] == NULL) abort();
  property_calls += 1;
  if (reml_unbox_i64(argv[0]) >= 2) return reml_result_err_payload(NULL);
  return reml_result_ok_payload(NULL);
}

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "official.testing fixture failure: %s\n", message);
    exit(1);
  }
}

int main(int argc, char **argv) {
  require(argc == 2, "expected doctest path");

  reml_value benchmark_name = string_value("aot-benchmark");
  reml_value benchmark_context = reml_official_testing_benchmark_context_fixture_v1(2, 3, 1000);
  reml_value benchmark_closure = reml_closure_new(NULL, (reml_value)(reml_callback)benchmark_body);
  reml_value benchmark = reml_official_testing_benchmark_v1(benchmark_name, benchmark_context, benchmark_closure);
  require(reml_official_testing_result_is_ok_v1(benchmark), "benchmark result");
  require(benchmark_calls == 5, "benchmark callback count");
  require(reml_official_testing_value_release_v1(benchmark), "benchmark release");

  reml_value path = string_value(argv[1]);
  reml_value paths = reml_official_testing_singleton_list_fixture_v1(path);
  reml_value test_options = reml_official_testing_test_options_fixture_v1(17, 8, 4096);
  reml_value discovered = reml_official_testing_doctest_discover_v1(paths, test_options);
  require(reml_official_testing_result_is_ok_v1(discovered), "doctest discover");
  reml_value tests = reml_official_testing_result_payload_v1(discovered);
  reml_value report = reml_official_testing_doctest_run_v1(tests, test_options);
  require(reml_official_testing_record_int_v1(report, 0, 4) == 1, "doctest discovered count");
  require(reml_official_testing_record_int_v1(report, 1, 4) == 1, "doctest passed count");
  require(reml_official_testing_record_int_v1(report, 2, 4) == 0, "doctest failed count");
  require(reml_official_testing_value_release_v1(report), "doctest report release");
  require(reml_official_testing_value_release_v1(discovered), "doctest discovery release");

  reml_value property_name = string_value("aot-property");
  reml_value property_closure = reml_closure_new(NULL, (reml_value)(reml_callback)property_check);
  reml_value fuzz = reml_official_testing_fuzz_target_v1(property_name, property_closure);
  require(fuzz != NULL, "fuzz target");
  require(reml_official_testing_value_release_v1(fuzz), "fuzz target release");

  const int64_t cases[] = {1, 2, 3, 0};
  reml_value generator = reml_official_testing_generator_fixture_v1(cases, 4);
  reml_value property = reml_official_testing_property_v1(property_name, generator, property_closure);
  require(property != NULL, "property owner");
  reml_value property_options = reml_official_testing_property_options_fixture_v1(29, 3, 2, 1024);
  reml_value property_report = reml_official_testing_property_run_v1(property, property_options);
  require(reml_official_testing_record_int_v1(property_report, 0, 4) == 29, "property seed");
  require(reml_official_testing_record_int_v1(property_report, 1, 4) == 2, "property cases");
  require(reml_official_testing_record_int_v1(property_report, 2, 4) == 2, "property shrinks");
  require(property_calls == 4, "property callback count");
  require(reml_official_testing_value_release_v1(property_report), "property report release");
  require(reml_official_testing_value_release_v1(property), "property owner release");

  reml_value snapshot_name = string_value("official-testing-review-candidate");
  reml_value snapshot_value = string_value("stable snapshot");
  reml_value update = reml_official_testing_snapshot_policy_fixture_v1(true);
  reml_value check = reml_official_testing_snapshot_policy_fixture_v1(false);
  reml_value updated = reml_official_testing_assert_snapshot_v1(snapshot_name, snapshot_value, update);
  require(!reml_official_testing_result_is_ok_v1(updated), "snapshot update needs review configuration");
  require(reml_official_testing_value_release_v1(updated), "snapshot update release");
  reml_value checked = reml_official_testing_assert_snapshot_v1(snapshot_name, snapshot_value, check);
  require(!reml_official_testing_result_is_ok_v1(checked), "snapshot check keeps an absent snapshot absent");
  require(reml_official_testing_value_release_v1(checked), "snapshot check release");

  dec_ref(benchmark_name);
  dec_ref(benchmark_context);
  dec_ref(benchmark_closure);
  dec_ref(path);
  dec_ref(paths);
  dec_ref(test_options);
  dec_ref(property_name);
  dec_ref(property_closure);
  dec_ref(property_options);
  dec_ref(snapshot_name);
  dec_ref(snapshot_value);
  dec_ref(update);
  dec_ref(check);

  require(reml_official_testing_live_result_count_v1() == 0, "owned result balance");
  puts("official.testing AOT fixture: PASS");
  return 0;
}
