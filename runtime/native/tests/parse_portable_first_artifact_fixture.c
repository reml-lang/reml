#include <stdbool.h>
#include <stdint.h>
#include <string.h>

typedef struct {
  const uint8_t *data;
  int64_t length;
} reml_string_t;

typedef struct {
  void *value;
  void *diagnostics;
} reml_parse_result_t;

extern void *reml_std_parse_string_v1(const reml_string_t *text);
extern void reml_std_parse_parser_release(void *parser);
extern void *reml_std_parse_parse_limits_new(int64_t, int64_t, int64_t,
                                             int64_t, int64_t);
extern bool reml_std_parse_parse_limits_release_v1(void *limits);
extern reml_parse_result_t reml_std_parse_parse_all_v1(void *parser,
                                                        reml_string_t input,
                                                        const void *limits);
extern void *reml_std_parse_parse_prefix_v1(void *parser,
                                            reml_string_t input,
                                            const void *limits);
extern bool reml_std_parse_result_release(reml_parse_result_t result);
extern void dec_ref(void *value);

static reml_string_t text(const char *value) {
  reml_string_t result = {(const uint8_t *)value, (int64_t)strlen(value)};
  return result;
}

int main(void) {
  void *limits = reml_std_parse_parse_limits_new(64, 64, 64, 64, 64);
  if (limits == NULL)
    return 10;

  reml_string_t expected = text("a");
  void *all_parser = reml_std_parse_string_v1(&expected);
  reml_parse_result_t all =
      reml_std_parse_parse_all_v1(all_parser, text("a"), limits);
  if (all.value == NULL || all.diagnostics != NULL)
    return 11;
  if (!reml_std_parse_result_release(all))
    return 12;
  reml_std_parse_parser_release(all_parser);

  void *prefix_parser = reml_std_parse_string_v1(&expected);
  void *prefix =
      reml_std_parse_parse_prefix_v1(prefix_parser, text("ab"), limits);
  if (prefix == NULL)
    return 13;
  dec_ref(prefix);
  reml_std_parse_parser_release(prefix_parser);

  void *invalid_parser = reml_std_parse_string_v1(&expected);
  reml_parse_result_t invalid =
      reml_std_parse_parse_all_v1(invalid_parser, text("a"), NULL);
  if (invalid.value != NULL || invalid.diagnostics == NULL)
    return 14;
  if (!reml_std_parse_result_release(invalid))
    return 15;
  reml_std_parse_parser_release(invalid_parser);

  if (!reml_std_parse_parse_limits_release_v1(limits))
    return 16;
  return 0;
}
