use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn check(source: &str) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default())
}

#[test]
fn path_error_retains_its_public_record_and_field_types() {
    let report = check(
        r#"
fn error() -> PathError { { kind: PathErrorKind.Empty, message: "empty", path: Some("input") } }
fn kind(value: PathError) -> PathErrorKind { value.kind }
fn message(value: PathError) -> string { value.message }
fn path(value: PathError) -> Option<string> { value.path }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn path_error_rejects_missing_fields_wrong_types_and_invalid_construction() {
    for source in [
        "fn invalid(value: PathError) -> int { value.banana }",
        "fn invalid(value: PathError) -> int { value.message }",
        "fn invalid() -> PathError { { kind: 0, message: \"empty\", path: None } }",
        "fn invalid() -> PathError { { kind: PathErrorKind.Empty, message: \"empty\" } }",
    ] {
        let report = check(source);
        assert!(
            !report.violations.is_empty(),
            "不正なPathErrorを受理: {source}"
        );
    }
}

#[test]
fn path_error_fields_remain_readonly_through_var_bindings() {
    let report = check(
        "fn invalid(value: PathError) !{write} { var local = value; local.message =  \"changed\" }",
    );
    assert!(
        report
            .violations
            .iter()
            .any(|v| v.code == "language.record.immutable_assignment"),
        "{:?}",
        report.violations
    );
}

#[test]
fn path_enums_support_all_canonical_constructors_and_patterns() {
    let report = check(
        r#"
fn style(value: PathStyle) -> int {
  match value with | PathStyle.Native -> 0 | PathStyle.Posix -> 1 | PathStyle.Windows -> 2
}
fn kind(value: PathErrorKind) -> int {
  match value with
  | PathErrorKind.Empty -> 0 | PathErrorKind.NullByte -> 1
  | PathErrorKind.InvalidEncoding -> 2 | PathErrorKind.InvalidPattern -> 3
  | PathErrorKind.UnsupportedPlatform -> 4 | PathErrorKind.Io -> 5
  | PathErrorKind.StyleMismatch -> 6 | PathErrorKind.RootMismatch -> 7
  | PathErrorKind.MixedAbsoluteRelative -> 8 | PathErrorKind.MissingBaseContext -> 9
}
fn valid() -> int { style(PathStyle.Posix) + kind(PathErrorKind.NullByte) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn path_enums_reject_invalid_constructors_payloads_and_nonexhaustive_patterns() {
    for source in [
        "fn invalid() -> PathStyle { PathStyle.Banana }",
        "fn invalid() -> PathStyle { PathStyle.Native(0) }",
        "fn invalid() -> PathErrorKind { PathErrorKind.Empty(0) }",
        "fn invalid(value: PathStyle) -> int { match value with | PathStyle.Posix -> 1 }",
        "fn invalid(value: PathErrorKind) -> int { match value with | PathErrorKind.Empty -> 1 }",
    ] {
        let report = check(source);
        assert!(
            !report.violations.is_empty(),
            "不正なPath enumを受理: {source}"
        );
    }
}

#[test]
fn p50_path_fourth_slice_typechecks_seven_signatures() {
    let report = check(
        r#"
fn parts(value: PathBuf) -> List<string> { std.path.components(value) }
fn ext(value: PathBuf) -> Option<string> { std.path.extension(value) }
fn name(value: PathBuf) -> Option<string> { std.path.filename(value) }
fn absolute(value: Path) -> bool { std.path.is_absolute(value) }
fn joined(value: PathBuf, child: string) -> Result<PathBuf, PathError> { std.path.join(value, child) }
fn normalized(value: Path) -> Result<Path, PathError> { std.path.normalize_lexically(value) }
fn parent(value: PathBuf) -> Option<PathBuf> { std.path.parent(value) }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn p50_path_fifth_slice_typechecks_two_signatures_and_nominal_boundaries() {
    let report = check(
        r#"
fn parsed(value: string) -> Result<Path, PathError> { std.path.parse(value) }
fn resolved(root: Path, child: Path) -> Result<Path, PathSecurityError> {
  std.path.resolve_under(root, child)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for source in [
        "fn invalid(value: string) -> Result<PathBuf, PathError> { std.path.parse(value) }",
        "fn invalid(root: PathBuf, child: Path) -> Result<Path, PathSecurityError> { std.path.resolve_under(root, child) }",
        "fn invalid(root: Path, child: Path) -> Result<PathBuf, PathSecurityError> { std.path.resolve_under(root, child) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "不正な第5 path signatureを受理: {source}");
    }
}

#[test]
fn path_and_pathbuf_preserve_distinct_opaque_identities() {
    for source in [
        "fn invalid() -> PathBuf { \"input\" }",
        "fn invalid(value: Path) -> PathBuf { value }",
        "fn invalid(value: PathBuf) -> Path { value }",
        "fn invalid() -> PathBuf { { raw: \"input\" } }",
        "fn invalid(value: PathBuf) -> string { value.raw }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "Pathの境界を迂回: {source}");
    }
}

#[test]
fn styled_path_constructors_keep_their_result_types() {
    let report = check(
        r#"
fn parsed(value: string, style: PathStyle) -> Result<Path, PathError> {
  std.path.parse_with_style(value, style)
}

fn owned(value: string, style: PathStyle) -> Result<PathBuf, PathError> {
  std.path.path_with_style(value, style)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for source in [
        "fn mismatch(value: string) -> Result<PathBuf, PathError> { std.path.parse_with_style(value, PathStyle.Native) }",
        "fn invalid(value: string) -> Result<Path, PathError> { std.path.parse_with_style(value, 0) }",
    ] {
        assert!(!check(source).violations.is_empty(), "不正な構築呼出しを受理: {source}");
    }
}

#[test]
fn relative_to_requires_path_values_and_returns_path_error() {
    let report = check(
        r#"
fn relative(base: Path, target: Path) -> Result<Path, PathError> {
  std.path.relative_to(target: target, base: base)
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for source in [
        "fn invalid(base: PathBuf, target: Path) -> Result<Path, PathError> { std.path.relative_to(base, target) }",
        "fn invalid(base: Path, target: Path) -> Result<Path, PathSecurityError> { std.path.relative_to(base, target) }",
    ] {
        assert!(!check(source).violations.is_empty(), "不正な相対化の呼出しを受理: {source}");
    }
    let unknown = check("fn invalid(base: Path, to: Path) -> Result<Path, PathError> { std.path.relative_to(base, dest: to) }");
    assert!(unknown
        .violations
        .iter()
        .any(|error| error.code == "call.named_arg.unknown"));
}

#[test]
fn record_unification_matches_field_names_and_types_independently_of_order() {
    let report = check(
        r#"
fn reordered() -> PathError { { message: "empty", path: None, kind: PathErrorKind.Empty } }
fn identity<T>(value: T) -> T { value }
fn nested() -> Option<PathError> { Some(identity({ path: None, kind: PathErrorKind.Empty, message: "empty" })) }
fn read() -> string { let value = { message: "kept", kind: PathErrorKind.Empty }; value.message }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    for source in [
        "fn invalid() -> PathError { { banana: PathErrorKind.Empty, message: \"empty\", path: None } }",
        "fn invalid() -> Option<PathError> { Some({ banana: PathErrorKind.Empty, message: \"empty\", path: None }) }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "field名の違いを無視: {source}");
    }
}

#[test]
fn records_reject_duplicate_fields() {
    for source in [
        "fn invalid() -> int { let value = { count: 1, count: 2 }; value.count }",
        "fn invalid(value: { count: int, count: int }) -> int { value.count }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "重複fieldを受理: {source}");
    }
}

#[test]
fn record_patterns_infer_types_by_field_name() {
    for source in [
        "fn read(value: PathError) -> string { let { message, kind, path } = value; message }",
        "fn read(value: PathError) -> string { let { message, .. } = value; message }",
        "fn read() -> string { let { message, count } = { count: 1, message: \"ok\" }; message }",
    ] {
        let report = check(source);
        assert!(
            report.violations.is_empty(),
            "{source}: {:?}",
            report.violations
        );
    }
    for source in [
        "fn invalid(value: PathError) -> int { let { message, kind, path } = value; message }",
        "fn invalid(value: PathError) -> int { let { banana } = value; banana }",
    ] {
        let report = check(source);
        assert!(!report.violations.is_empty(), "不正patternを受理: {source}");
    }

    for source in [
        "fn invalid(value: PathError) -> string { let { message } = value; message }",
        "fn invalid(value: PathError) -> string { let { path: Some(path), .. } = value; path }",
    ] {
        let report = check(source);
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == "pattern.binding.refutable"),
            "{source}: {:?}",
            report.violations
        );
    }
}
