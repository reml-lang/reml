#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

typedef void *reml_value;
typedef struct {
  const uint8_t *data;
  int64_t length;
} reml_string_t;
typedef struct {
  int64_t field_count;
  reml_value *values;
} reml_record_t;

extern reml_value reml_adt_new(int32_t, reml_value);
extern bool reml_is_ctor_tag(reml_value, int32_t);
extern reml_value reml_adt_payload(reml_value);
extern int64_t reml_unbox_i64(reml_value);
extern void dec_ref(reml_value);
extern size_t reml_debug_get_alloc_count(void);
extern size_t reml_debug_get_free_count(void);

extern reml_value reml_std_time_convert_timezone_v1(reml_value, reml_value,
                                                     reml_value);
extern reml_value reml_std_time_duration_from_millis(int64_t);
extern reml_value reml_std_time_duration_from_seconds(int64_t);
extern reml_value reml_std_time_format_v1(reml_value, reml_value);
extern reml_value reml_std_time_local(void);
extern reml_value reml_std_time_instant_now_v1(void);
extern reml_value reml_std_time_now(void);
extern reml_value reml_std_time_parse_v1(reml_string_t, reml_value);
extern reml_value reml_std_time_timezone(reml_string_t);

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "std.time test-only third fixture failure: %s\n", message);
    exit(1);
  }
}

static reml_value ok_payload(reml_value result) {
  require(reml_is_ctor_tag(result, 0), "expected Result::Ok");
  return reml_adt_payload(result);
}

static int64_t field_int(reml_value value, size_t index, size_t count) {
  reml_record_t *record = (reml_record_t *)value;
  require(record != NULL && record->field_count == (int64_t)count,
          "record layout");
  return reml_unbox_i64(record->values[index]);
}

static reml_string_t borrowed(const char *text, int64_t length) {
  reml_string_t value = {(const uint8_t *)text, length};
  return value;
}

int main(void) {
  size_t allocations_before = reml_debug_get_alloc_count();
  size_t frees_before = reml_debug_get_free_count();

  reml_value seconds = reml_std_time_duration_from_seconds(-1);
  reml_value millis = reml_std_time_duration_from_millis(-1);
  require(field_int(seconds, 0, 2) == -1 && field_int(seconds, 1, 2) == 0,
          "duration seconds normalization");
  require(field_int(millis, 0, 2) == -1 &&
              field_int(millis, 1, 2) == 999000000,
          "duration millis floor normalization");

  reml_value now_result = reml_std_time_now();
  reml_value now = ok_payload(now_result);
  require(field_int(now, 2, 3) == 0, "wall clock domain");
  reml_value monotonic_result = reml_std_time_instant_now_v1();
  require(field_int(ok_payload(monotonic_result), 1, 2) >= 0,
          "monotonic clock carrier");

  reml_value unix_format = reml_adt_new(1, NULL);
  reml_value formatted = reml_std_time_format_v1(now, unix_format);
  require(reml_is_ctor_tag(formatted, 0), "format succeeds");
  const char sample[] = "1.5";
  reml_value parsed =
      reml_std_time_parse_v1(borrowed(sample, 3), unix_format);
  require(reml_is_ctor_tag(parsed, 0), "parse succeeds");
  require(field_int(ok_payload(parsed), 0, 3) == 1 &&
              field_int(ok_payload(parsed), 1, 3) == 500000000,
          "parse normalized timestamp");

  reml_value utc_result = reml_std_time_timezone(borrowed("UTC", 3));
  reml_value plus_nine_result =
      reml_std_time_timezone(borrowed("UTC+09:00", 9));
  reml_value converted = reml_std_time_convert_timezone_v1(
      ok_payload(parsed), ok_payload(utc_result), ok_payload(plus_nine_result));
  require(reml_is_ctor_tag(converted, 0), "timezone conversion succeeds");
  require(field_int(ok_payload(converted), 0, 3) == 32401,
          "timezone conversion applies offset delta");

  reml_value local = reml_std_time_local();
  require(reml_is_ctor_tag(local, 0) || reml_is_ctor_tag(local, 1),
          "local returns typed Result");
  reml_value invalid_format = reml_adt_new(99, NULL);
  reml_value rejected = reml_std_time_format_v1(now, invalid_format);
  require(reml_is_ctor_tag(rejected, 1), "invalid format returns Diagnostic");
  require(((reml_record_t *)reml_adt_payload(rejected))->field_count == 20,
          "Diagnostic has public 20-field layout");

  dec_ref(rejected);
  dec_ref(invalid_format);
  dec_ref(local);
  dec_ref(converted);
  dec_ref(plus_nine_result);
  dec_ref(utc_result);
  dec_ref(parsed);
  dec_ref(formatted);
  dec_ref(unix_format);
  dec_ref(monotonic_result);
  dec_ref(now_result);
  dec_ref(millis);
  dec_ref(seconds);

  size_t allocations = reml_debug_get_alloc_count() - allocations_before;
  size_t frees = reml_debug_get_free_count() - frees_before;
  require(allocations > 0 && allocations == frees, "owner balance");
  printf("std.time test-only third AOT fixture: PASS allocations=%zu frees=%zu\n",
         allocations, frees);
  return 0;
}
