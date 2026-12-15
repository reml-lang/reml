#include "reml_runtime.h"
#include "reml/stdlib/v3/text.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "portable text test-only seventh fixture failure: %s\n",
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

int main(void) {
  require(reml_std_text_string_char_len_v1(text("A🙂é")) == 4,
          "char_len counts Unicode scalars");
  void *scalar = reml_std_text_string_char_at_v1(text("A🙂B"), 1);
  require(scalar != NULL && reml_get_type_tag(scalar) == REML_TAG_CHAR &&
              reml_unbox_char(scalar) == 0x1f642,
          "char_at returns an owned boxed scalar");
  require(reml_std_text_string_char_at_v1(text("A"), -1) == NULL &&
              reml_std_text_string_char_at_v1(text("A"), 1) == NULL,
          "char_at rejects negative and out-of-range indices");

  reml_string_t repeated = reml_std_text_string_repeat_v1(text("界"), 3);
  reml_string_t invalid_repeat = reml_std_text_string_repeat_v1(text("x"), -1);
  require(string_equals(repeated, "界界界"), "repeat preserves scalar content");
  require(invalid_repeat.data == NULL && invalid_repeat.length == 0,
          "negative repeat fails closed");

  reml_string_t middle =
      reml_std_text_string_slice_v1(text("A🙂界B"), 1, 3);
  reml_string_t tail =
      reml_std_text_string_slice_from_v1(text("A🙂界B"), 2);
  reml_string_t invalid_slice =
      reml_std_text_string_slice_v1(text("A"), 1, 0);
  require(string_equals(middle, "🙂界"), "slice uses scalar indices");
  require(string_equals(tail, "界B"), "slice_from uses scalar indices");
  require(invalid_slice.data == NULL && invalid_slice.length == 0,
          "invalid scalar range fails closed");

  reml_string_t lower = reml_std_text_string_to_lowercase_v1(text("İA"));
  reml_string_t upper = reml_std_text_string_to_uppercase_v1(text("ßa"));
  require(string_equals(lower, "i̇a"), "lowercase preserves full mapping expansion");
  require(string_equals(upper, "SSA"), "uppercase preserves full mapping expansion");

  void *registry = reml_std_text_template_filter_registry_empty_v1();
  require(registry != NULL &&
              reml_get_type_tag(registry) == REML_TAG_FOREIGN_OWNER,
          "empty registry returns a managed opaque owner");
  inc_ref(registry);
  dec_ref(registry);
  dec_ref(registry);
  dec_ref(scalar);

  reml_string_t strings[] = {repeated, middle, tail, lower, upper};
  for (size_t index = 0; index < sizeof(strings) / sizeof(strings[0]); index++) {
    reml_string_release(strings[index]);
  }

  puts("portable text test-only seventh AOT fixture: PASS");
  return 0;
}
