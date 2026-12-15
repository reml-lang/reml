#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void *reml_value;
typedef struct {
  const uint8_t *data;
  int64_t length;
} reml_string_t;

extern void dec_ref(reml_value);
extern void reml_string_release(reml_string_t);

extern reml_string_t reml_official_time_database_version_v1(reml_value);
extern reml_value reml_official_time_parse_rfc3339_v1(reml_string_t);
extern reml_string_t reml_official_time_format_iso8601_v1(reml_value, reml_value);
extern reml_value reml_official_time_load_zone_v1(reml_string_t, reml_value);
extern reml_value reml_official_time_in_zone_v1(reml_value, reml_value);
extern reml_value reml_official_time_resolve_local_v1(reml_value, reml_value, reml_value);
extern reml_value reml_official_time_to_timestamp_v1(reml_value);
extern bool reml_official_time_value_retain_v1(reml_value);
extern bool reml_official_time_value_release_v1(reml_value);

extern reml_value reml_official_time_enum_fixture_v1(int32_t, int32_t);
extern reml_value reml_official_time_timestamp_fixture_v1(int64_t, int32_t);
extern reml_value reml_official_time_local_fixture_v1(int64_t, int64_t, int64_t, int64_t, int64_t, int64_t, int64_t);
extern bool reml_official_time_result_is_ok_v1(reml_value);
extern reml_value reml_official_time_result_payload_v1(reml_value);
extern int64_t reml_official_time_record_int_v1(reml_value, size_t, size_t);
extern size_t reml_official_time_live_owner_count_v1(void);

static reml_string_t borrowed(const char *value) {
  reml_string_t text = {(const uint8_t *)value, (int64_t)strlen(value)};
  return text;
}

static bool string_equals(reml_string_t value, const char *expected) {
  size_t length = strlen(expected);
  return value.length == (int64_t)length &&
         (length == 0 || memcmp(value.data, expected, length) == 0);
}

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "official.time fixture failure: %s\n", message);
    exit(1);
  }
}

static reml_value enum_value(int32_t tag, int32_t count) {
  reml_value value = reml_official_time_enum_fixture_v1(tag, count);
  require(value != NULL, "enum fixture");
  return value;
}

int main(void) {
  reml_value embedded = enum_value(0, 2);
  reml_string_t embedded_version = reml_official_time_database_version_v1(embedded);
  require(string_equals(embedded_version, "reml-official-time/0.1;embedded-tzdb/minimal-fixed-zone-v1"), "embedded database identity");
  reml_string_release(embedded_version);

  const char *source = "2024-03-10T01:59:59.123456789-05:00";
  reml_value parsed = reml_official_time_parse_rfc3339_v1(borrowed(source));
  require(reml_official_time_result_is_ok_v1(parsed), "strict RFC3339 parse");
  reml_value nanos = enum_value(4, 5);
  reml_string_t formatted = reml_official_time_format_iso8601_v1(
      reml_official_time_result_payload_v1(parsed), nanos);
  require(string_equals(formatted, source), "RFC3339 nanosecond round trip");
  reml_string_release(formatted);
  dec_ref(nanos);
  dec_ref(parsed);

  reml_value missing_offset = reml_official_time_parse_rfc3339_v1(
      borrowed("2024-03-10T01:59:59"));
  require(!reml_official_time_result_is_ok_v1(missing_offset), "offset-required failure");
  dec_ref(missing_offset);
  reml_value excessive_precision = reml_official_time_parse_rfc3339_v1(
      borrowed("2024-03-10T01:59:59.1234567890Z"));
  require(!reml_official_time_result_is_ok_v1(excessive_precision), "precision failure");
  dec_ref(excessive_precision);

  reml_value utc_result = reml_official_time_load_zone_v1(borrowed("UTC"), embedded);
  require(reml_official_time_result_is_ok_v1(utc_result), "embedded UTC lookup");
  reml_value utc = reml_official_time_result_payload_v1(utc_result);
  require(reml_official_time_value_retain_v1(utc), "UTC owner retain");
  dec_ref(utc_result);
  reml_value timestamp = reml_official_time_timestamp_fixture_v1(0, 123456789);
  reml_value zoned = reml_official_time_in_zone_v1(timestamp, utc);
  require(zoned != NULL, "instant to UTC zone");
  reml_value round_trip = reml_official_time_to_timestamp_v1(zoned);
  require(reml_official_time_record_int_v1(round_trip, 0, 2) == 0, "timestamp seconds");
  require(reml_official_time_record_int_v1(round_trip, 1, 2) == 123456789, "timestamp nanos");
  dec_ref(round_trip);
  require(reml_official_time_value_release_v1(zoned), "zoned owner release");
  dec_ref(timestamp);
  require(reml_official_time_value_release_v1(utc), "UTC owner release");

  reml_value absent = reml_official_time_load_zone_v1(
      borrowed("America/New_York"), embedded);
  require(!reml_official_time_result_is_ok_v1(absent), "embedded lookup fail-close");
  dec_ref(absent);

  reml_value system = enum_value(1, 2);
  reml_value traversal = reml_official_time_load_zone_v1(borrowed("../etc/passwd"), system);
  require(!reml_official_time_result_is_ok_v1(traversal), "unsafe zone name failure");
  dec_ref(traversal);
  reml_value ny_result = reml_official_time_load_zone_v1(
      borrowed("America/New_York"), system);
  require(reml_official_time_result_is_ok_v1(ny_result), "system TZif lookup");
  reml_value ny = reml_official_time_result_payload_v1(ny_result);
  require(reml_official_time_value_retain_v1(ny), "New York owner retain");
  dec_ref(ny_result);

  reml_value reject = enum_value(0, 3);
  reml_value earlier_policy = enum_value(1, 3);
  reml_value later_policy = enum_value(2, 3);
  reml_value gap_local = reml_official_time_local_fixture_v1(2024, 3, 10, 2, 30, 0, 0);
  reml_value gap = reml_official_time_resolve_local_v1(gap_local, ny, reject);
  require(!reml_official_time_result_is_ok_v1(gap), "DST gap failure");
  require(reml_official_time_record_int_v1(
              reml_official_time_result_payload_v1(gap), 2, 3) == 0,
          "DST gap candidate count");
  dec_ref(gap);
  dec_ref(gap_local);

  reml_value fold_local = reml_official_time_local_fixture_v1(2024, 11, 3, 1, 30, 0, 0);
  reml_value fold_reject = reml_official_time_resolve_local_v1(fold_local, ny, reject);
  require(!reml_official_time_result_is_ok_v1(fold_reject), "DST fold reject");
  require(reml_official_time_record_int_v1(
              reml_official_time_result_payload_v1(fold_reject), 2, 3) == 2,
          "DST fold candidate count");
  dec_ref(fold_reject);

  reml_value earlier = reml_official_time_resolve_local_v1(fold_local, ny, earlier_policy);
  reml_value later = reml_official_time_resolve_local_v1(fold_local, ny, later_policy);
  require(reml_official_time_result_is_ok_v1(earlier), "DST fold earlier");
  require(reml_official_time_result_is_ok_v1(later), "DST fold later");
  reml_value earlier_timestamp = reml_official_time_to_timestamp_v1(
      reml_official_time_result_payload_v1(earlier));
  reml_value later_timestamp = reml_official_time_to_timestamp_v1(
      reml_official_time_result_payload_v1(later));
  int64_t earlier_seconds = reml_official_time_record_int_v1(earlier_timestamp, 0, 2);
  int64_t later_seconds = reml_official_time_record_int_v1(later_timestamp, 0, 2);
  require(later_seconds - earlier_seconds == 3600, "DST fold ordering");
  dec_ref(earlier_timestamp);
  dec_ref(later_timestamp);
  dec_ref(earlier);
  dec_ref(later);
  dec_ref(fold_local);

  dec_ref(reject);
  dec_ref(earlier_policy);
  dec_ref(later_policy);
  require(reml_official_time_value_release_v1(ny), "New York owner release");
  dec_ref(system);
  dec_ref(embedded);
  require(reml_official_time_live_owner_count_v1() == 0, "owner balance");
  puts("official.time AOT fixture: PASS");
  return 0;
}
