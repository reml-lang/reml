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
extern bool reml_unbox_bool(reml_value);
extern reml_value reml_record_from(int64_t, reml_value *);
extern bool reml_is_ctor_tag(reml_value, int32_t);
extern reml_value reml_adt_payload(reml_value);
extern void dec_ref(reml_value);
extern size_t reml_debug_get_alloc_count(void);
extern size_t reml_debug_get_free_count(void);

extern reml_value reml_std_time_add_v1(reml_value, reml_value);
extern reml_value reml_std_time_compare_v1(reml_value, reml_value);
extern reml_value reml_std_time_duration_v1(int64_t, int32_t);
extern reml_value reml_std_time_deadline_after_v1(reml_value);
extern reml_value reml_std_time_deadline_has_expired_v1(reml_value);
extern reml_value reml_std_time_deadline_remaining_v1(reml_value);

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "std.time portable fixture failure: %s\n", message);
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
  reml_value micros_result = reml_std_time_duration_v1(2, 2);
  reml_value micros = ok_payload(micros_result);
  require(field_int(micros, 0, 2) == 0 && field_int(micros, 1, 2) == 2000,
          "microsecond conversion");

  reml_value instant = record2(4, 500);
  reml_value added_result = reml_std_time_add_v1(instant, micros);
  reml_value added = ok_payload(added_result);
  require(field_int(added, 0, 2) == 4 && field_int(added, 1, 2) == 2500,
          "checked instant addition");
  reml_value ordering = reml_std_time_compare_v1(instant, added);
  require(reml_is_ctor_tag(ordering, 0), "Ordering::Less");

  reml_value zero = record2(0, 0);
  reml_value deadline_result = reml_std_time_deadline_after_v1(zero);
  reml_value deadline = ok_payload(deadline_result);
  reml_value expired_result = reml_std_time_deadline_has_expired_v1(deadline);
  require(reml_unbox_bool(ok_payload(expired_result)), "zero deadline expired");
  reml_value remaining_result = reml_std_time_deadline_remaining_v1(deadline);
  reml_value remaining = ok_payload(remaining_result);
  require(field_int(remaining, 0, 2) == 0 && field_int(remaining, 1, 2) == 0,
          "remaining saturates at zero");

  reml_value negative = record2(-1, 0);
  reml_value rejected = reml_std_time_deadline_after_v1(negative);
  require(reml_is_ctor_tag(rejected, 1), "negative deadline rejected");
  reml_value invalid_unit = reml_std_time_duration_v1(1, 99);
  require(reml_is_ctor_tag(invalid_unit, 1), "unknown unit rejected");

  dec_ref(invalid_unit);
  dec_ref(rejected);
  dec_ref(negative);
  dec_ref(remaining_result);
  dec_ref(expired_result);
  dec_ref(deadline_result);
  dec_ref(zero);
  dec_ref(ordering);
  dec_ref(added_result);
  dec_ref(instant);
  dec_ref(micros_result);
  size_t allocations = reml_debug_get_alloc_count() - allocations_before;
  size_t frees = reml_debug_get_free_count() - frees_before;
  require(allocations > 0 && allocations == frees, "owner balance");
  printf("std.time portable AOT fixture: PASS allocations=%zu frees=%zu\n",
         allocations, frees);
  return 0;
}
