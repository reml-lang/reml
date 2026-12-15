#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

typedef void *reml_value;
typedef reml_value (*reml_callback)(reml_value, int64_t, reml_value *);
typedef struct {
  const uint8_t *data;
  int64_t length;
} reml_string_t;

extern reml_value reml_box_i64(int64_t);
extern reml_value reml_box_bool(uint8_t);
extern int64_t reml_unbox_i64(reml_value);
extern reml_value reml_closure_new(reml_value, reml_value);
extern reml_value reml_result_err_payload(reml_value);
extern void dec_ref(reml_value);

extern reml_value reml_std_testing_assert_v1(bool, reml_string_t);
extern reml_value reml_std_testing_assert_equal_v1(reml_value, reml_value);
extern reml_value reml_std_testing_assert_error_v1(reml_value);
extern reml_value reml_std_testing_assert_match_v1(reml_value, reml_value);
extern reml_value reml_std_testing_fixture_capture_stdio_v1(reml_value, reml_value);
extern reml_value reml_std_testing_fixture_cleanup_v1(reml_value);
extern reml_value reml_std_testing_fixture_fake_clock_v1(reml_value, reml_value);
extern reml_value reml_std_testing_fixture_fake_network_v1(reml_value);
extern void reml_std_testing_fixture_release_v1(reml_value);

extern reml_value reml_std_testing_context_fixture_v1(uint64_t, size_t, uint64_t);
extern reml_value reml_std_testing_capture_limits_fixture_v1(size_t, size_t);
extern reml_value reml_std_testing_result_take_ok_fixture_v1(reml_value);
extern bool reml_std_testing_result_is_ok_fixture_v1(reml_value);
extern bool reml_std_testing_capture_matches_fixture_v1(
    reml_value, const uint8_t *, size_t, const uint8_t *, size_t, bool, bool);
extern int64_t reml_std_testing_clock_advance_fixture_v1(reml_value, int64_t, int64_t);
extern bool reml_std_testing_network_roundtrip_fixture_v1(
    reml_value, uint64_t, const uint8_t *, size_t, uint64_t);
extern size_t reml_std_testing_live_fixture_count_v1(void);

static int pattern_calls = 0;

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "std.testing fixture failure: %s\n", message);
    exit(1);
  }
}

static reml_value equals_nine(reml_value environment, int64_t argc, reml_value *argv) {
  (void)environment;
  pattern_calls += 1;
  return reml_box_bool(argc == 1 && argv != NULL && reml_unbox_i64(argv[0]) == 9);
}

static void release_result(reml_value result, bool expected_ok, const char *message) {
  require(result != NULL, message);
  require(reml_std_testing_result_is_ok_fixture_v1(result) == expected_ok, message);
  dec_ref(result);
}

int main(void) {
  const reml_string_t message = {(const uint8_t *)"aot assertion", 13};
  release_result(reml_std_testing_assert_v1(true, message), true, "assert success");
  release_result(reml_std_testing_assert_v1(false, message), false, "assert failure");

  reml_value seven_left = reml_box_i64(7);
  reml_value seven_right = reml_box_i64(7);
  release_result(reml_std_testing_assert_equal_v1(seven_left, seven_right), true,
                 "assert_equal structural equality");
  dec_ref(seven_left);
  dec_ref(seven_right);

  reml_value error_payload = reml_box_i64(41);
  reml_value error_input = reml_result_err_payload(error_payload);
  release_result(reml_std_testing_assert_error_v1(error_input), true,
                 "assert_error payload transfer");

  reml_value nine = reml_box_i64(9);
  reml_value pattern = reml_closure_new(NULL, (reml_value)(reml_callback)equals_nine);
  release_result(reml_std_testing_assert_match_v1(nine, pattern), true,
                 "assert_match callback");
  require(pattern_calls == 1, "assert_match callback count");
  dec_ref(nine);
  dec_ref(pattern);

  reml_value context = reml_std_testing_context_fixture_v1(11, 4, 10000);
  reml_value limits = reml_std_testing_capture_limits_fixture_v1(16, 3);
  require(context != NULL && limits != NULL, "capture fixture inputs");
  reml_value capture_result = reml_std_testing_fixture_capture_stdio_v1(context, limits);
  reml_value capture = reml_std_testing_result_take_ok_fixture_v1(capture_result);
  require(capture != NULL, "capture fixture result");
  require(write(STDOUT_FILENO, "abcdef", 6) == 6, "stdout capture write");
  require(write(STDERR_FILENO, "wxyz", 4) == 4, "stderr capture write");
  require(reml_std_testing_capture_matches_fixture_v1(
              capture, (const uint8_t *)"abcd", 4, (const uint8_t *)"wxy", 3, true, true),
          "bounded capture snapshot");
  release_result(reml_std_testing_fixture_cleanup_v1(capture), true, "capture cleanup");
  release_result(reml_std_testing_fixture_cleanup_v1(capture), false,
                 "duplicate capture cleanup rejection");
  dec_ref(context);
  dec_ref(limits);

  reml_value deterministic_context = reml_std_testing_context_fixture_v1(11, 8, 10000);
  reml_value start = reml_box_i64(100);
  reml_value clock = reml_std_testing_fixture_fake_clock_v1(deterministic_context, start);
  require(clock != NULL, "fake clock creation");
  require(reml_std_testing_clock_advance_fixture_v1(clock, 100, 5) == 105,
          "fake clock deterministic advance");
  require(reml_std_testing_clock_advance_fixture_v1(clock, 100, -1) == INT64_MIN,
          "fake clock backward rejection");
  release_result(reml_std_testing_fixture_cleanup_v1(clock), true, "fake clock cleanup");

  reml_value network = reml_std_testing_fixture_fake_network_v1(deterministic_context);
  require(network != NULL, "fake network creation");
  require(reml_std_testing_network_roundtrip_fixture_v1(
              network, 2, (const uint8_t *)"ping", 4, 0x2 ^ 11),
          "fake network seeded roundtrip");
  require(!reml_std_testing_network_roundtrip_fixture_v1(
              network, 2, (const uint8_t *)"payload-too-large", 17, 0x2 ^ 11),
          "fake network payload bound");
  release_result(reml_std_testing_fixture_cleanup_v1(network), true, "fake network cleanup");
  dec_ref(deterministic_context);
  dec_ref(start);

  reml_value expired_context = reml_std_testing_context_fixture_v1(1, 8, 0);
  reml_value expired_limits = reml_std_testing_capture_limits_fixture_v1(8, 8);
  release_result(reml_std_testing_fixture_capture_stdio_v1(expired_context, expired_limits), false,
                 "expired deadline rejection");
  dec_ref(expired_context);
  dec_ref(expired_limits);

  require(reml_std_testing_live_fixture_count_v1() == 0, "unique fixture balance");
  reml_std_testing_fixture_release_v1(NULL);
  puts("std.testing portable AOT fixture: PASS");
  return 0;
}
