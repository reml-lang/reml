use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn check(source: &str) -> TypecheckReport {
    TypecheckDriver::infer_module(Some(&parse(source)), &TypecheckConfig::default())
}

#[test]
fn official_text_does_not_resolve_as_a_compiler_builtin() {
    let report = check(
        r#"
fn relocated() -> RegexOptions {
  official.text.regex.options.default()
}
"#,
    );

    assert!(
        !report.violations.is_empty(),
        "official package artifactなしにofficial.textをbuiltin解決してはならない"
    );
}

#[test]
fn std_text_preserves_regex_and_template_compatibility() {
    let report = check(
        r#"
use std.collections.map as Map
use std.text.regex as Regex
use std.text.template as Template

fn retained() -> int {
  let options = Regex.options.default()
  let mode = Regex.run_mode.default()
  let registry = Template.filter_registry.empty()
  let context: Map<string, string> = Map.empty_map()
  match Regex.compile("reml", options) with
  | Ok(rx) -> {
      let _ = Regex.is_match(rx, "hello reml")
      let _ = mode
      match Template.compile("hello reml", registry) with
      | Ok(program) -> {
          let _ = Template.render_to_string(program, context)
          0
        }
      | Err(template_err) -> {
          let _ = Template.to_diagnostic(template_err)
          1
        }
    }
  | Err(regex_err) -> {
      let _ = Regex.to_diagnostic(regex_err)
      2
    }
}
"#,
    );

    assert!(report.violations.is_empty(), "{:?}", report.violations);
}
