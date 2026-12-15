#include "reml_runtime.h"
#include "reml/stdlib/v3/tools.h"

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "std.tools test-only sixth fixture failure: %s\n", message);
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

  require(Test_u002Efail(borrowed("expected-failure")) == 1,
          "fail returns one failure");
  void *fuzz_failure = Test_u002Efuzz_bytes(NULL, NULL);
  require(reml_is_ctor_tag(fuzz_failure, 1), "null fuzz callback fails closed");

  void *any = Test_u002Ematcher_u002Eany();
  void *value = reml_box_i64(42);
  void *exact = Test_u002Ematcher_u002Eexact(value);
  void *pattern = Test_u002Ematcher_u002Epattern(borrowed("Node { ... }"));
  void *items[] = {exact, pattern};
  void *array = reml_array_from(2, items);
  void *list = Test_u002Ematcher_u002Elist(array);
  void *recovered = Test_u002Eexpectation_u002Erecovered(any, true);
  void *golden = Test_u002Egolden_case(
      borrowed("case"), borrowed("input.reml"), borrowed("expected.ast"),
      borrowed("expected.err"));

  require(reml_is_ctor_tag(any, 0), "any matcher variant");
  require(reml_is_ctor_tag(exact, 1), "exact matcher variant");
  require(reml_is_ctor_tag(pattern, 2), "pattern matcher variant");
  require(reml_is_ctor_tag(list, 3), "list matcher variant");
  require(reml_is_ctor_tag(recovered, 4), "recovered expectation variant");
  require(golden != NULL, "golden case record");

  dec_ref(value);
  dec_ref(exact);
  dec_ref(pattern);
  dec_ref(array);
  dec_ref(any);
  require(reml_get_type_tag(reml_adt_payload(list)) == REML_TAG_ARRAY,
          "list retains its aggregate payload");
  require(reml_is_ctor_tag(recovered, 4), "recovered retains matcher");

  dec_ref(golden);
  dec_ref(recovered);
  dec_ref(list);
  dec_ref(fuzz_failure);

  size_t allocations = reml_debug_get_alloc_count() - allocations_before;
  size_t frees = reml_debug_get_free_count() - frees_before;
  require(allocations > 0 && allocations == frees, "owner balance");
  printf("std.tools test-only sixth AOT fixture: PASS allocations=%zu frees=%zu\n",
         allocations, frees);
  return 0;
}
