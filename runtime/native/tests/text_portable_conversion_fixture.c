#include "reml_runtime.h"
#include "reml/stdlib/v3/text.h"

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static reml_string_t borrowed(const char *value) {
  reml_string_t result = {(const uint8_t *)value, (int64_t)strlen(value)};
  return result;
}

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "portable text fixture failure: %s\n", message);
    exit(1);
  }
}

static void require_string(reml_string_t actual, const char *expected, const char *message) {
  size_t expected_len = strlen(expected);
  require(actual.length == (int64_t)expected_len, message);
  require(expected_len == 0 || memcmp(actual.data, expected, expected_len) == 0, message);
  reml_string_release(actual);
}

int main(void) {
  require(reml_std_text_contains_v1(borrowed("a\xF0\x9F\x8D\xA3" "b"), borrowed("\xF0\x9F\x8D\xA3")), "UTF-8 contains");
  require(reml_std_text_contains_v1(borrowed("abc"), borrowed("")), "empty contains");
  require(reml_std_text_ends_with_v1(borrowed("a\xF0\x9F\x8D\xA3"), borrowed("\xF0\x9F\x8D\xA3")), "UTF-8 ends_with");

  require_string(reml_std_text_convert_format_bool_v1(true), "true", "format bool");
  require_string(reml_std_text_convert_format_int_v1(INT64_MIN), "-9223372036854775808", "format int");
  require_string(reml_std_text_convert_format_float_v1(-0.0), "-0.0", "format signed zero");
  require_string(reml_std_text_convert_format_float_v1(42.0), "42.0", "format integral float");
  require_string(reml_std_text_convert_format_float_v1(INFINITY), "+Inf", "format infinity");

  void *truth = reml_std_text_convert_parse_bool_v1(borrowed("true"));
  require(reml_is_ctor_tag(truth, 0), "parse bool Ok");
  require(reml_unbox_bool(reml_adt_payload(truth)) != 0, "parse bool payload");
  dec_ref(truth);

  void *integer = reml_std_text_convert_parse_int_v1(borrowed("-42"));
  require(reml_is_ctor_tag(integer, 0), "parse int Ok");
  require(reml_unbox_i64(reml_adt_payload(integer)) == -42, "parse int payload");
  dec_ref(integer);

  void *number = reml_std_text_convert_parse_float_v1(borrowed("1.25"));
  require(reml_is_ctor_tag(number, 0), "parse float Ok");
  require(reml_unbox_float(reml_adt_payload(number)) == 1.25, "parse float payload");
  dec_ref(number);

  void *infinity = reml_std_text_convert_parse_float_v1(borrowed("+Inf"));
  require(reml_is_ctor_tag(infinity, 0), "parse infinity Ok");
  require(reml_unbox_float(reml_adt_payload(infinity)) == INFINITY, "parse infinity payload");
  dec_ref(infinity);

  void *failures[] = {
      reml_std_text_convert_parse_bool_v1(borrowed("True")),
      reml_std_text_convert_parse_int_v1(borrowed("9223372036854775808")),
      reml_std_text_convert_parse_finite_float_v1(borrowed("NaN")),
      reml_std_text_convert_parse_float_v1(borrowed("1e9999")),
      reml_std_text_convert_parse_float_v1(borrowed(" 1.0")),
  };
  for (size_t i = 0; i < sizeof(failures) / sizeof(failures[0]); ++i) {
    require(reml_is_ctor_tag(failures[i], 1), "parse failure Err");
    require(reml_adt_payload(failures[i]) != NULL, "owned ParseError payload");
    dec_ref(failures[i]);
  }

  puts("portable text AOT fixture: PASS");
  return 0;
}
