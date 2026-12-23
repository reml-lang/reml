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
fn two_canonical_path_functions_use_path_carriers() {
    let report = check(
        r#"
use std.path as PathApi

fn absolute(path: Path) -> bool { PathApi.is_absolute(path) }
fn normalize(path: Path) -> Result<Path, PathError> { PathApi.normalize_lexically(path) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn three_legacy_path_names_keep_distinct_compatibility_signatures() {
    let report = check(
        r#"
fn absolute(text: string, style: PathStyle) -> bool {
  std.path.is_absolute_str(text, style)
}

fn normalize_buf(path: PathBuf) -> PathBuf { std.path.normalize(path) }

fn normalize_str(text: string, style: PathStyle) -> Result<string, PathError> {
  std.path.normalize_path_str(text, style)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn canonical_path_functions_reject_legacy_string_signatures() {
    let report = check(
        r#"
fn invalid(text: string, style: PathStyle) -> bool {
  std.path.is_absolute(text, style)
}
"#,
    );
    assert!(!report.violations.is_empty());
}

#[test]
fn normalize_lexically_preserves_its_fallible_signature() {
    let report = check(
        r#"
fn invalid(path: PathBuf) -> PathBuf {
  std.path.normalize_lexically(path)
}
"#,
    );
    assert!(!report.violations.is_empty());
}

#[test]
fn path_compatibility_functions_are_not_reexported_into_the_prelude() {
    let report = check(
        r#"
fn invalid(text: string, style: PathStyle) -> bool {
  is_absolute_str(text, style)
}
"#,
    );
    assert!(!report.violations.is_empty());
}
