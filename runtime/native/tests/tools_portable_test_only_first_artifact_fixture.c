#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void *reml_value;
typedef struct {
  const uint8_t *data;
  int64_t length;
} reml_string_t;

extern reml_value Lsp_u002Eposition(int64_t, int64_t);
extern int64_t Lsp_u002Eutf16_character(reml_string_t, int64_t);
extern reml_value Lsp_u002Erange(int64_t, int64_t, int64_t, int64_t);
extern reml_value Lsp_u002Ediagnostic_related(
    reml_value, reml_value, reml_string_t, reml_string_t, reml_value,
    reml_string_t);
extern reml_string_t Lsp_u002Eencode_publish(reml_string_t, reml_value);
extern reml_string_t Lsp_u002Eencode_publish_versioned(reml_string_t, int64_t,
                                                       reml_value);
extern reml_value Lsp_u002Eserver(void);
extern reml_value Syntax_u002Eapply_standard_capabilities(reml_value,
                                                          reml_value);
extern void reml_std_tools_lsp_position_release_v1(reml_value);
extern void reml_std_tools_lsp_range_release_v1(reml_value);
extern void reml_std_tools_lsp_diagnostic_release_v1(reml_value);
extern void reml_std_tools_lsp_server_release_v1(reml_value);
extern void reml_string_release(reml_string_t);
extern size_t reml_debug_get_alloc_count(void);
extern size_t reml_debug_get_free_count(void);

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "std.tools test-only first fixture failure: %s\n", message);
    exit(1);
  }
}

static reml_string_t borrowed(const char *text) {
  reml_string_t value = {(const uint8_t *)text, (int64_t)strlen(text)};
  return value;
}

static bool contains(reml_string_t value, const char *needle) {
  size_t needle_length = strlen(needle);
  if (value.data == NULL || value.length < 0 ||
      (size_t)value.length < needle_length) {
    return false;
  }
  for (size_t index = 0; index + needle_length <= (size_t)value.length;
       ++index) {
    if (memcmp(value.data + index, needle, needle_length) == 0) {
      return true;
    }
  }
  return false;
}

int main(void) {
  size_t allocations_before = reml_debug_get_alloc_count();
  size_t frees_before = reml_debug_get_free_count();

  reml_value position = Lsp_u002Eposition(2, 4);
  reml_value primary = Lsp_u002Erange(0, 1, 0, 5);
  reml_value related = Lsp_u002Erange(2, 0, 2, 4);
  require(position != NULL && primary != NULL && related != NULL,
          "DTO constructors");

  static const char utf8_line[] = "a\xF0\x9F\x98\x80";
  require(Lsp_u002Eutf16_character(borrowed(utf8_line), 1) == 1,
          "UTF-16 valid boundary");
  require(Lsp_u002Eutf16_character(borrowed(utf8_line), 2) == -1,
          "UTF-16 invalid boundary");

  reml_value diagnostic = Lsp_u002Ediagnostic_related(
      primary, NULL, borrowed("use site"), borrowed("file:///definition.reml"),
      related, borrowed("defined here"));
  require(diagnostic != NULL, "related diagnostic");

  reml_string_t publish =
      Lsp_u002Eencode_publish(borrowed("file:///demo.reml"), NULL);
  reml_string_t versioned = Lsp_u002Eencode_publish_versioned(
      borrowed("file:///demo.reml"), 7, NULL);
  require(contains(publish, "publishDiagnostics"), "publish JSON");
  require(contains(versioned, "\"version\":7"), "versioned publish JSON");

  reml_value server = Lsp_u002Eserver();
  reml_value applied = Syntax_u002Eapply_standard_capabilities(NULL, server);
  require(server != NULL && applied != NULL, "server capability transform");

  reml_string_release(publish);
  reml_string_release(versioned);
  reml_std_tools_lsp_position_release_v1(position);
  reml_std_tools_lsp_diagnostic_release_v1(diagnostic);
  reml_std_tools_lsp_range_release_v1(primary);
  reml_std_tools_lsp_range_release_v1(related);
  reml_std_tools_lsp_server_release_v1(server);
  reml_std_tools_lsp_server_release_v1(applied);

  size_t allocations = reml_debug_get_alloc_count() - allocations_before;
  size_t frees = reml_debug_get_free_count() - frees_before;
  require(allocations > 0 && allocations == frees, "owner balance");
  printf("std.tools test-only first AOT fixture: PASS allocations=%zu frees=%zu\n",
         allocations, frees);
  return 0;
}
