use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse_module(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(
        result.diagnostics.is_empty(),
        "パーサでエラーが発生しました: {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| &diag.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("AST を取得できるはず")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

#[test]
fn std_parse_span_fields_follow_the_input_position_record_contract() {
    let valid = typecheck_source(
        r#"
fn main() -> int {
  let span = std.parse.span.empty()
  let start: InputPosition = span.start
  let _: int = start.byte
  let _: int = span.start.line
  let _: int = span.end.column
  0
}
"#,
    );
    assert!(
        valid.violations.is_empty(),
        "Span/InputPosition field contractで違反が出ないこと: {:?}",
        valid
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
    let invalid = typecheck_source(
        r#"
fn wrong() -> string {
  let span = std.parse.span.empty()
  span.start.byte
}

fn main() -> int {
  0
}
"#,
    );
    assert!(
        invalid
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "byte fieldはStrではなくIntとして拒否されること: {:?}",
        invalid
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn recovery_config_preserves_nominal_boundaries_and_factory_types() {
    let valid = typecheck_source(
        r#"
fn main() -> int {
  let mode: RecoveryMode = std.parse.recovery_mode.collect()
  let original: RecoveryProfile = std.parse.recovery_profile.new(mode, 3)
  let _: RecoveryProfile = std.parse.recovery_profile.with_sync_token(original, ";")
  0
}
"#,
    );
    assert!(
        valid.violations.is_empty(),
        "RecoveryMode/RecoveryProfile factory契約で違反が出ないこと: {:?}",
        valid
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );

    for source in [
        r#"
fn wrong() -> RecoveryMode { "collect" }
fn main() -> int { 0 }
"#,
        r#"
fn wrong() -> RecoveryMode { 1 }
fn main() -> int { 0 }
"#,
    ] {
        let invalid = typecheck_source(source);
        assert!(
            invalid
                .violations
                .iter()
                .any(|violation| violation.code == "type.mismatch"),
            "RecoveryModeへの暗黙変換を拒否すること: {:?}",
            invalid
                .violations
                .iter()
                .map(|v| format!("{}:{}", v.code, v.message))
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn layout_profile_preserves_public_record_and_parameter_types() {
    let valid = typecheck_source(
        r#"
fn main() -> int {
  let profile: LayoutProfile = {
    indent_token: "<indent>",
    dedent_token: "<dedent>",
    newline_token: "<newline>",
    offside: true,
    allow_mixed_tabs: false,
  }
  let _: string = profile.indent_token
  let _: bool = profile.offside
  let _: Parser<()> = std.parse.layout(profile)
  let _: Parser<()> = std.parse.layout_token(profile, "<indent>")
  0
}
"#,
    );
    assert!(
        valid.violations.is_empty(),
        "LayoutProfile record契約で違反が出ないこと: {:?}",
        valid
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
    assert!(
        valid.can_publish_mir(),
        "LayoutProfile success fixtureはMIR公開可能であること: status={:?}, violations={:?}",
        valid.status,
        valid
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );

    let invalid = typecheck_source(
        r#"
fn wrong() -> Parser<()> { std.parse.layout(42) }
fn main() -> int { 0 }
"#,
    );
    assert!(
        invalid
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "layoutは任意型ではなくLayoutProfileだけを受理すること: {:?}",
        invalid
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_parse_runner_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.parse as Parse

fn main() -> int {
  let parser: Parser<int> = std.parse.ok(7)
  let cfg: RunConfig = std.parse.run_config.default()
  let _: ParseResult<int> = std.parse.run(parser, "input", cfg)
  let _: ParseResultWithRest<int> = std.parse.run_partial(parser, "input", cfg)
  let _: ParseResult<CstOutput<int>> = std.parse.cst.run_with_cst(parser, "input", cfg)
  let _: ParseResult<CstOutput<int>> = std.parse.cst.run_with_cst_shared(parser, "input", cfg)
  0
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.parse runner binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_parse_stream_v2_public_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
fn resume_binary(continuation: Continuation<string>, bytes: bytes) -> StreamOutcome<string> {
  std.parse.stream.resume_bytes_v2(continuation, bytes)
}

fn take(outcome: StreamOutcome<string>) -> Continuation<string> =
  match std.parse.stream.take_continuation_v2(outcome) with
    | Ok(continuation) -> continuation
    | Err(_) -> panic("継続を取得できません")

fn main() -> int {
  let parser: Parser<string> = std.parse.string("ok")
  let feeder: Feeder = std.parse.stream.feeder("ok-rest", false)
  let base: StreamingConfig = std.parse.stream.config_v2(8388608, 65536, 65536, 1099511627776, false)
  let lex: LexProfile = std.parse.lex_profile.new(std.parse.spaces0(), std.parse.identifier_profile.ascii_compat())
  let config: StreamingConfig = std.parse.stream.with_lex(base, lex)
  let outcome: StreamOutcome<string> = std.parse.stream.run_stream_v2(parser, feeder, config)
  let continuation: Continuation<string> = take(outcome)
  let _: StreamOutcome<string> = std.parse.stream.resume_v2(continuation, "more")
  let _: StreamOutcome<string> = std.parse.stream.finish_v2(continuation)
  let cancel_pending = std.parse.stream.run_stream_v2(parser, feeder, config)
  let error_pending = std.parse.stream.run_stream_v2(parser, feeder, config)
  let _: StreamOutcome<string> = std.parse.stream.cancel_v2(take(cancel_pending))
  let _: StreamOutcome<string> = std.parse.stream.feeder_error_v2(take(error_pending))
  let _: ParseResult<string> = std.parse.stream.to_result_v2(outcome)
  let _: string = std.parse.stream.status_v2(outcome)
  let _: bytes = std.parse.stream.rest_v2(outcome)
  let _: Result<int, StreamAccessError> = std.parse.stream.received_bytes_v2(outcome)
  let _: Result<int, StreamAccessError> = std.parse.stream.reclaimed_bytes_v2(outcome)
  0
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.parse stream v2 public binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn stream_terminal_operations_move_the_continuation() {
    let report = typecheck_source(
        r#"
use std.parse as Parse

fn close_v1(continuation: Continuation<string>) -> StreamOutcome<string> {
  let _ = Parse.stream.finish(continuation)
  Parse.stream.resume(continuation, "")
}

fn close_v2(continuation: Continuation<string>) -> StreamOutcome<string> {
  let _ = Parse.stream.cancel_v2(continuation)
  Parse.stream.finish_v2(continuation)
}

fn feeder_error(continuation: Continuation<string>) -> StreamOutcome<string> {
  let _ = Parse.stream.feeder_error_v2(continuation)
  Parse.stream.cancel_v2(continuation)
}
"#,
    );
    assert_eq!(report.violations.len(), 3, "{:?}", report.violations);
    assert!(
        report
            .violations
            .iter()
            .all(|violation| { violation.code == "ownership.unique.use_after_move" }),
        "{:?}",
        report.violations
    );
}

#[test]
fn precedence_builder_rejects_assignment_to_a_different_value_type() {
    let report = typecheck_source(
        r#"
use std.parse as Parse

fn wrong() -> PrecedenceBuilder<string> {
  Parse.op.precedence(Parse.ok(1), {})
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "PrecedenceBuilder<Int>をPrecedenceBuilder<Str>として扱えないこと"
    );
}

#[test]
fn std_parse_opbuilder_implicit_import_alias_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.parse.op.OpBuilder

fn main() -> int {
  let builder: OpBuilder = OpBuilder.new()
  let configured: OpBuilder = builder.level(10, :infix_left, ["+"])
  let _: Parser<int> = configured.build(std.parse.ok(1))
  0
}
"#,
    );

    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    let violation = &report.violations[0];
    assert_eq!(violation.code, "api.deprecated_alias");
    assert!(violation.message.contains("std.parse.op.op_builder.new"));
}

#[test]
fn std_parse_then_compatibility_alias_uses_public_surface() {
    let report = typecheck_source(
        r#"
use std.parse as Parse

fn main() -> int {
  let parser: Parser<(int, int)> = Parse.then_(Parse.ok(1), Parse.ok(2))
  let result = Parse.run(parser, "", Parse.run_config.default())
  match result.value with
  | Some((1, 2)) -> 0
  | _ -> 1
}
"#,
    );

    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    let violation = &report.violations[0];
    assert_eq!(violation.code, "api.deprecated_alias");
    assert!(violation.message.contains("正準名は `std.parse.then`"));
}

#[test]
fn std_parse_expect_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.parse as Parse

fn main() -> int {
  let _: Parser<()> = std.parse.expect_keyword("let")
  let _: Parser<()> = std.parse.expect_symbol("=")
  0
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.parse expect binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_parse_fail_with_expectations_binding_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.parse as Parse
use std.collections.list as List

fn parser() -> Parser<int> {
  std.parse.fail_with_expectations(
    "数値として解釈できません",
    List.singleton("number"),
    "oops",
  )
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.parse fail_with_expectations binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_parse_lex_numeric_parsers_require_explicit_radix() {
    let report = typecheck_source(
        r#"
use std.text.char

fn main() -> int {
  let _: Result<int, StringError> = std.parse.parse_i64("42", 10)
  let _: Result<uint, StringError> = std.parse.parse_u64("42", 10)
  let _: Result<float, StringError> = std.parse.parse_f64("42.0")
  0
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.parse numeric parser binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
    for expression in [
        "let _: Result<uint, StringError> = std.parse.parse_u64(\"42\")",
        "let _: Result<int, StringError> = std.parse.parse_u64(\"42\", 10)",
    ] {
        let report = typecheck_source(&format!("fn main() -> int {{\n {expression}\n 0\n}}"));
        assert!(!report.violations.is_empty(), "{expression}");
    }
}

#[test]
fn std_parse_lex_string_lit_returns_parser_of_str() {
    let report = typecheck_source(
        r#"
use std.text.char as Char

fn main() -> int {
  let _: Parser<string> = std.parse.string_lit()
  let _: Parser<string> = std.parse.string_case_insensitive("select")
  let _: Parser<char> = std.parse.satisfy(c => Char.is_xid_start(c))
  let _: Parser<string> = std.parse.take_while(c => Char.is_xid_continue(c))
  0
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.parse lexer-sugar binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_parse_declarative_lexer_pipeline_is_typechecked() {
    let report = typecheck_source(
        r#"
fn main() -> string {
  let result: Result<LexerSpec, string> = std.parse.lexer_spec.decode("{{}}")
  match result with | Ok(lexer) -> std.parse.lexer_output.to_json(std.parse.tokenize(lexer, "fixture", "if x"), true) | Err(message) -> message
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.parse declarative lexer pipelineで違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_parse_choice_and_map_direct_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.parse as Parse

fn main() -> int {
  let _: Parser<int> = std.parse.choice([std.parse.ok(1), std.parse.ok(2)])
  let _: Parser<int> = std.parse.map(std.parse.ok(1), x => x)
  0
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.parse choice/map direct binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_parse_combinator_surface_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.parse as Parse
use std.parse as P

fn parser() -> Parser<int> {
  std.parse.do_notation(bind => {
    let n = bind(std.parse.ok(1))
    std.parse.ok(n)
  })
}

fn main() -> int {
  let _: Parser<string> = std.parse.string("hi")
  let _: Parser<char> = std.parse.char('a')
  let _: Parser<int> = std.parse.choice([std.parse.ok(1), std.parse.ok(2)])
  let _: Parser<int> = std.parse.map(std.parse.ok(1), x => x)
  let _: Parser<int> = std.parse.choice([std.parse.ok(1), std.parse.ok(2)])
  let _: Parser<int> = std.parse.map(std.parse.ok(1), x => x)
  let _: Parser<string> = std.parse.delimited(std.parse.char('['), std.parse.string("x"), std.parse.char(']'))
  let _: Parser<int> = std.parse.skip_r(std.parse.ok(1), std.parse.ok(()))
  let _: Parser<Option<int>> = std.parse.opt(std.parse.ok(1))
  let _: Parser<List<int>> = std.parse.many(std.parse.ok(1))
  let _: Parser<List<int>> = std.parse.sep_by(std.parse.ok(1), std.parse.char(','))
  let _: Parser<int> = parser()
  0
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.parse surface surface binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn mini_lisp_combinator_sample_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.list as List
use std.parse as Parse

fn sc() -> Parser<()> {
  std.parse.whitespace() |> std.parse.skip_many
}

fn sym(token: string) -> Parser<()> = std.parse.symbol(sc(), token)

fn number_token() -> Parser<string> {
  std.parse.token(std.parse.int10(), sc()).map(pair => pair.0)
}

fn raw_symbol_token() -> Parser<string> {
  sym("(").map(_ => "(").or(number_token())
}

fn token_stream() -> Parser<List<string>> {
  std.parse.rule(
    "lisp.tokens",
    sc().skipL(std.parse.many(raw_symbol_token())).skipR(std.parse.eof()),
  )
}

fn main() -> int {
  let _: Parser<List<string>> = token_stream()
  0
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "mini_lisp_combinator sample で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn user_defined_println_takes_precedence_over_the_prelude_alias() {
    let report = typecheck_source(
        r#"
fn println(text: string) -> int {
  41
}

fn main() -> int {
  println("local") + 1
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "user定義printlnがprelude aliasをshadowできること: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
    assert!(report.can_publish_mir());
}

#[test]
fn cst_output_rejects_an_incorrect_ast_field_type() {
    let source = r#"
module Test.CstOutputFieldMismatch

fn invalid(output: CstOutput<int>) -> string {
  output.ast
}

fn main() -> int { 0 }
"#;
    let report = typecheck_source(source);
    assert!(
        !report.violations.is_empty(),
        "CstOutput<Int>.astをStrとして返す型取り違えは拒否すること"
    );

    let literal = typecheck_source(
        r#"
fn invalid(node: CstNode) -> CstOutput<int> {
  { ast: 1, cst: node }
}

fn main() -> int { 0 }
"#,
    );
    assert!(
        literal
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "CstOutputの無検証literal構築はnominal readonly境界で拒否すること: {:?}",
        literal
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_parse_snake_case_canonical_surface_is_typechecked() {
    let report = typecheck_source(
        r#"
use std.text.char as Char

fn main() -> int {
  let value: Parser<int> = std.parse.ok(1)
  let separator: Parser<string> = std.parse.string_case_insensitive(",")
  let trivia: Parser<()> = std.parse.whitespace()
  let _: Parser<int> = std.parse.and_then(value, n => std.parse.ok(n))
  let _: Parser<int> = std.parse.skip_l(trivia, value)
  let _: Parser<int> = std.parse.skip_l_with(trivia, value)
  let _: Parser<int> = std.parse.skip_r(value, trivia)
  let _: Parser<int> = std.parse.skip_r_with(value, trivia)
  let _: Parser<List<int>> = std.parse.sep_by(value, separator)
  let _: Parser<List<int>> = std.parse.sep_by1(value, separator)
  let _: Parser<List<int>> = std.parse.many_till(value, separator)
  let _: Parser<()> = std.parse.not_followed_by(value)
  let _: Parser<string> = std.parse.take_while(c => Char.is_xid_continue(c))
  let _: Parser<()> = std.parse.comment_line("//")
  let _: Parser<()> = std.parse.comment_block("/*", "*/", true)
  let _: Parser<()> = std.parse.skip_many(trivia)
  let _: Parser<()> = std.parse.skip_many(std.parse.string("discarded"))
  let _: Result<int, StringError> = std.parse.parse_i64("42", 10)
  let _: Result<uint, StringError> = std.parse.parse_u64("42", 10)
  let _: Result<float, StringError> = std.parse.parse_f64("42.0")
  let _: Parser<string> = std.parse.string_lit()
  0
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.parse snake_case正準surfaceで違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn p50_parse_test_only_026_accepts_full_signatures_and_audit_effect() {
    let report = typecheck_source(
        r#"
fn main() -> int !{audit} {
  let body: Parser<string> = std.parse.string("x")
  let space: Parser<()> = std.parse.hspace0()
  let _: Parser<string> = std.parse.trace(body)
  let _: Parser<string> = std.parse.trim(space, body)
  let _: Parser<string> = std.parse.trim_with(body, space)
  let _: Parser<char> = std.parse.unicode_category("Lu")
  let _: Parser<char> = std.parse.unicode_property("White_Space")
  let _: Parser<char> = std.parse.unicode_script("Hiragana")
  let _: Parser<()> = std.parse.vspace0()
  std.parse.warn_confusable("aа")
  0
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "026完全型を受理すること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn p50_parse_test_only_026_rejects_mismatched_types() {
    let wrong_type = typecheck_source(
        r#"
fn main() -> int {
  let _: Parser<int> = std.parse.unicode_category("Lu")
  0
}
"#,
    );
    assert!(!wrong_type.violations.is_empty());
}

#[test]
fn p50_parse_test_only_019_accepts_full_whitespace_signatures() {
    let report = typecheck_source(
        r#"
fn main() -> int {
  let _: Parser<()> = std.parse.whitespace()
  0
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "019 whitespace完全型を受理すること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn p50_parse_test_only_019_rejects_mismatched_whitespace_types() {
    let report = typecheck_source(
        r#"
fn main() -> int {
  let _: Parser<string> = std.parse.whitespace()
  0
}
"#,
    );
    assert!(!report.violations.is_empty());
}
