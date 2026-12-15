#include "reml_runtime.h"
#include "reml/stdlib/v3/text.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static reml_string_t borrowed(const char *value) {
  reml_string_t result = {(const uint8_t *)value, (int64_t)strlen(value)};
  return result;
}

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "portable text test-only first fixture failure: %s\n", message);
    exit(1);
  }
}

static bool string_equals(reml_string_t actual, const char *expected) {
  size_t length = strlen(expected);
  return actual.length == (int64_t)length &&
         (length == 0 || memcmp(actual.data, expected, length) == 0);
}

static void require_bytes(void *value, const uint8_t *expected, int64_t length,
                          const char *message) {
  reml_array_t *array = (reml_array_t *)value;
  require(array != NULL && array->len == length, message);
  for (int64_t index = 0; index < length; index += 1) {
    require(reml_unbox_i64(array->items[index]) == expected[index], message);
  }
}

int main(void) {
  reml_string_t appended = reml_std_text_append_v1(borrowed("Re"), borrowed("ml\xF0\x9F\x99\x82"));
  require(string_equals(appended, "Reml\xF0\x9F\x99\x82"), "append");
  require(reml_std_text_byte_len_v1(appended) == 8, "UTF-8 byte length");
  reml_string_release(appended);

  const uint8_t expected_text[] = {'m', 'l', 0xf0, 0x9f, 0x99, 0x82};
  void *bytes = reml_std_text_utf8_encode_v1(borrowed("ml\xF0\x9F\x99\x82"));
  require_bytes(bytes, expected_text, 6, "as_bytes");
  void *decoded = reml_std_text_utf8_decode_v1(bytes);
  require(reml_is_ctor_Ok(decoded), "decode_utf8 success");
  require(string_equals(reml_unbox_string(reml_adt_payload(decoded)),
                        "ml\xF0\x9F\x99\x82"),
          "decode_utf8 payload");
  dec_ref(decoded);
  dec_ref(bytes);

  void *builder = reml_std_text_builder_new_v1();
  require(builder != NULL, "builder owner");
  require(reml_std_text_builder_push_str_v1(builder, borrowed("Re")) == NULL,
          "push Unit carrier");
  require(reml_std_text_builder_push_str_v1(builder, borrowed("ml")) == NULL,
          "second push Unit carrier");
  reml_string_t finished = reml_std_text_builder_finish_v1(builder);
  require(string_equals(finished, "Reml"), "builder finish");
  reml_string_release(finished);
  require(reml_std_text_builder_push_str_v1(builder, borrowed("stale")) == NULL,
          "stale push is deterministic no-op");
  reml_string_t double_finish = reml_std_text_builder_finish_v1(builder);
  require(double_finish.length == 0, "double finish is deterministic empty failure");
  reml_string_release(double_finish);
  dec_ref(builder);

  void *values = NULL;
  const int64_t input[] = {0, 127, 255};
  for (size_t index = 0; index < 3; index += 1) {
    void *boxed = reml_box_i64(input[index]);
    values = List_u002Epush_back(values, boxed);
    dec_ref(boxed);
  }
  void *converted = reml_std_text_bytes_from_list_v1(values);
  const uint8_t expected_list[] = {0, 127, 255};
  require(reml_is_ctor_Ok(converted), "from_list success");
  require_bytes(reml_adt_payload(converted), expected_list, 3,
                "from_list payload");
  dec_ref(converted);
  dec_ref(values);

  void *invalid_value = reml_box_i64(256);
  void *invalid_list = List_u002Epush_back(NULL, invalid_value);
  dec_ref(invalid_value);
  void *invalid_range = reml_std_text_bytes_from_list_v1(invalid_list);
  require(reml_is_ctor_Err(invalid_range), "from_list range failure");
  dec_ref(invalid_range);
  dec_ref(invalid_list);

  const uint8_t malformed_payload[] = {'a', 0xff};
  reml_string_t malformed_string = {malformed_payload, 2};
  void *malformed = reml_box_string(malformed_string);
  void *invalid_utf8 = reml_std_text_utf8_decode_v1(malformed);
  require(reml_is_ctor_Err(invalid_utf8), "decode_utf8 failure");
  reml_record_t *error = (reml_record_t *)reml_adt_payload(invalid_utf8);
  require(error != NULL && error->field_count == 4, "UnicodeError record");
  require(reml_unbox_i64(error->values[2]) == 1, "first invalid byte offset");
  dec_ref(invalid_utf8);
  dec_ref(malformed);

  puts("portable text test-only first AOT fixture: PASS");
  return 0;
}
