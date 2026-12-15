#include "reml_runtime.h"
#include "reml/stdlib/v3/text.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "portable text test-only eighth fixture failure: %s\n",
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

static void require_ok_string(void *result, const char *expected,
                              const char *message) {
  require(result != NULL && reml_is_ctor_tag(result, 0), message);
  require(string_equals(reml_unbox_string(reml_adt_payload(result)), expected),
          message);
}

int main(void) {
  require(reml_std_text_unicode_eq_bytes_v1(text("é"), text("é")),
          "byte equality accepts identical UTF-8");
  require(!reml_std_text_unicode_eq_bytes_v1(text("é"), text("é")),
          "byte equality does not normalize");
  require(!reml_std_text_unicode_eq_codepoint_v1(text("é"), text("é")),
          "codepoint equality does not normalize");
  require(reml_std_text_unicode_eq_codepoint_v1(text("👩‍💻"), text("👩‍💻")),
          "codepoint equality preserves a ZWJ sequence");

  require(reml_std_text_unicode_grapheme_display_width_v1(text("A界")) == 3,
          "display width follows the non-CJK profile");
  void *graphemes =
      reml_std_text_unicode_grapheme_graphemes_v1(text("é👩‍💻"));
  require(graphemes != NULL &&
              reml_get_type_tag(graphemes) == REML_TAG_FOREIGN_OWNER,
          "graphemes returns an owned aggregate owner");
  inc_ref(graphemes);
  dec_ref(graphemes);

  void *nfc = reml_adt_new(0, NULL);
  void *normalized =
      reml_std_text_unicode_normalize_v1(text("é"), nfc);
  require_ok_string(normalized, "é", "NFC normalization returns owned Ok Str");
  void *invalid_form =
      reml_std_text_unicode_normalize_v1(text("value"), NULL);
  require(invalid_form != NULL && reml_is_ctor_tag(invalid_form, 1),
          "invalid normalization form returns typed Err");

  void *identifier =
      reml_std_text_unicode_prepare_identifier_v1(text("Reml_2"));
  require_ok_string(identifier, "Reml_2",
                    "identifier preparation accepts NFC input");
  void *non_nfc = reml_std_text_unicode_prepare_identifier_v1(text("é"));
  require(non_nfc != NULL && reml_is_ctor_tag(non_nfc, 1),
          "identifier preparation rejects non-NFC input");
  void *bidi =
      reml_std_text_unicode_prepare_identifier_v1(text("ab\xE2\x80\xAE" "cd"));
  require(bidi != NULL && reml_is_ctor_tag(bidi, 1),
          "identifier preparation rejects forbidden bidi controls");

  void *folded =
      reml_std_text_unicode_to_casefold_v1(text("Straße Ａ"));
  require_ok_string(folded, "strasse a",
                    "casefold follows the documented NFKC simple profile");

  void *owners[] = {graphemes, nfc,        normalized, invalid_form,
                    identifier, non_nfc, bidi,       folded};
  for (size_t index = 0; index < sizeof(owners) / sizeof(owners[0]); index++) {
    dec_ref(owners[index]);
  }

  puts("portable text test-only eighth AOT fixture: PASS");
  return 0;
}
