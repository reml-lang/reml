#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void *reml_value;

extern void dec_ref(reml_value);
extern reml_value reml_official_text_template_to_diagnostic_v1(reml_value);
extern reml_value reml_official_text_template_compile_v1(reml_value, reml_value);
extern bool reml_official_text_value_release_v1(reml_value);
extern reml_value reml_official_text_string_fixture_v1(const uint8_t *, size_t);
extern reml_value reml_official_text_template_limits_fixture_v1(size_t, size_t, size_t);
extern bool reml_official_text_result_is_ok_v1(reml_value);
extern reml_value reml_official_text_result_payload_v1(reml_value);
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
  reml_value template_source = string_value("{% if value %}");
  reml_value limits = reml_official_text_template_limits_fixture_v1(64, 8, 4);
  reml_value template_failure = reml_official_text_template_compile_v1(template_source, limits);
  require(!reml_official_text_result_is_ok_v1(template_failure), "template typed failure");
  reml_value template_diagnostic = reml_official_text_template_to_diagnostic_v1(
      reml_official_text_result_payload_v1(template_failure));
  require(reml_official_text_record_string_equals_v1(template_diagnostic, 7, 20,
          (const uint8_t *)"template.parse", 14), "template Diagnostic code");

  reml_value owned[] = {template_diagnostic, template_failure};
  for (size_t i = 0; i < sizeof(owned) / sizeof(owned[0]); ++i) {
    require(reml_official_text_value_release_v1(owned[i]), "owned release");
  }
  reml_value inputs[] = {template_source, limits};
  for (size_t i = 0; i < sizeof(inputs) / sizeof(inputs[0]); ++i) dec_ref(inputs[i]);
  require(reml_official_text_live_result_count_v1() == 0, "owned value balance");
  puts("official.text relocation AOT fixture: PASS");
  return 0;
}
