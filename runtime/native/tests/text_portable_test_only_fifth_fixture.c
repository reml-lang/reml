#include "reml_runtime.h"
#include "reml/stdlib/v3/text.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* `pretty.text` remains the compatible seed provider outside this slice. */
extern void *Pretty_u002Etext(reml_string_t value);

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "portable text test-only fifth fixture failure: %s\n", message);
    exit(1);
  }
}

static bool string_equals(reml_string_t value, const char *expected) {
  size_t length = strlen(expected);
  return value.length == (int64_t)length &&
         (length == 0 ||
          (value.data != NULL && memcmp(value.data, expected, length) == 0));
}

static void *text_doc(const char *value) {
  reml_string_t text = {value, (int64_t)strlen(value)};
  return Pretty_u002Etext(text);
}

int main(void) {
  void *left = text_doc("a");
  void *right = text_doc("b");
  void *softline = reml_std_text_pretty_softline_v1();
  void *tail = reml_std_text_pretty_concat_v1(softline, right);
  void *nested = reml_std_text_pretty_nest_v1(2, tail);
  void *joined = reml_std_text_pretty_concat_v1(left, nested);
  void *grouped = reml_std_text_pretty_group_v1(joined);
  require(left != NULL && right != NULL && grouped != NULL,
          "Doc constructors return owned values");

  reml_string_t wide = reml_std_text_pretty_render_v1(grouped, 10);
  reml_string_t narrow = reml_std_text_pretty_render_v1(grouped, 1);
  require(string_equals(wide, "a b"), "group flattens softline when it fits");
  require(string_equals(narrow, "a\n  b"),
          "group breaks softline and nest indents when it does not fit");

  void *line = reml_std_text_pretty_line_v1();
  void *hard_tail = reml_std_text_pretty_concat_v1(line, right);
  void *hard = reml_std_text_pretty_concat_v1(left, hard_tail);
  reml_string_t hard_rendered = reml_std_text_pretty_render_v1(hard, 80);
  require(string_equals(hard_rendered, "a\nb"), "line always breaks");

  reml_string_t borrowed_still_live = reml_std_text_pretty_render_v1(left, 80);
  require(string_equals(borrowed_still_live, "a"),
          "combinators do not consume borrowed Doc inputs");

  void *printer = reml_std_text_pretty_cst_printer_v1();
  require(printer != NULL, "cst_printer returns an owned nominal token");
  require(reml_std_text_pretty_cst_doc_v1(printer, NULL) == NULL,
          "missing CstNode fails closed");
  require(reml_std_text_pretty_concat_v1(printer, right) == NULL,
          "mismatched Doc owner fails closed");
  reml_string_t invalid = reml_std_text_pretty_render_v1(printer, 80);
  require(invalid.data == NULL && invalid.length == 0,
          "render rejects CstPrinter without reinterpreting payload");

  reml_string_release(wide);
  reml_string_release(narrow);
  reml_string_release(hard_rendered);
  reml_string_release(borrowed_still_live);
  void *owners[] = {left,    right,     softline, tail, nested, joined,
                    grouped, line,      hard_tail, hard, printer};
  for (size_t index = 0; index < sizeof(owners) / sizeof(owners[0]); index++) {
    dec_ref(owners[index]);
  }

  puts("portable text test-only fifth AOT fixture: PASS");
  return 0;
}
