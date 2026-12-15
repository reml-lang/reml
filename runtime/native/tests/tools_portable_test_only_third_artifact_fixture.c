#include "reml_runtime.h"
#include "reml/stdlib/v3/tools.h"

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern void *Test_u002Eat_u002Eoffset(int64_t);
extern void *Test_u002Eexpectation_u002East_span(void *, int64_t, int64_t);
extern void *Test_u002Eexpectation_u002Emetrics(void *, int64_t);

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "std.tools test-only third fixture failure: %s\n", message);
    exit(1);
  }
}

static reml_string_t borrowed(const char *text) {
  reml_string_t value = {(const uint8_t *)text, (int64_t)strlen(text)};
  return value;
}

int main(void) {
  size_t allocations_before = reml_debug_get_alloc_count();
  size_t frees_before = reml_debug_get_free_count();

  require(Test_u002Echeck(true, borrowed("true-case")), "check true");
  require(!Test_u002Echeck(false, borrowed("false-case")), "check false");

  void *matcher = Test_u002Ematcher_u002Eany();
  void *ast = Test_u002Eexpectation_u002East(matcher);
  void *ast_rest = Test_u002Eexpectation_u002East_rest(matcher, borrowed("tail"));
  void *ast_span = Test_u002Eexpectation_u002East_span(matcher, -3, -7);
  void *metrics = Test_u002Eexpectation_u002Emetrics(matcher, -5);
  require(reml_is_ctor_tag(ast, 0), "ast variant");
  require(reml_is_ctor_tag(ast_rest, 2), "ast_rest variant");
  require(reml_is_ctor_tag(ast_span, 3), "ast_span variant");
  require(reml_is_ctor_tag(metrics, 5), "metrics variant");

  void *span_payload = reml_adt_payload(ast_span);
  require(reml_unbox_i64(reml_tuple_get(span_payload, 1)) == -3,
          "negative span start is not clamped");
  require(reml_unbox_i64(reml_tuple_get(span_payload, 2)) == -7,
          "reversed span end is not clamped");
  void *metrics_payload = reml_adt_payload(metrics);
  require(reml_unbox_i64(reml_tuple_get(metrics_payload, 1)) == -5,
          "negative recovery metric is not clamped");

  void *at = Test_u002Eat_u002Eoffset(-11);
  require(reml_unbox_i64(reml_adt_payload(at)) == -11,
          "negative TestAt is not clamped");
  void *none = reml_adt_new(0, NULL);
  void *error_record =
      Test_u002Eerror_expectation(borrowed("parser.expected"), at, none);
  void *error = Test_u002Eexpectation_u002Eerror(error_record);
  require(error_record != NULL && reml_is_ctor_tag(error, 1),
          "error expectation variant");

  void *golden_record = Test_u002Egolden_case(
      borrowed("case"), borrowed("input.reml"), borrowed("expected.ast"),
      borrowed("expected.err"));
  void *golden = Test_u002Eexpectation_u002Egolden(golden_record);
  require(golden_record != NULL && reml_is_ctor_tag(golden, 6),
          "golden expectation variant");

  dec_ref(matcher);
  dec_ref(at);
  dec_ref(none);
  dec_ref(error_record);
  dec_ref(golden_record);

  require(reml_is_ctor_tag(reml_adt_payload(ast), 0),
          "ast retains borrowed matcher");
  require(reml_is_ctor_tag(error, 1), "error retains record");
  require(reml_is_ctor_tag(golden, 6), "golden retains record");

  dec_ref(golden);
  dec_ref(error);
  dec_ref(metrics);
  dec_ref(ast_span);
  dec_ref(ast_rest);
  dec_ref(ast);

  size_t allocations = reml_debug_get_alloc_count() - allocations_before;
  size_t frees = reml_debug_get_free_count() - frees_before;
  require(allocations > 0 && allocations == frees, "owner balance");
  printf("std.tools test-only third AOT fixture: PASS allocations=%zu frees=%zu\n",
         allocations, frees);
  return 0;
}
