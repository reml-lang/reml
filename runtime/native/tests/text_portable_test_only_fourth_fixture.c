#include "reml_runtime.h"
#include "reml/stdlib/v3/text.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "portable text test-only fourth fixture failure: %s\n", message);
    exit(1);
  }
}

static bool string_equals(reml_string_t value, const char *expected) {
  size_t length = strlen(expected);
  return value.length == (int64_t)length &&
         (length == 0 || (value.data != NULL && memcmp(value.data, expected, length) == 0));
}

static void *literal_pattern(const char *literal) {
  reml_string_t text = {literal, (int64_t)strlen(literal)};
  void *payload = reml_box_string(text);
  void *pattern = reml_adt_new(0, payload);
  dec_ref(payload);
  return pattern;
}

int main(void) {
  reml_string_t empty = reml_std_text_empty_v1();
  require(string_equals(empty, ""), "empty returns owned empty Str");
  reml_string_release(empty);

  void *scalar = reml_box_char(0x754c);
  reml_string_t scalar_text = reml_std_text_from_char_v1(scalar);
  require(string_equals(scalar_text, "\xE7\x95\x8C"), "from_char encodes one Unicode scalar");
  reml_string_release(scalar_text);

  void *not_char = reml_box_i64(0x754c);
  reml_string_t invalid_char = reml_std_text_from_char_v1(not_char);
  require(string_equals(invalid_char, ""), "from_char mismatched carrier fails closed");
  reml_string_release(invalid_char);
  dec_ref(not_char);

  reml_string_t integer = reml_std_text_from_int_v1(-42);
  require(string_equals(integer, "-42"), "from_int uses canonical signed decimal");
  reml_string_release(integer);

  const char text_bytes[] = "A\xF0\x9F\x99\x82" "B";
  reml_string_t text = {text_bytes, (int64_t)(sizeof(text_bytes) - 1)};
  require(reml_std_text_len_v1(text) == 3, "len counts Unicode scalars");
  require(!reml_std_text_is_empty_v1(text), "non-empty text");
  reml_string_t zero = {NULL, 0};
  require(reml_std_text_is_empty_v1(zero), "empty text");

  void *pattern = literal_pattern("\xF0\x9F\x99\x82");
  void *hit = reml_std_text_find_v1(text, pattern);
  require(hit != NULL && reml_unbox_i64(hit) == 1, "find returns UTF-8 byte offset");
  dec_ref(hit);
  dec_ref(pattern);
  pattern = literal_pattern("missing");
  require(reml_std_text_find_v1(text, pattern) == NULL, "find miss is None");
  dec_ref(pattern);
  require(reml_std_text_find_v1(text, scalar) == NULL, "invalid TextPattern fails closed");

  void *stats_result = reml_std_text_log_grapheme_stats_v1(text);
  require(stats_result != NULL && reml_is_ctor_tag(stats_result, 0), "stats returns Ok");
  reml_record_t *stats = (reml_record_t *)reml_adt_payload(stats_result);
  require(stats != NULL && stats->field_count == 15, "GraphemeStats has 15 fields");
  require(reml_unbox_i64(stats->values[0]) == 3, "grapheme count");
  require(reml_unbox_i64(stats->values[1]) == 6, "UTF-8 byte count");
  dec_ref(stats_result);

  const char source_bytes[] = "/// sample\nfn sample() {}";
  reml_string_t source = {source_bytes, (int64_t)(sizeof(source_bytes) - 1)};
  void *extracted = reml_std_text_doc_extract_v1(source);
  require(extracted != NULL && reml_is_ctor_tag(extracted, 0), "doc.extract Ok");
  void *page = reml_adt_payload(extracted);
  void *doctest = reml_std_text_doc_run_doctest_v1(page);
  require(doctest != NULL && reml_is_ctor_tag(doctest, 0), "run_doctest Ok Unit");
  require(reml_adt_payload(doctest) != NULL, "Unit payload is distinct from None");
  dec_ref(doctest);
  dec_ref(extracted);
  require(reml_std_text_doc_run_doctest_v1(scalar) == NULL,
          "mismatched DocPage fails closed");

  dec_ref(scalar);
  puts("portable text test-only fourth AOT fixture: PASS");
  return 0;
}
