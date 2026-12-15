#include "reml_runtime.h"
#include "reml/stdlib/v3/text.h"

#include <stdio.h>
#include <stdlib.h>

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "portable text test-only second fixture failure: %s\n", message);
    exit(1);
  }
}

static void require_byte(void *value, int64_t index, int64_t expected,
                         const char *message) {
  reml_array_t *array = (reml_array_t *)value;
  require(array != NULL && index >= 0 && index < array->len, message);
  require(reml_unbox_i64(array->items[index]) == expected, message);
}

int main(void) {
  uint8_t source[] = {'R', 'e', 'm', 'l'};
  reml_string_t borrowed = {source, 4};
  void *bytes = reml_std_text_utf8_encode_v1(borrowed);
  source[0] = 'X';
  require_byte(bytes, 0, 'R', "from_slice must return an independent copy");
  require_byte(bytes, 3, 'l', "from_slice exact bytes");
  dec_ref(bytes);

  void *ascii = reml_box_char('A');
  void *lambda = reml_box_char(0x03bb);
  void *deseret = reml_box_char(0x10400);
  void *arabic_digit = reml_box_char(0x0663);
  void *roman_twelve = reml_box_char(0x216b);
  void *punctuation = reml_box_char(0x3002);
  void *symbol = reml_box_char(0x2713);
  void *whitespace = reml_box_char(0x3000);
  void *non_char = reml_box_i64('A');

  require(reml_std_text_char_is_alphabetic_v1(ascii), "ASCII alphabetic");
  require(reml_std_text_char_is_alphabetic_v1(lambda), "non-ASCII alphabetic");
  require(reml_std_text_char_is_alphabetic_v1(deseret), "supplementary alphabetic");
  require(reml_std_text_char_is_alphanumeric_v1(arabic_digit), "Unicode alphanumeric");
  require(reml_std_text_char_is_digit_v1(arabic_digit), "Nd digit");
  require(!reml_std_text_char_is_digit_v1(roman_twelve), "numeric is not necessarily Nd");
  require(reml_std_text_char_is_numeric_v1(roman_twelve), "Unicode numeric N-star");
  require(reml_std_text_char_is_punctuation_v1(punctuation), "Unicode punctuation");
  require(reml_std_text_char_is_symbol_v1(symbol), "Unicode symbol");
  require(reml_std_text_char_is_whitespace_v1(whitespace), "Unicode White_Space");
  require(!reml_std_text_char_is_alphabetic_v1(non_char), "non-Char fails closed");
  require(!reml_std_text_char_is_numeric_v1(NULL), "null Char fails closed");

  dec_ref(ascii);
  dec_ref(lambda);
  dec_ref(deseret);
  dec_ref(arabic_digit);
  dec_ref(roman_twelve);
  dec_ref(punctuation);
  dec_ref(symbol);
  dec_ref(whitespace);
  dec_ref(non_char);

  puts("portable text test-only second AOT fixture: PASS");
  return 0;
}
