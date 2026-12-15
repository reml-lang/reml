use reml_frontend::diagnostic::DiagnosticSeverity;
use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse_module(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    let errors = result
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity_or_default() == DiagnosticSeverity::Error)
        .collect::<Vec<_>>();
    assert!(
        errors.is_empty(),
        "パーサでエラーが発生しました: {:?}",
        errors
            .iter()
            .map(|diagnostic| &diagnostic.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("AST を取得できるはず")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

fn violation_codes(report: &TypecheckReport) -> Vec<&'static str> {
    report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn decode_limits_checks_known_bytes_at_nominal_construction() {
    let report = typecheck_source(
        r#"
use std.text.utf8 as Utf8

fn checks() -> Unit {
  let _: DecodeLimits = { max_output_bytes: 0 as UInt, max_chunk_bytes: 1 as UInt }
  let _ = Utf8.decoder({ max_output_bytes: 1 as UInt, max_chunk_bytes: (16777216 + 1) as UInt })
  let _ = Utf8.decoder({ max_output_bytes: 16777216 as UInt, max_chunk_bytes: 1 as UInt })
}

fn derived(bytes: UInt) -> DecodeLimits {
  { max_output_bytes: bytes, max_chunk_bytes: 1 as UInt }
}

fn literal_return() -> DecodeLimits {
  { max_output_bytes: 1 as UInt, max_chunk_bytes: 0 as UInt }
}

fn structurally_equal() -> { max_output_bytes: UInt, max_chunk_bytes: UInt } {
  { max_output_bytes: 0 as UInt, max_chunk_bytes: 0 as UInt }
}
"#,
    );
    assert_eq!(
        violation_codes(&report),
        ["language.decode_limits.out_of_range"; 3],
        "{:?}",
        report.violations
    );
}

#[test]
fn prelude_core_types_accept_structural_and_adt_usage() {
    let report = typecheck_source(
        r#"
fn triple() -> (Int, Bool, Str) = (1, true, "ok")

fn keep_record(value: { x: Int, y: Bool }) -> { x: Int, y: Bool } = value

fn option_value() -> Option<Int> = Some(1)

fn result_value() -> Result<Int, Str> = Ok(1)

fn canonical_str(value: Str) -> Str = value

fn half_open_range() -> Range<Int> = 1 .. 4

fn never_identity(value: Never) -> Never = value
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Prelude 中核型の正準利用で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );

    for name in ["String", "Text"] {
        let report = typecheck_source(&format!("fn identity(value: {name}) -> Str = value"));
        assert!(
            violation_codes(&report).contains(&"type.unresolved_ident"),
            "{name}: {:?}",
            report.violations
        );
    }
}

#[test]
fn never_rejects_inhabited_values_at_type_boundaries() {
    for source in [
        "fn bad() -> Never = 42",
        "fn bad(take: Never) -> Int = 0\nfn main() -> Int = bad(42)",
        "fn bad() -> Int { let value: Never = 42; 0 }",
        "fn bad(value: Never) -> Int { var x = value; x =  42; 0 }",
        "fn bad(flag: Bool) -> Never { if flag { return 42 }; panic(\"stop\") }",
        "fn bad(flag: Bool) -> Never { if flag { return }; panic(\"stop\") }",
        "type Empty = Never\nfn bad() -> Empty = 42",
        "fn keep<T>(value: T) -> T = value\nfn bad() -> Never = keep(42)",
        "fn bad() -> Option<Never> = Some(42)",
    ] {
        let report = typecheck_source(source);
        assert!(
            violation_codes(&report).contains(&"type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
        assert!(!report.can_publish_mir(), "{source}");
    }
}

#[test]
fn never_flows_out_of_diverging_expressions_and_preserves_reachable_branch_types() {
    let report = typecheck_source(
        r#"
type Empty = Never
fn exit() -> Empty = panic("stop")
fn argument(value: Int) -> Int = value
fn call() -> Int = argument(exit())
fn diverges_on_left() -> Int = if false then exit() else 42
fn diverges_on_right() -> Int = if true then 42 else exit()
fn diverges_in_match() -> Int = match true with | false -> exit() | true -> 42
fn empty_option() -> Option<Never> = None
"#,
    );
    assert!(report.can_publish_mir(), "{:?}", report.violations);
}

#[test]
fn never_payloads_do_not_require_matching_an_uninhabited_variant() {
    for source in [
        "fn unwrap(value: Option<Never>) -> Int = match value with | Option.None -> 42",
        "fn unwrap(value: Result<Int, Never>) -> Int = match value with | Ok(n) -> n",
        "fn unwrap(value: Result<Never, Int>) -> Int = match value with | Err(n) -> n",
        "type Void = Never\nfn unwrap(value: Option<Void>) -> Int = match value with | Option.None -> 42",
        "type Choice<T> = | Missing | Found(T)\nfn unwrap(value: Choice<Never>) -> Int = match value with | Choice.Missing -> 42",
    ] {
        let report = typecheck_source(source);
        assert!(report.can_publish_mir(), "{source}: {:?}", report.violations);
    }
    for source in [
        "fn unwrap(value: Option<Int>) -> Int = match value with | Option.None -> 42",
        "fn unwrap(value: Result<Int, Never>) -> Int = match value with | Ok(0) -> 42",
        "type Choice<T> = | Missing | Found(T)\nfn unwrap(value: Choice<Int>) -> Int = match value with | Choice.Missing -> 42",
    ] {
        let report = typecheck_source(source);
        assert!(
            violation_codes(&report).contains(&"pattern.exhaustiveness.missing"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn newtype_literal_constructors_preserve_nominal_identity() {
    for expression in [
        "fn convert() -> Int64 = UserId(42)",
        "fn use_int(value: Int64) -> Int64 = value\nfn convert() -> Int64 = use_int(UserId(42))",
        "fn convert() -> Int64 { let value: Int64 = UserId(42); value }",
        "fn convert() -> Int64 { let wrapped: UserId = UserId(42); wrapped }",
        "fn convert() -> (Int64, Bool) = (UserId(42), true)",
    ] {
        let report = typecheck_source(&format!("type UserId = new Int64\n{expression}"));
        assert!(
            violation_codes(&report).contains(&"type.mismatch"),
            "{expression}: {:?}",
            report.violations
        );
        assert!(!report.can_publish_mir(), "{expression}");
    }
    let report = typecheck_source("type UserId = new Int64\nfn create() -> UserId = UserId(42)");
    assert!(report.can_publish_mir(), "{:?}", report.violations);
}

#[test]
fn unsupported_anonymous_unions_do_not_discard_type_annotations() {
    for source in [
        "fn use_int(value: Int | Bool) -> Int = 42\nfn main() -> Int = use_int(\"wrong\")",
        "fn use_int(value: (Int | Bool)) -> Int = 42\nfn main() -> Int = use_int(\"wrong\")",
        "fn wrong() -> Int | Bool = \"wrong\"",
        "type alias Mixed = Int | Bool\nfn wrong(value: Mixed) -> Int = 42",
    ] {
        let report = typecheck_source(source);
        assert_eq!(
            report
                .violations
                .iter()
                .filter(|violation| violation.code == "type.union.unsupported")
                .count(),
            1,
            "{source}: {:?}",
            report.violations
        );
        assert!(!report.can_publish_mir(), "{source}");
    }
    let report = typecheck_source("fn same(value: Int | Int) -> Int = value");
    assert!(report.can_publish_mir(), "{:?}", report.violations);
}

#[test]
fn range_requires_matching_endpoint_types() {
    let report = typecheck_source("fn bad() -> Range<Int> = 1 .. \"four\"");
    assert!(
        violation_codes(&report).contains(&"type.mismatch"),
        "Range の始点と終点の型不一致を拒否すること: {:?}",
        violation_codes(&report)
    );
}

#[test]
fn tuple_and_record_are_not_fixed_arity_nominal_type_constructors() {
    for source in [
        "fn bad(value: Tuple<Int, Bool>) -> Int = 0",
        "fn bad(value: Record<Int>) -> Int = 0",
    ] {
        let report = typecheck_source(source);
        assert!(
            violation_codes(&report).contains(&"type.generic_arity_mismatch"),
            "Tuple/Record の nominal な型引数指定を拒否すること: {:?}",
            violation_codes(&report)
        );
    }
}

#[test]
fn option_and_result_constructor_arities_are_enforced() {
    for source in [
        "fn bad() -> Option<Int> = Some()",
        "fn bad() -> Option<Int> = None(1)",
        "fn bad() -> Result<Int, String> = Ok()",
        "fn bad() -> Result<Int, String> = Err()",
    ] {
        let report = typecheck_source(source);
        assert!(
            violation_codes(&report).contains(&"type.sum.constructor_arity_mismatch"),
            "Option/Result のコンストラクタ引数数不一致を拒否すること ({source}): {:?}",
            violation_codes(&report)
        );
    }
}

#[test]
fn option_and_result_exhaustiveness_is_enforced() {
    for source in [
        r#"
fn bad(value: Option<Int>) -> Int =
  match value with
  | Some(inner) -> inner
"#,
        r#"
fn bad(value: Result<Int, String>) -> Int =
  match value with
  | Ok(inner) -> inner
"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            violation_codes(&report).contains(&"pattern.exhaustiveness.missing"),
            "Option/Result の分岐欠落を拒否すること: {:?}",
            violation_codes(&report)
        );
    }
}
