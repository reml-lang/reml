#include "reml_runtime.h"
#include "reml/stdlib/v3/text.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern reml_string_t Pretty_u002Erender(void *doc, int64_t width);
extern void *RegexOptions_u002Edefault(void);
extern void *RegexRunMode_u002Edefault(void);
extern void *Regex_u002Ecompile(reml_string_t pattern, void *options);

static int predicate_calls = 0;

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "portable text test-only sixth fixture failure: %s\n",
            message);
    exit(1);
  }
}

static reml_string_t text(const char *value) {
  reml_string_t result = {value, (int64_t)strlen(value)};
  return result;
}

static bool string_equals(reml_string_t value, const char *expected) {
  size_t length = strlen(expected);
  return value.length == (int64_t)length &&
         (length == 0 ||
          (value.data != NULL && memcmp(value.data, expected, length) == 0));
}

static void *alphabetic(void *env, int64_t argc, void **argv) {
  (void)env;
  require(argc == 1, "predicate arity");
  predicate_calls += 1;
  reml_char_t scalar = reml_unbox_char(argv[0]);
  bool accepted = (scalar >= 'A' && scalar <= 'Z') ||
                  (scalar >= 'a' && scalar <= 'z') || scalar == 0x754c;
  return reml_box_bool((uint8_t)accepted);
}

int main(void) {
  void *doc = reml_std_text_pretty_text_v1(text("hello"));
  require(doc != NULL, "pretty.text returns an owned Doc");
  reml_string_t rendered = Pretty_u002Erender(doc, 80);
  require(string_equals(rendered, "hello"), "pretty.text content renders");

  void *literal_payload = reml_box_string(text("🙂"));
  void *literal = reml_adt_new(0, literal_payload);
  dec_ref(literal_payload);
  void *replaced = reml_std_text_replace_v1(text("a🙂b"), literal, text("!"));
  require(reml_is_ctor_Ok(replaced), "replace returns Ok for literal pattern");
  require(string_equals(reml_unbox_string(reml_ctor_payload_Ok(replaced)),
                        "a!b"),
          "replace returns the expected owned string graph");
  void *invalid_replace =
      reml_std_text_replace_v1(text("a"), doc, text("b"));
  require(reml_is_ctor_Err(invalid_replace),
          "replace rejects a mismatched borrowed pattern owner");

  void *bounds[] = {reml_box_u64(5), reml_box_u64(0)};
  void *range = reml_record_from(2, bounds);
  dec_ref(bounds[1]);
  bounds[1] = reml_box_u64(2);
  void *invalid_range = reml_record_from(2, bounds);
  dec_ref(bounds[1]);
  dec_ref(bounds[0]);
  void *prefix = reml_std_text_slice_by_byte_checked_v2(text("A🙂B"), range);
  void *suffix = reml_std_text_slice_from_byte_checked_v2(text("A🙂B"), 5);
  void *empty = reml_std_text_slice_from_byte_checked_v2(text("A🙂B"), 6);
  void *invalid_boundary =
      reml_std_text_slice_by_byte_checked_v2(text("A🙂B"), invalid_range);
  require(reml_is_ctor_Ok(prefix) &&
              string_equals(reml_unbox_string(reml_ctor_payload_Ok(prefix)), "A🙂"),
          "slice uses validated byte ranges");
  require(reml_is_ctor_Ok(suffix) &&
              string_equals(reml_unbox_string(reml_ctor_payload_Ok(suffix)), "B"),
          "slice_from uses byte boundaries");
  require(reml_is_ctor_Ok(empty) &&
              string_equals(reml_unbox_string(reml_ctor_payload_Ok(empty)), ""),
          "a range at the end returns an empty owned string");
  require(reml_is_ctor_Err(invalid_boundary), "invalid UTF-8 boundary returns Err");
  reml_record_t *boundary_error = reml_ctor_payload_Err(invalid_boundary);
  require(boundary_error != NULL && boundary_error->field_count == 2 &&
              reml_is_ctor_tag(boundary_error->values[0], 2) &&
              reml_unbox_i64(boundary_error->values[1]) == 2,
          "the error identifies the original byte inside the scalar");
  require(reml_std_text_starts_with_v1(text("A🙂B"), text("A🙂")),
          "starts_with compares Unicode text");

  void *words = reml_std_text_split_whitespace_v1(text("alpha beta"));
  reml_list_node_t *first = (reml_list_node_t *)words;
  require(first != NULL && first->tail != NULL && first->tail->tail == NULL,
          "split_whitespace returns two owned list elements");
  require(string_equals(reml_unbox_string(first->head), "alpha") &&
              string_equals(reml_unbox_string(first->tail->head), "beta"),
          "split_whitespace preserves tokens");

  void *predicate = reml_closure_new(NULL, (void *)alphabetic);
  predicate_calls = 0;
  require(reml_std_text_string_all_v1(text("Ab界"), predicate),
          "string.all accepts all matching scalars");
  require(predicate_calls == 3, "string.all visits each scalar once");
  predicate_calls = 0;
  require(!reml_std_text_string_all_v1(text("A1Z"), predicate),
          "string.all rejects the first mismatch");
  require(predicate_calls == 2, "string.all short-circuits left-to-right");
  require(!reml_std_text_string_all_v1(text(""), NULL),
          "missing predicate fails closed");

  void *options = RegexOptions_u002Edefault();
  void *compiled = Regex_u002Ecompile(text("a+"), options);
  require(reml_is_ctor_Ok(compiled), "regex factory compiles fixture pattern");
  void *handle = reml_ctor_payload_Ok(compiled);
  void *mode = RegexRunMode_u002Edefault();
  void *matched = reml_std_text_regex_run_v1(handle, text("caa"), mode);
  require(matched != NULL, "regex.run returns an owned RegexMatch graph");
  reml_record_t *match = (reml_record_t *)matched;
  require(match->field_count == 4, "RegexMatch has four internal graph fields");
  reml_list_node_t *spans = (reml_list_node_t *)match->values[0];
  require(spans != NULL && spans->tail == NULL,
          "regex.run records one match span");
  reml_record_t *span = (reml_record_t *)spans->head;
  require(span->field_count == 2 && reml_unbox_i64(span->values[0]) == 1 &&
              reml_unbox_i64(span->values[1]) == 3,
          "regex.run span uses byte offsets");

  reml_string_release(rendered);
  void *owners[] = {doc, literal, replaced, invalid_replace, words, predicate,
                    matched, compiled, options, mode, range, invalid_range,
                    prefix, suffix, empty, invalid_boundary};
  for (size_t index = 0; index < sizeof(owners) / sizeof(owners[0]); index++) {
    dec_ref(owners[index]);
  }

  /* run borrows the typed handle. Release the successful Result and default owner using ordinary reference counting. */
  puts("portable text test-only sixth AOT fixture: PASS");
  return 0;
}
