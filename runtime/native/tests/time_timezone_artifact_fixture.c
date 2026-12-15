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

extern bool reml_is_ctor_tag(reml_value, int32_t);
extern reml_value reml_adt_payload(reml_value);
extern void dec_ref(reml_value);
extern size_t reml_debug_get_alloc_count(void);
extern size_t reml_debug_get_free_count(void);
extern reml_value reml_std_time_timezone(reml_string_t);

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "std.time timezone fixture failure: %s\n", message);
    exit(1);
  }
}

static reml_string_t borrowed(const uint8_t *data, int64_t length) {
  reml_string_t value = {data, length};
  return value;
}

static void require_result(reml_value result, bool succeeds,
                           const char *message) {
  require(result != NULL, message);
  require(reml_is_ctor_tag(result, succeeds ? 0 : 1), message);
  reml_value payload = reml_adt_payload(result);
  require(payload != NULL, "Result payload");
  reml_record_t *record = (reml_record_t *)payload;
  require(record->field_count == (succeeds ? 2 : 6), "public payload layout");
  dec_ref(result);
}

int main(void) {
  size_t allocations_before = reml_debug_get_alloc_count();
  size_t frees_before = reml_debug_get_free_count();

  static const uint8_t utc[] = "UTC";
  static const uint8_t fixed[] = "UTC-05:30";
  static const uint8_t unknown[] = "Mars/Olympus";
  static const uint8_t invalid_utf8[] = {0xff, 0xfe};

  require_result(reml_std_time_timezone(borrowed(utc, 3)), true,
                 "UTC succeeds");
  require_result(reml_std_time_timezone(borrowed(fixed, 9)), true,
                 "fixed offset succeeds");
  require_result(reml_std_time_timezone(borrowed(unknown, 12)), false,
                 "unknown zone fails");
  require_result(reml_std_time_timezone(borrowed(invalid_utf8, 2)), false,
                 "invalid UTF-8 fails");
  require_result(reml_std_time_timezone(borrowed(NULL, 1)), false,
                 "null non-empty input fails");
  require_result(reml_std_time_timezone(borrowed(utc, -1)), false,
                 "negative length fails");

  size_t allocations = reml_debug_get_alloc_count() - allocations_before;
  size_t frees = reml_debug_get_free_count() - frees_before;
  require(allocations > 0 && allocations == frees, "owner balance");
  printf("std.time timezone AOT fixture: PASS allocations=%zu frees=%zu\n",
         allocations, frees);
  return 0;
}
