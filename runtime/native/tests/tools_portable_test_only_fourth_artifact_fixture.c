#include "reml_runtime.h"
#include "reml/stdlib/v3/tools.h"

#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "std.tools test-only fourth fixture failure: %s\n", message);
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

  void *label = reml_box_string(borrowed("field"));
  void *value = reml_box_i64(7);
  void *exact = Test_u002Ematcher_u002Eexact(value);
  void *pair_items[] = {label, exact};
  void *pair = reml_tuple_from(2, pair_items);
  void *field_items[] = {pair};
  void *fields = reml_array_from(1, field_items);
  void *record = Test_u002Ematcher_u002Erecord(fields);

  require(reml_is_ctor_tag(record, 4), "record matcher variant");
  require(reml_get_type_tag(reml_adt_payload(record)) == REML_TAG_ARRAY,
          "record matcher retains field list");

  dec_ref(label);
  dec_ref(value);
  dec_ref(exact);
  dec_ref(pair);
  dec_ref(fields);
  require(reml_is_ctor_tag(record, 4), "record graph survives borrowed input drops");

  void *table_failure = Test_u002Etable_test(NULL, NULL);
  void *parser_failure = Test_u002Etest_parser(NULL, NULL);
  require(reml_is_ctor_tag(table_failure, 1),
          "null table renderer fails closed");
  require(reml_is_ctor_tag(parser_failure, 1),
          "null parser handle fails closed");

  dec_ref(parser_failure);
  dec_ref(table_failure);
  dec_ref(record);

  size_t allocations = reml_debug_get_alloc_count() - allocations_before;
  size_t frees = reml_debug_get_free_count() - frees_before;
  require(allocations > 0 && allocations == frees, "owner balance");
  printf("std.tools test-only fourth AOT fixture: PASS allocations=%zu frees=%zu\n",
         allocations, frees);
  return 0;
}
