#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void *reml_value;

extern bool reml_unbox_bool(reml_value);
extern void dec_ref(reml_value);
extern reml_value reml_adt_new(int32_t, reml_value);
extern reml_value reml_adt_payload(reml_value);
extern reml_value reml_closure_new(reml_value, void *);
extern void reml_panic_raise(const char *, int64_t);

extern reml_value reml_official_text_regex_compile_v1(reml_value, reml_value);
extern reml_value reml_official_text_regex_is_match_v1(reml_value, reml_value);
extern reml_value reml_official_text_regex_find_v1(reml_value, reml_value);
extern reml_value reml_official_text_regex_captures_v1(reml_value, reml_value);
extern reml_value reml_official_text_regex_replace_v1(reml_value, reml_value, reml_value, reml_value);
extern reml_value reml_official_text_template_compile_v1(reml_value, reml_value);
extern reml_value reml_official_text_template_compile_with_filters_v1(reml_value, reml_value, reml_value);
extern reml_value reml_official_text_template_filters_empty_v1(void);
extern reml_value reml_official_text_template_filters_register_pure_v1(reml_value, reml_value, reml_value);
extern reml_value reml_official_text_template_render_v1(reml_value, reml_value, reml_value);
extern reml_value reml_official_text_template_to_diagnostic_v1(reml_value);
extern bool reml_official_text_value_retain_v1(reml_value);
extern bool reml_official_text_value_release_v1(reml_value);

extern reml_value reml_official_text_string_fixture_v1(const uint8_t *, size_t);
extern reml_value reml_official_text_usize_fixture_v1(size_t);
extern reml_value reml_official_text_regex_options_fixture_v1(bool, size_t);
extern reml_value reml_official_text_replacement_fixture_v1(bool, const uint8_t *, size_t);
extern reml_value reml_official_text_template_limits_fixture_v1(size_t, size_t, size_t);
extern reml_value reml_official_text_render_options_fixture_v1(bool, size_t);
extern reml_value reml_official_text_template_values_fixture_v1(const uint8_t *, size_t, const uint8_t *, size_t);
extern bool reml_official_text_result_is_ok_v1(reml_value);
extern reml_value reml_official_text_result_payload_v1(reml_value);
extern int64_t reml_official_text_record_int_v1(reml_value, size_t, size_t);
extern bool reml_official_text_record_string_equals_v1(reml_value, size_t, size_t, const uint8_t *, size_t);
extern bool reml_official_text_string_equals_v1(reml_value, const uint8_t *, size_t);
extern size_t reml_official_text_live_result_count_v1(void);

static reml_value string_value(const char *value) {
  return reml_official_text_string_fixture_v1((const uint8_t *)value, strlen(value));
}

static void require(bool condition, const char *message) {
  if (!condition) {
    fprintf(stderr, "official.text fixture failure: %s\n", message);
    exit(1);
  }
}

static reml_value filter_string(const char *text) {
  reml_value raw = string_value(text);
  reml_value value = reml_adt_new(5, raw);
  dec_ref(raw);
  reml_value result = reml_adt_new(0, value);
  dec_ref(value);
  return result;
}

static reml_value select_text(reml_value env, int64_t argc, reml_value *argv) {
  (void)env;
  require(argc == 2, "first filter argument count");
  require(reml_official_text_string_equals_v1(reml_adt_payload(argv[0]),
      (const uint8_t *)"<Reml>", 6), "first filter sees the original value");
  return filter_string("駅&");
}

static reml_value wrap_text(reml_value env, int64_t argc, reml_value *argv) {
  (void)env;
  require(argc == 2, "second filter argument count");
  const char *expected = "駅&";
  require(reml_official_text_string_equals_v1(reml_adt_payload(argv[0]),
      (const uint8_t *)expected, strlen(expected)), "second filter sees unescaped intermediate value");
  return filter_string("<駅&>");
}

static reml_value reject_text(reml_value env, int64_t argc, reml_value *argv) {
  (void)argc;
  (void)argv;
  return reml_adt_new(1, env);
}

static reml_value panic_filter(reml_value env, int64_t argc, reml_value *argv) {
  (void)env;
  (void)argc;
  (void)argv;
  static const char reason[] = "fixture panic";
  reml_panic_raise(reason, sizeof(reason) - 1);
  return NULL;
}

static void check_filter_pipeline(reml_value limits, reml_value values, reml_value options,
    reml_value prior_error) {
  reml_value empty = reml_official_text_template_filters_empty_v1();
  reml_value select = reml_closure_new(NULL, (void *)select_text);
  reml_value wrap = reml_closure_new(NULL, (void *)wrap_text);
  reml_value reject = reml_closure_new(prior_error, (void *)reject_text);
  reml_value crash = reml_closure_new(NULL, (void *)panic_filter);
  reml_value select_name = string_value("select");
  reml_value wrap_name = string_value("wrap");
  reml_value reject_name = string_value("reject");
  reml_value crash_name = string_value("crash");
  reml_value first = reml_official_text_template_filters_register_pure_v1(empty, select_name, select);
  require(reml_official_text_result_is_ok_v1(first), "register first filter");
  reml_value second = reml_official_text_template_filters_register_pure_v1(
      reml_official_text_result_payload_v1(first), wrap_name, wrap);
  require(reml_official_text_result_is_ok_v1(second), "register second filter");
  reml_value third = reml_official_text_template_filters_register_pure_v1(
      reml_official_text_result_payload_v1(second), reject_name, reject);
  require(reml_official_text_result_is_ok_v1(third), "register failing filter");
  reml_value fourth = reml_official_text_template_filters_register_pure_v1(
      reml_official_text_result_payload_v1(third), crash_name, crash);
  require(reml_official_text_result_is_ok_v1(fourth), "register callback for panic test");

  reml_value source = string_value("{{ name | select | wrap }}");
  reml_value failing = string_value("{{ name | reject | wrap }}");
  reml_value crashing = string_value("{{ name | crash | wrap }}");
  reml_value registry = reml_official_text_result_payload_v1(fourth);
  reml_value compiled = reml_official_text_template_compile_with_filters_v1(source, limits, registry);
  reml_value failure_compiled = reml_official_text_template_compile_with_filters_v1(failing, limits, registry);
  reml_value crash_compiled = reml_official_text_template_compile_with_filters_v1(crashing, limits, registry);
  require(reml_official_text_result_is_ok_v1(compiled), "compile registered filters");
  require(reml_official_text_result_is_ok_v1(failure_compiled), "compile failing filter");
  require(reml_official_text_result_is_ok_v1(crash_compiled), "compile callback for panic test");
  reml_value registries[] = {fourth, third, second, first, empty};
  for (size_t i = 0; i < sizeof(registries) / sizeof(registries[0]); ++i) {
    require(reml_official_text_value_release_v1(registries[i]), "registry release");
  }
  reml_value inputs[] = {
      source, failing, crashing, select, wrap, reject, crash, select_name, wrap_name, reject_name, crash_name,
  };
  for (size_t i = 0; i < sizeof(inputs) / sizeof(inputs[0]); ++i) dec_ref(inputs[i]);

  reml_value rendered = reml_official_text_template_render_v1(
      reml_official_text_result_payload_v1(compiled), values, options);
  const char *expected = "&lt;駅&amp;&gt;";
  require(reml_official_text_result_is_ok_v1(rendered), "render retained filters");
  require(reml_official_text_string_equals_v1(reml_official_text_result_payload_v1(rendered),
      (const uint8_t *)expected, strlen(expected)), "HTML escapes the final filter result");
  reml_value failure = reml_official_text_template_render_v1(
      reml_official_text_result_payload_v1(failure_compiled), values, options);
  require(!reml_official_text_result_is_ok_v1(failure), "an error ends the filter pipeline");
  reml_value diagnostic = reml_official_text_template_to_diagnostic_v1(
      reml_official_text_result_payload_v1(failure));
  const char *code = "template.filter.failure";
  require(reml_official_text_record_string_equals_v1(diagnostic, 7, 23, (const uint8_t *)code,
      strlen(code)), "the filter error has its own diagnostic code");
  reml_value panicked = reml_official_text_template_render_v1(
      reml_official_text_result_payload_v1(crash_compiled), values, options);
  require(!reml_official_text_result_is_ok_v1(panicked), "the callback panic returns a template error");
  reml_value panic_diag = reml_official_text_template_to_diagnostic_v1(
      reml_official_text_result_payload_v1(panicked));
  const char *panic_code = "template.filter.panic";
  const char *panic_message = "フィルター `crash` が panic を起こしました。 fixture panic テンプレートのUTF-8バイト範囲は 10..15 です。";
  require(reml_official_text_record_string_equals_v1(panic_diag, 7, 23, (const uint8_t *)panic_code,
      strlen(panic_code)), "the callback panic diagnostic is distinct");
  require(reml_official_text_record_string_equals_v1(panic_diag, 2, 23, (const uint8_t *)panic_message,
      strlen(panic_message)), "the panic reason and filter position survive");
  reml_value again = reml_official_text_template_render_v1(
      reml_official_text_result_payload_v1(compiled), values, options);
  require(reml_official_text_result_is_ok_v1(again), "another render runs after the callback panic");
  reml_value results[] = {
      again, panic_diag, panicked, diagnostic, failure, rendered, crash_compiled, failure_compiled, compiled,
  };
  for (size_t i = 0; i < sizeof(results) / sizeof(results[0]); ++i) {
    require(reml_official_text_value_release_v1(results[i]), "filter result release");
  }
}

int main(void) {
  reml_value pattern = string_value("(é+)");
  reml_value regex_options = reml_official_text_regex_options_fixture_v1(false, 32);
  reml_value compiled = reml_official_text_regex_compile_v1(pattern, regex_options);
  require(reml_official_text_result_is_ok_v1(compiled), "regex compile");
  reml_value regex = reml_official_text_result_payload_v1(compiled);
  require(reml_official_text_value_retain_v1(regex), "regex retain");
  require(reml_official_text_value_release_v1(regex), "regex retained release");

  reml_value text = string_value("xééy");
  reml_value matched = reml_official_text_regex_is_match_v1(regex, text);
  require(reml_official_text_result_is_ok_v1(matched), "regex is_match result");
  require(reml_unbox_bool(reml_official_text_result_payload_v1(matched)), "regex is_match payload");

  reml_value found = reml_official_text_regex_find_v1(regex, text);
  require(reml_official_text_result_is_ok_v1(found), "regex find result");
  reml_value match = reml_official_text_result_payload_v1(found);
  require(reml_official_text_record_int_v1(match, 0, 3) == 1, "UTF-8 byte start");
  require(reml_official_text_record_int_v1(match, 1, 3) == 5, "UTF-8 byte end");

  reml_value captures = reml_official_text_regex_captures_v1(regex, text);
  require(reml_official_text_result_is_ok_v1(captures), "regex captures result");
  require(reml_official_text_result_payload_v1(captures) != NULL, "regex captures payload");

  reml_value literal = reml_official_text_replacement_fixture_v1(false, (const uint8_t *)"$0", 2);
  reml_value one = reml_official_text_usize_fixture_v1(1);
  reml_value replaced = reml_official_text_regex_replace_v1(regex, text, literal, one);
  require(reml_official_text_result_is_ok_v1(replaced), "regex replace result");
  require(reml_official_text_string_equals_v1(reml_official_text_result_payload_v1(replaced), (const uint8_t *)"x$0y", 4), "literal replacement");

  reml_value template_source = string_value("Hello {{ name }}");
  reml_value template_limits = reml_official_text_template_limits_fixture_v1(128, 16, 4);
  reml_value template_compiled = reml_official_text_template_compile_v1(template_source, template_limits);
  require(reml_official_text_result_is_ok_v1(template_compiled), "template compile");
  reml_value template = reml_official_text_result_payload_v1(template_compiled);
  reml_value values = reml_official_text_template_values_fixture_v1((const uint8_t *)"name", 4, (const uint8_t *)"<Reml>", 6);
  reml_value render_options = reml_official_text_render_options_fixture_v1(true, 128);
  reml_value rendered = reml_official_text_template_render_v1(template, values, render_options);
  require(reml_official_text_result_is_ok_v1(rendered), "template render");
  require(reml_official_text_string_equals_v1(reml_official_text_result_payload_v1(rendered), (const uint8_t *)"Hello &lt;Reml&gt;", 18), "template escape");

  reml_value unsupported_source = string_value("{% if name %}");
  reml_value unsupported = reml_official_text_template_compile_v1(unsupported_source, template_limits);
  require(!reml_official_text_result_is_ok_v1(unsupported), "template unsupported fail-close");
  check_filter_pipeline(template_limits, values, render_options,
      reml_official_text_result_payload_v1(unsupported));

  reml_value context_source = string_value("<a href=\"{{ name }}\">link</a>");
  reml_value context_compiled = reml_official_text_template_compile_v1(context_source, template_limits);
  require(reml_official_text_result_is_ok_v1(context_compiled), "plain context compile");
  reml_value context_template = reml_official_text_result_payload_v1(context_compiled);
  reml_value rejected = reml_official_text_template_render_v1(context_template, values, render_options);
  require(!reml_official_text_result_is_ok_v1(rejected), "HTML attribute rejected");
  reml_value plain_options = reml_official_text_render_options_fixture_v1(false, 128);
  reml_value plain = reml_official_text_template_render_v1(context_template, values, plain_options);
  const char *plain_expected = "<a href=\"<Reml>\">link</a>";
  require(reml_official_text_result_is_ok_v1(plain), "same template available in text mode");
  require(reml_official_text_string_equals_v1(reml_official_text_result_payload_v1(plain), (const uint8_t *)plain_expected, strlen(plain_expected)), "text mode keeps bytes");

  reml_value results[] = {plain, rejected, context_compiled, unsupported, rendered, template_compiled, replaced, captures, found, matched, compiled};
  for (size_t i = 0; i < sizeof(results) / sizeof(results[0]); ++i) {
    require(reml_official_text_value_release_v1(results[i]), "result release");
  }
  reml_value inputs[] = {pattern, regex_options, text, literal, one, template_source, template_limits, values, render_options, unsupported_source, context_source, plain_options};
  for (size_t i = 0; i < sizeof(inputs) / sizeof(inputs[0]); ++i) dec_ref(inputs[i]);
  require(reml_official_text_live_result_count_v1() == 0, "owned result balance");
  puts("official.text AOT fixture: PASS");
  return 0;
}
