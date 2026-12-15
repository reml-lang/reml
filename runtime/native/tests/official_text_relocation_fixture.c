#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void *reml_value;

extern void dec_ref(reml_value);
extern reml_value reml_official_text_regex_options_default_v1(void);
extern reml_value reml_official_text_regex_run_mode_default_v1(void);
extern reml_value reml_official_text_regex_to_diagnostic_v1(reml_value);
extern reml_value reml_official_text_template_to_diagnostic_v1(reml_value);
extern reml_value reml_official_text_regex_compile_v1(reml_value, reml_value);
extern reml_value reml_official_text_template_compile_v1(reml_value, reml_value);
extern bool reml_official_text_value_release_v1(reml_value);
extern reml_value reml_official_text_string_fixture_v1(const uint8_t *, size_t);
extern reml_value reml_official_text_template_limits_fixture_v1(size_t, size_t, size_t);
extern bool reml_official_text_result_is_ok_v1(reml_value);
extern reml_value reml_official_text_result_payload_v1(reml_value);
extern int64_t reml_official_text_record_int_v1(reml_value, size_t, size_t);
extern int32_t reml_official_text_record_bool_v1(reml_value, size_t, size_t);
extern bool reml_official_text_record_is_null_v1(reml_value, size_t, size_t);
extern bool reml_official_text_record_string_equals_v1(reml_value, size_t, size_t, const uint8_t *, size_t);
extern size_t reml_official_text_live_result_count_v1(void);

static reml_value string_value(const char *value) {
  return reml_official_text_string_fixture_v1((const uint8_t *)value, strlen(value));
}

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "official.text relocation fixture failure: %s\n", message);
    exit(1);
  }
}

int main(void) {
  reml_value options = reml_official_text_regex_options_default_v1();
  require(reml_official_text_record_bool_v1(options, 0, 2) == 0, "options.literal default");
  require(reml_official_text_record_int_v1(options, 1, 2) == 4096, "options.max_ast_nodes default");

  reml_value mode = reml_official_text_regex_run_mode_default_v1();
  require(reml_official_text_record_is_null_v1(mode, 0, 3), "run_mode.start_at default");
  require(reml_official_text_record_is_null_v1(mode, 1, 3), "run_mode.end_at default");
  require(reml_official_text_record_bool_v1(mode, 2, 3) == 0, "run_mode.find_all default");

  reml_value invalid_pattern = string_value("(");
  reml_value regex_failure = reml_official_text_regex_compile_v1(invalid_pattern, options);
  require(!reml_official_text_result_is_ok_v1(regex_failure), "regex typed failure");
  reml_value regex_diagnostic = reml_official_text_regex_to_diagnostic_v1(
      reml_official_text_result_payload_v1(regex_failure));
  require(reml_official_text_record_string_equals_v1(regex_diagnostic, 7, 23,
          (const uint8_t *)"regex.syntax", 12), "regex Diagnostic code");

  reml_value template_source = string_value("{% if value %}");
  reml_value limits = reml_official_text_template_limits_fixture_v1(64, 8, 4);
  reml_value template_failure = reml_official_text_template_compile_v1(template_source, limits);
  require(!reml_official_text_result_is_ok_v1(template_failure), "template typed failure");
  reml_value template_diagnostic = reml_official_text_template_to_diagnostic_v1(
      reml_official_text_result_payload_v1(template_failure));
  require(reml_official_text_record_string_equals_v1(template_diagnostic, 7, 23,
          (const uint8_t *)"template.parse", 14), "template Diagnostic code");

  reml_value owned[] = {template_diagnostic, template_failure, regex_diagnostic, regex_failure, mode, options};
  for (size_t i = 0; i < sizeof(owned) / sizeof(owned[0]); ++i) {
    require(reml_official_text_value_release_v1(owned[i]), "owned release");
  }
  reml_value inputs[] = {invalid_pattern, template_source, limits};
  for (size_t i = 0; i < sizeof(inputs) / sizeof(inputs[0]); ++i) dec_ref(inputs[i]);
  require(reml_official_text_live_result_count_v1() == 0, "owned value balance");
  puts("official.text relocation AOT fixture: PASS");
  return 0;
}
