#include "reml_runtime.h"
#include "reml/stdlib/v3/tools.h"

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

extern void reml_std_tools_syntax_derive_model_release_v1(void *);
extern void reml_std_tools_syntax_lsp_capabilities_release_v1(void *);
extern void *Test_u002Eat_u002Eoffset(int64_t);

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "std.tools test-only second fixture failure: %s\n", message);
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

  void *default_model = Syntax_u002Ecollect(NULL);
  void *source_model = Syntax_u002Ecollect_with_source(
      NULL, borrowed("module Demo"), NULL);
  void *capabilities = Syntax_u002Estandard_capabilities(source_model);
  require(default_model != NULL && source_model != NULL && capabilities != NULL,
          "syntax DTO providers");

  void *one = reml_box_i64(1);
  void *two = reml_box_i64(2);
  void *equal = Test_u002Eassert_eq_case(borrowed("equal"), one, one);
  void *mismatch = Test_u002Eassert_eq_case(borrowed("mismatch"), one, two);
  void *round_trip =
      Test_u002Eassert_round_trip_case(borrowed("round"), one, one);
  void *snapshot = Test_u002Eassert_snapshot(
      borrowed("stdlib_tools_second_missing_snapshot"), borrowed("value"));
  require(reml_is_ctor_tag(equal, 0), "assert_eq_case success");
  require(reml_is_ctor_tag(mismatch, 1), "assert_eq_case mismatch");
  require(reml_is_ctor_tag(round_trip, 0), "round-trip success");
  require(reml_is_ctor_tag(snapshot, 1), "missing snapshot fail closed");

  void *at = Test_u002Eat_u002Eoffset(-1);
  void *test_case = Test_u002Ecase(
      borrowed("negative-offset"), borrowed("source"), at);
  require(at != NULL && test_case != NULL, "TestAt and ParserCase constructors");

  dec_ref(test_case);
  dec_ref(at);
  dec_ref(snapshot);
  dec_ref(round_trip);
  dec_ref(mismatch);
  dec_ref(equal);
  dec_ref(two);
  dec_ref(one);
  reml_std_tools_syntax_lsp_capabilities_release_v1(capabilities);
  reml_std_tools_syntax_derive_model_release_v1(source_model);
  reml_std_tools_syntax_derive_model_release_v1(default_model);

  size_t allocations = reml_debug_get_alloc_count() - allocations_before;
  size_t frees = reml_debug_get_free_count() - frees_before;
  require(allocations > 0 && allocations == frees, "owner balance");
  printf("std.tools test-only second AOT fixture: PASS allocations=%zu frees=%zu\n",
         allocations, frees);
  return 0;
}
