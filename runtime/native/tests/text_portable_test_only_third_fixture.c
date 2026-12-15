#include "reml_runtime.h"
#include "reml/stdlib/v3/text.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "portable text test-only third fixture failure: %s\n", message);
    exit(1);
  }
}

static bool string_contains(reml_string_t value, const char *needle) {
  size_t length = strlen(needle);
  if (value.data == NULL || value.length < 0 || (size_t)value.length < length) return false;
  for (size_t index = 0; index + length <= (size_t)value.length; ++index) {
    if (memcmp(value.data + index, needle, length) == 0) return true;
  }
  return false;
}

int main(void) {
  void *latin = reml_box_char('A');
  void *lambda = reml_box_char(0x03bb);
  void *combining = reml_box_char(0x0301);
  void *emoji = reml_box_char(0x1f642);
  void *deseret = reml_box_char(0x10400);

  require(reml_std_text_char_is_xid_start_v1(latin), "ASCII XID_Start");
  require(reml_std_text_char_is_xid_start_v1(lambda), "Greek XID_Start");
  require(reml_std_text_char_is_xid_start_v1(deseret), "supplementary XID_Start");
  require(!reml_std_text_char_is_xid_start_v1(combining), "combining mark is not XID_Start");
  require(reml_std_text_char_is_xid_continue_v1(combining), "combining mark is XID_Continue");
  require(!reml_std_text_char_is_xid_continue_v1(emoji), "emoji is not XID_Continue");
  require(reml_std_text_char_utf8_len_v1(latin) == 1, "ASCII UTF-8 length");
  require(reml_std_text_char_utf8_len_v1(lambda) == 2, "Greek UTF-8 length");
  require(reml_std_text_char_utf8_len_v1(emoji) == 4, "emoji UTF-8 length");

  const char text_bytes[] = "A\xF0\x9F\x99\x82\xCE\xB2";
  reml_string_t text = {text_bytes, (int64_t)(sizeof(text_bytes) - 1)};
  void *scalar = reml_std_text_char_at_v1(text, 1);
  require(scalar != NULL && reml_unbox_char(scalar) == 0x1f642, "char_at scalar index");
  require(reml_std_text_char_at_v1(text, -1) == NULL, "char_at negative index");
  require(reml_std_text_char_at_v1(text, 3) == NULL, "char_at out of range");
  dec_ref(scalar);

  const char width_bytes[] = "A\xE7\x95\x8C" "e\xCC\x81";
  reml_string_t width = {width_bytes, (int64_t)(sizeof(width_bytes) - 1)};
  require(reml_std_text_display_width_v1(width) == 4, "Unicode display width");

  const char source_bytes[] = "/// <title>\n/// body & text\nfn sample() {}";
  reml_string_t source = {source_bytes, (int64_t)(sizeof(source_bytes) - 1)};
  void *result = reml_std_text_doc_extract_v1(source);
  require(result != NULL && reml_is_ctor_tag(result, 0), "doc.extract Ok");
  void *page = reml_adt_payload(result);
  require(page != NULL && reml_get_type_tag(page) == REML_TAG_RECORD,
          "DocPage public record owner");
  reml_string_t markdown = reml_std_text_doc_render_markdown_v1(page);
  reml_string_t html = reml_std_text_doc_render_html_v1(page);
  require(string_contains(markdown, "<title>"), "Markdown title");
  require(string_contains(html, "&lt;title&gt;"), "HTML title escaping");
  require(string_contains(html, "body &amp; text"), "HTML body escaping");
  reml_string_release(markdown);
  reml_string_release(html);
  dec_ref(result);

  reml_string_t invalid = reml_std_text_doc_render_html_v1(latin);
  require(invalid.data == NULL && invalid.length == 0, "mismatched DocPage fails closed");

  dec_ref(latin);
  dec_ref(lambda);
  dec_ref(combining);
  dec_ref(emoji);
  dec_ref(deseret);
  puts("portable text test-only third AOT fixture: PASS");
  return 0;
}
