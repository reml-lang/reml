#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"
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
    fprintf(stderr, "portable text second fixture failure: %s\n", message);
    exit(1);
  }
}

static bool string_equals(reml_string_t actual, const char *expected) {
  size_t length = strlen(expected);
  return actual.length == (int64_t)length &&
         (length == 0 || memcmp(actual.data, expected, length) == 0);
}

static void require_boxed_string(void *value, const char *expected,
                                 const char *message) {
  require(value != NULL, message);
  require(string_equals(reml_unbox_string(value), expected), message);
}

static void *text_list(const char *const *values, size_t length) {
  void *list = NULL;
  for (size_t index = 0; index < length; index += 1) {
    void *value = reml_box_string(borrowed(values[index]));
    void *next = reml_std_collections_list_push_back(list, value);
    dec_ref(list);
    dec_ref(value);
    list = next;
  }
  return list;
}

static reml_list_node_t *collect_iter(void *iter, void **result_owner) {
  void *result = reml_std_collections_iter_collect_list(iter);
  require(reml_is_ctor_Ok(result), "collect iterator");
  reml_record_t *outcome = (reml_record_t *)reml_adt_payload(result);
  require(outcome != NULL && outcome->field_count == 2, "collect outcome");
  *result_owner = result;
  return (reml_list_node_t *)outcome->values[0];
}

static void require_iter_strings(void *iter, const char *const *expected,
                                 size_t length, const char *message) {
  void *owner = NULL;
  reml_list_node_t *node = collect_iter(iter, &owner);
  for (size_t index = 0; index < length; index += 1) {
    require(node != NULL, message);
    require_boxed_string(node->head, expected[index], message);
    node = node->tail;
  }
  require(node == NULL, message);
  dec_ref(owner);
}

int main(void) {
  const char *join_values[] = {"alpha", "\xCE\xB2", ""};
  void *join_list = text_list(join_values, 3);
  void *join_iter = reml_std_collections_list_to_iter(join_list);
  void *joined = reml_std_text_join_v1(join_iter, borrowed("|"));
  require(reml_is_ctor_Ok(joined), "join Ok");
  require_boxed_string(reml_adt_payload(joined), "alpha|\xCE\xB2|",
                       "join payload");
  dec_ref(joined);
  dec_ref(join_list);

  const char *line_values[] = {"a", "\xCE\xB2"};
  require_iter_strings(reml_std_text_lines_v1(borrowed("a\r\n\xCE\xB2\n")),
                       line_values, 2, "line boundary");
  require_iter_strings(reml_std_text_lines_v1(borrowed("")), NULL, 0,
                       "empty lines");

  const char *split_values[] = {"a", "", "b"};
  require_iter_strings(
      reml_std_text_split_v1(borrowed("a::b"), borrowed(":")), split_values,
      3, "split preserves empty fields");
  const char *scalar_values[] = {"A", "\xF0\x9F\x99\x82"};
  require_iter_strings(
      reml_std_text_split_v1(borrowed("A\xF0\x9F\x99\x82"), borrowed("")),
      scalar_values, 2, "empty separator uses scalar values");

  void *pair = reml_std_text_split_once_v1(borrowed("left::right::tail"),
                                            borrowed("::"));
  require(pair != NULL, "split_once Some");
  require_boxed_string(reml_tuple_get(pair, 0), "left", "split_once left");
  require_boxed_string(reml_tuple_get(pair, 1), "right::tail",
                       "split_once right");
  dec_ref(pair);
  require(reml_std_text_split_once_v1(borrowed("left"), borrowed("::")) ==
              NULL,
          "split_once None");

  reml_string_t trimmed =
      reml_std_text_trim_v1(borrowed("\xE2\x80\x83Stra\xC3\x9F" "e\xE3\x80\x80"));
  require(string_equals(trimmed, "Stra\xC3\x9F" "e"), "Unicode trim");
  reml_string_release(trimmed);

  void *chars = reml_std_text_unicode_chars_v1(
      borrowed("A\xF0\x9F\x99\x82" "e\xCC\x81"));
  void *chars_owner = NULL;
  reml_list_node_t *char_node = collect_iter(chars, &chars_owner);
  const uint32_t expected_chars[] = {'A', 0x1F642, 'e', 0x301};
  for (size_t index = 0; index < 4; index += 1) {
    require(char_node != NULL, "char count");
    require(reml_unbox_char(char_node->head) == expected_chars[index],
            "char scalar");
    char_node = char_node->tail;
  }
  require(char_node == NULL, "char tail");
  dec_ref(chars_owner);

  const char *grapheme_values[] = {"e\xCC\x81",
                                   "\xF0\x9F\x91\xA9\xE2\x80\x8D\xF0\x9F\x92\xBB"};
  require_iter_strings(
      reml_std_text_unicode_graphemes_v1(borrowed(
          "e\xCC\x81\xF0\x9F\x91\xA9\xE2\x80\x8D\xF0\x9F\x92\xBB")),
      grapheme_values, 2, "grapheme clusters");

  void *valid_bytes = reml_box_string(borrowed("A\xF0\x9F\x99\x82"));
  void *decoded = reml_std_text_utf8_decode_v1(valid_bytes);
  require(reml_is_ctor_Ok(decoded), "UTF-8 decode Ok");
  require_boxed_string(reml_adt_payload(decoded), "A\xF0\x9F\x99\x82",
                       "UTF-8 payload");
  dec_ref(decoded);
  dec_ref(valid_bytes);

  const uint8_t invalid_data[] = {'a', 0xFF};
  reml_string_t invalid_view = {invalid_data, 2};
  void *invalid_bytes = reml_box_string(invalid_view);
  void *invalid = reml_std_text_utf8_decode_v1(invalid_bytes);
  require(reml_is_ctor_Err(invalid), "UTF-8 decode Err");
  reml_record_t *error = (reml_record_t *)reml_adt_payload(invalid);
  require(error != NULL && error->field_count == 4, "UnicodeError record");
  require(reml_is_ctor_tag(error->values[0], 0), "InvalidUtf8 kind");
  require(reml_unbox_i64(error->values[2]) == 1, "invalid UTF-8 offset");
  dec_ref(invalid);
  dec_ref(invalid_bytes);

  puts("portable text second AOT fixture: PASS");
  return 0;
}
