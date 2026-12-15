#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef void *reml_value;
typedef struct {
  int64_t field_count;
  reml_value *values;
} reml_record_t;

extern reml_value reml_box_i64(int64_t);
extern int64_t reml_unbox_i64(reml_value);
extern reml_value reml_record_from(int64_t, reml_value *);
extern bool reml_is_ctor_tag(reml_value, int32_t);
extern reml_value reml_adt_payload(reml_value);
extern void dec_ref(reml_value);
extern size_t reml_debug_get_alloc_count(void);
extern size_t reml_debug_get_free_count(void);

extern reml_value reml_std_time_deadline_after_v1(reml_value);
extern reml_value reml_std_time_instant_now_v1(void);
extern reml_value reml_std_time_sleep_v1(reml_value, reml_value);
extern reml_value reml_std_time_sleep_until_v1(reml_value, reml_value);
extern reml_value reml_std_time_testing_advance_v1(reml_value, reml_value);
extern reml_value reml_std_time_testing_fake_clock_v1(reml_value);
extern reml_value reml_std_time_timer_v1(reml_value);
extern reml_value reml_std_time_now(void);

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "std.time portable second fixture failure: %s\n", message);
    exit(1);
  }
}

static reml_value record2(int64_t first, int64_t second) {
  reml_value fields[2] = {reml_box_i64(first), reml_box_i64(second)};
  reml_value record = reml_record_from(2, fields);
  dec_ref(fields[0]);
  dec_ref(fields[1]);
  return record;
}

static int64_t field_int(reml_value value, size_t index, size_t count) {
  reml_record_t *record = (reml_record_t *)value;
  require(record != NULL && record->field_count == (int64_t)count,
          "record layout");
  return reml_unbox_i64(record->values[index]);
}

static reml_value ok_payload(reml_value result) {
  require(reml_is_ctor_tag(result, 0), "expected Result::Ok");
  return reml_adt_payload(result);
}

int main(void) {
  size_t allocations_before = reml_debug_get_alloc_count();
  size_t frees_before = reml_debug_get_free_count();

  reml_value instant_result = reml_std_time_instant_now_v1();
  reml_value instant = ok_payload(instant_result);
  require(field_int(instant, 1, 2) >= 0, "monotonic instant");

  reml_value timestamp_result = reml_std_time_now();
  reml_value timestamp = ok_payload(timestamp_result);
  require(field_int(timestamp, 2, 3) == 0, "wall timestamp domain");

  reml_value fake_result = reml_std_time_testing_fake_clock_v1(instant);
  reml_value fake = ok_payload(fake_result);
  reml_value one = record2(1, 0);
  reml_value advanced = reml_std_time_testing_advance_v1(fake, one);
  require(reml_is_ctor_tag(advanced, 0), "fake clock advance");

  reml_value timer = reml_std_time_timer_v1(one);
  require(reml_is_ctor_tag(timer, 0), "positive timer interval");
  reml_value zero = record2(0, 0);
  reml_value rejected_timer = reml_std_time_timer_v1(zero);
  require(reml_is_ctor_tag(rejected_timer, 1), "zero timer rejected");

  reml_value invalid_sleep = reml_std_time_sleep_v1(zero, NULL);
  require(reml_is_ctor_tag(invalid_sleep, 1), "missing cancellation rejected");
  reml_value deadline_result = reml_std_time_deadline_after_v1(zero);
  reml_value deadline = ok_payload(deadline_result);
  reml_value invalid_sleep_until = reml_std_time_sleep_until_v1(deadline, NULL);
  require(reml_is_ctor_tag(invalid_sleep_until, 1),
          "sleep_until missing cancellation rejected");

  dec_ref(invalid_sleep_until);
  dec_ref(deadline_result);
  dec_ref(invalid_sleep);
  dec_ref(rejected_timer);
  dec_ref(zero);
  dec_ref(timer);
  dec_ref(advanced);
  dec_ref(one);
  dec_ref(fake_result);
  dec_ref(timestamp_result);
  dec_ref(instant_result);

  size_t allocations = reml_debug_get_alloc_count() - allocations_before;
  size_t frees = reml_debug_get_free_count() - frees_before;
  require(allocations > 0 && allocations == frees, "owner balance");
  printf("std.time portable second AOT fixture: PASS allocations=%zu frees=%zu\n",
         allocations, frees);
  return 0;
}
