#include "reml_runtime.h"
#include "reml/stdlib/v3/text.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static reml_string_t borrowed_bytes(const uint8_t *data, size_t length) {
  reml_string_t result = {data, (int64_t)length};
  return result;
}

static reml_string_t borrowed(const char *value) {
  return borrowed_bytes((const uint8_t *)value, strlen(value));
}

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "portable text third fixture failure: %s\n", message);
    exit(1);
  }
}

static bool string_equals(reml_string_t actual, const char *expected) {
  size_t length = strlen(expected);
  return actual.length == (int64_t)length &&
         (length == 0 || memcmp(actual.data, expected, length) == 0);
}

static void *boxed_bytes(const uint8_t *data, size_t length) {
  return reml_box_string(borrowed_bytes(data, length));
}

static void *limits(int64_t max_output, int64_t max_chunk) {
  void *fields[] = {reml_box_i64(max_output), reml_box_i64(max_chunk)};
  void *result = reml_record_from(2, fields);
  dec_ref(fields[0]);
  dec_ref(fields[1]);
  return result;
}

static void require_ok_string(void *result, const char *expected,
                              const char *message) {
  require(reml_is_ctor_Ok(result), message);
  require(string_equals(reml_unbox_string(reml_adt_payload(result)), expected),
          message);
}

int main(void) {
  const uint8_t malformed[] = {'a', 0xff, 'b'};
  void *malformed_bytes = boxed_bytes(malformed, sizeof(malformed));
  reml_string_t lossy = reml_std_text_utf8_decode_lossy_v1(malformed_bytes);
  require(string_equals(lossy, "a\xEF\xBF\xBD" "b"), "lossy replacement");
  reml_string_release(lossy);
  dec_ref(malformed_bytes);

  void *encoded = reml_std_text_utf8_encode_v1(borrowed("A\xF0\x9F\x99\x82"));
  reml_array_t *encoded_array = (reml_array_t *)encoded;
  const uint8_t expected_encoded[] = {'A', 0xf0, 0x9f, 0x99, 0x82};
  require(encoded_array != NULL && encoded_array->len == 5, "encode length");
  for (int64_t index = 0; index < encoded_array->len; index += 1) {
    require(reml_unbox_i64(encoded_array->items[index]) == expected_encoded[index],
            "encode byte");
  }
  dec_ref(encoded);

  void *stream_limits = limits(32, 8);
  void *decoder = reml_std_text_utf8_decoder_v1(stream_limits);
  require(decoder != NULL, "decoder owner");
  const uint8_t first_chunk[] = {0xf0, 0x9f};
  const uint8_t second_chunk[] = {0x99, 0x82};
  void *first_bytes = boxed_bytes(first_chunk, sizeof(first_chunk));
  void *first = reml_std_text_utf8_feed_v1(decoder, first_bytes);
  require_ok_string(first, "", "incomplete prefix");
  void *second_bytes = boxed_bytes(second_chunk, sizeof(second_chunk));
  void *second = reml_std_text_utf8_feed_v1(decoder, second_bytes);
  require_ok_string(second, "\xF0\x9F\x99\x82", "completed scalar");
  void *finished = reml_std_text_utf8_finish_v1(decoder);
  require_ok_string(finished, "", "finish success");
  void *double_finish = reml_std_text_utf8_finish_v1(decoder);
  require(reml_is_ctor_Err(double_finish), "double finish fails");
  dec_ref(double_finish);
  dec_ref(finished);
  dec_ref(second);
  dec_ref(second_bytes);
  dec_ref(first);
  dec_ref(first_bytes);
  dec_ref(decoder);
  dec_ref(stream_limits);

  void *invalid_limits = limits(32, 8);
  void *invalid_decoder = reml_std_text_utf8_decoder_v1(invalid_limits);
  const uint8_t invalid_chunk[] = {'x', 0xff};
  void *invalid_bytes = boxed_bytes(invalid_chunk, sizeof(invalid_chunk));
  void *invalid = reml_std_text_utf8_feed_v1(invalid_decoder, invalid_bytes);
  require(reml_is_ctor_Err(invalid), "invalid UTF-8 fails");
  reml_record_t *error = (reml_record_t *)reml_adt_payload(invalid);
  require(error != NULL && error->field_count == 4, "UnicodeError record");
  require(reml_unbox_i64(error->values[2]) == 1, "absolute invalid offset");
  void *stale = reml_std_text_utf8_finish_v1(invalid_decoder);
  require(reml_is_ctor_Err(stale), "failed decoder is terminal");
  dec_ref(stale);
  dec_ref(invalid);
  dec_ref(invalid_bytes);
  dec_ref(invalid_decoder);
  dec_ref(invalid_limits);

  void *bounded_limits = limits(2, 2);
  void *bounded_decoder = reml_std_text_utf8_decoder_v1(bounded_limits);
  void *oversized_bytes = boxed_bytes((const uint8_t *)"abc", 3);
  void *oversized = reml_std_text_utf8_feed_v1(bounded_decoder, oversized_bytes);
  require(reml_is_ctor_Err(oversized), "chunk limit fails");
  void *bounded_stale = reml_std_text_utf8_finish_v1(bounded_decoder);
  require(reml_is_ctor_Err(bounded_stale), "limit failure is terminal");
  dec_ref(bounded_stale);
  dec_ref(oversized);
  dec_ref(oversized_bytes);
  dec_ref(bounded_decoder);
  dec_ref(bounded_limits);

  puts("portable text third AOT fixture: PASS");
  return 0;
}
