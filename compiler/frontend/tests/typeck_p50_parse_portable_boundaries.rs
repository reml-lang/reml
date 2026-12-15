use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};

fn parse_module(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result.value.expect("AST")
}

fn typecheck(source: &str) -> TypecheckReport {
    TypecheckDriver::infer_module(Some(&parse_module(source)), &TypecheckConfig::default())
}

#[test]
fn portable_parse_runner_accepts_canonical_combinators() {
    let report = typecheck(
        r#"
fn main() -> Int {
  let limits: ParseLimits = std.parse.parse_limits.new(-1, -1, -1, -1, -1)
  let pure: Parser<Int> = std.parse.ok(7)
  let cut: Parser<Int> = std.parse.cut(pure)
  let mapped: Parser<Str> = std.parse.map(cut, |n| "ok")
  let chosen: Parser<Str> = std.parse.or(mapped, std.parse.ok("fallback"))
  let recovered: Parser<Str> = std.parse.recover(chosen, std.parse.eof(), "recovered")
  let max: Option<Int> = None
  let repeated: Parser<List<Str>> = std.parse.repeat(recovered, 0, max)
  let _: ParseResult<List<Str>> = std.parse.parse_all(repeated, "", limits)
  let _: ParseResultWithRest<List<Str>> = std.parse.parse_prefix(repeated, "tail", limits)
  0
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn obsolete_recovery_types_and_range_signatures_are_rejected() {
    let report = typecheck(
        r#"
fn wrong(parser: Parser<Int>, recovery: Recovery<Int>) -> Parser<Int> {
  std.parse.parser.recover(parser, recovery)
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "未宣言Recovery<T>と2引数recoverを拒否すること"
    );
}

#[test]
fn canonical_parser_and_stream_signatures_preserve_the_state_machine() {
    let report = typecheck(
        r#"
fn parse_after_feeding(
  first: Parser<Int>,
  second: Parser<Str>,
  feeder: Feeder,
  config: StreamingConfig,
  continuation: Continuation<Int>,
  chunk: Str,
) -> StreamOutcome<Int> {
  let _: Parser<(Int, Str)> = std.parse.then(first, second)
  let _: StreamOutcome<Int> = std.parse.stream.run_stream(first, feeder, config)
  std.parse.stream.resume(continuation, chunk)
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn obsolete_mutable_stream_parser_draft_is_rejected() {
    let report = typecheck(
        r#"
fn wrong<T>(parser: StreamParser<T>, chunk: Str) -> StreamOutcome<T> {
  std.parse.stream.feed(parser, chunk)
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "未宣言StreamParser<T>とdraft feed署名を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_16_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn recursive_builder(parser: Parser<Int>) -> Parser<Int> {
  std.parse.or(std.parse.ok(0), parser)
}

fn surfaces(bytes: Bytes, config: RunConfig, profile: RecoveryProfile) -> ParseResult<Int> {
  let _: RecoveryProfile = std.parse.recovery_profile.with_sync_token(profile, ";")
  let recursive: Parser<Int> = std.parse.recursive("expr", recursive_builder)
  let max: Option<Int> = Some(4)
  let _: Parser<List<Int>> = std.parse.repeat(recursive, 1, max)
  let _: Result<Str, StringError> = std.parse.require_nfc("café")
  let named: Parser<Int> = std.parse.rule("expr", recursive)
  let _: Parser<Int> = std.parse.rule_with(named, "expr")
  let _: ParseResult<Int> = std.parse.run(named, "0", config)
  std.parse.run_bytes(named, bytes, config)
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_16_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn main() -> Int {
  let max: Option<Int> = None
  let _: RecoveryProfile = std.parse.recovery_profile.with_sync_token("profile", ";")
  let _: Parser<Int> = std.parse.recursive("expr", std.parse.ok(1))
  let _: Parser<List<Int>> = std.parse.repeat(std.parse.ok(1), "1", max)
  let _: Result<Str, StringError> = std.parse.require_nfc(1)
  let _: Parser<Int> = std.parse.rule(std.parse.ok(1), "expr")
  let _: ParseResult<Int> = std.parse.run(std.parse.ok(1), 0, std.parse.run_config.default())
  let _: ParseResult<Int> = std.parse.run_bytes(std.parse.ok(1), "bytes", std.parse.run_config.default())
  0
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第16 slice の誤ったprofile/builder/bounds/NFC/rule/runner引数を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_01_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn bind(value: Int) -> Parser<Str> { std.parse.string("ok") }

fn surfaces(bytes: Bytes) -> Parser<()> {
  let _: Parser<Str> = std.parse.and_then(std.parse.ok(1), bind)
  let _: Parser<Int> = std.parse.attempt(std.parse.ok(1))
  let _: Parser<Str> = std.parse.between(std.parse.ok(()), std.parse.ok("v"), std.parse.ok(()))
  let _: Parser<()> = std.parse.bol()
  let _: Parser<Int> = std.parse.bytes.any()
  let _: Parser<Int> = std.parse.bytes.byte(65)
  let _: Parser<List<Int>> = std.parse.bytes.bit_fields(bytes, "msb", true)
  std.parse.bytes.bit_pattern(bytes, 4, "msb")
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_01_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn main() -> Int {
  let _: Parser<Int> = std.parse.bytes.byte("65")
  let _: Parser<Int> = std.parse.and_then(std.parse.ok(1), |value| value)
  0
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "誤ったbyte引数とbind返却型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_02_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(bytes: Bytes, body: Parser<Int>) -> Parser<Int> {
  let _: Parser<Int> = std.parse.bytes.byte_range(1, 127)
  let _: Parser<Bytes> = std.parse.bytes.crc32(4, "be")
  let _: Parser<Int> = std.parse.bytes.length_prefixed_u8(body, 255)
  let _: Parser<Int> = std.parse.bytes.length_prefixed_u16_be(body, 4096)
  let _: Parser<Int> = std.parse.bytes.length_prefixed_u16_le(body, 4096)
  let _: Parser<Bytes> = std.parse.bytes.magic(bytes)
  let _: Parser<Int> = std.parse.bytes.remaining()
  std.parse.bytes.signed(4, "le")
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_02_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn main() -> Int {
  let _: Parser<Int> = std.parse.bytes.byte_range("1", 127)
  let _: Parser<Bytes> = std.parse.bytes.crc32(4, true)
  let _: Parser<Int> = std.parse.bytes.length_prefixed_u8(std.parse.ok(1), "255")
  let _: Parser<Bytes> = std.parse.bytes.magic(65)
  0
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第2 slice の誤った byte range / endian / max length / magic 引数を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_03_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces() -> Parser<Int> {
  let _: Parser<Bytes> = std.parse.bytes.take(4)
  let _: Parser<Int> = std.parse.bytes.u8()
  let _: Parser<Int> = std.parse.bytes.u16_be()
  let _: Parser<Int> = std.parse.bytes.u16_le()
  let _: Parser<Int> = std.parse.bytes.u32_be()
  let _: Parser<Int> = std.parse.bytes.u32_le()
  let _: Parser<BinaryUInt> = std.parse.bytes.unsigned_wide(8, "be")
  std.parse.bytes.varint(10)
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_03_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn main() -> Int {
  let _: Parser<Bytes> = std.parse.bytes.take("4")
  let _: Parser<BinaryUInt> = std.parse.bytes.unsigned_wide(8, true)
  let _: Parser<Int> = std.parse.bytes.varint("10")
  0
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第3 slice の誤った引数型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_04_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn add(left: Int, right: Int) -> Int { left + right }
fn is_a(value: Char) -> Bool { value == 'a' }

fn surfaces() -> Parser<Int> {
  let _: Parser<BinaryUInt> = std.parse.bytes.varint_wide(10)
  let _: Parser<Int> = std.parse.bytes.zigzag(10)
  let _: Parser<Int> = std.parse.chainl1(std.parse.ok(1), std.parse.ok(add))
  let _: Parser<Int> = std.parse.chainr1(std.parse.ok(1), std.parse.ok(add))
  let _: Parser<Char> = std.parse.char('a')
  let _: Parser<Char> = std.parse.char_lit()
  let _: Parser<Char> = std.parse.char_where(is_a)
  std.parse.choice([std.parse.ok(1), std.parse.ok(2)])
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_04_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn main() -> Int {
  let _: Parser<BinaryUInt> = std.parse.bytes.varint_wide("10")
  let _: Parser<Int> = std.parse.bytes.zigzag(false)
  let _: Parser<Int> = std.parse.chainl1(std.parse.ok(1), std.parse.ok(1))
  let _: Parser<Char> = std.parse.char("a")
  let _: Parser<Char> = std.parse.char_lit('a')
  let _: Parser<Char> = std.parse.char_where(std.parse.ok(true))
  let _: Parser<Int> = std.parse.choice(std.parse.ok(1))
  0
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第4 slice の誤ったwide/zigzag/chain/char/callback/choice引数を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_05_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(parser: Parser<Int>, config: RunConfig, trivia: ConfigTriviaProfile) -> Parser<()> {
  let _: Parser<Int> = std.parse.column()
  let _: Parser<()> = std.parse.comment_block("/*", "*/", true)
  let _: Parser<()> = std.parse.comment_line("//")
  let _: Parser<Int> = std.parse.config_lexeme(trivia, parser)
  let _: Parser<()> = std.parse.config_symbol(trivia, "=")
  let _: Parser<()> = std.parse.config_trivia(trivia)
  let _: ParseResult<CstOutput<Int>> = std.parse.cst.run_with_cst(parser, "1", config)
  let _: ParseResult<CstOutput<Int>> = std.parse.cst.run_with_cst_shared(parser, "1", config)
  std.parse.config_trivia(trivia)
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_05_rejects_invalid_profile_and_cst_argument_types() {
    let report = typecheck(
        r#"
fn main() -> Int {
  let lex = std.parse.lex_profile.new(std.parse.spaces0(), std.parse.identifier_profile.ascii_compat())
  let _: Parser<()> = std.parse.comment_line(1)
  let _: Parser<()> = std.parse.comment_block("/*", "*/", "true")
  let _: Parser<()> = std.parse.config_trivia(lex)
  let _: ParseResult<CstOutput<Int>> = std.parse.cst.run_with_cst(std.parse.ok(1), "1", 0)
  0
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第5 slice の誤ったcomment/profile/CST引数型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_06_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn build(bind: fn(Parser<Int>) -> Int) -> Parser<Str> {
  let value = bind(std.parse.ok(1))
  std.parse.ok("done")
}

fn surfaces(result: ParseResult<Int>) -> Parser<()> {
  let _: Parser<Int> = std.parse.cut(std.parse.ok(1))
  let _: Parser<()> = std.parse.cut_here()
  let _: Parser<Int> = std.parse.delimited(std.parse.ok(()), std.parse.ok(1), std.parse.ok(()))
  let _: Str = std.parse.diagnostics_first_message(result)
  let _: Parser<Str> = std.parse.do_notation(build)
  let _: Parser<()> = std.parse.eof()
  let _: Parser<()> = std.parse.eol()
  std.parse.expect_keyword("let")
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_06_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn main() -> Int {
  let _: Parser<Int> = std.parse.cut(1)
  let _: Parser<Int> = std.parse.delimited(std.parse.ok(()), 1, std.parse.ok(()))
  let _: Str = std.parse.diagnostics_first_message(std.parse.ok(1))
  let _: Parser<Int> = std.parse.do_notation(std.parse.ok(1))
  let _: Parser<()> = std.parse.expect_keyword(1)
  0
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第6 slice の誤ったparser/result/builder/text引数を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_07_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(error: ParseError) -> Parser<()> {
  let _: Parser<()> = std.parse.expect_symbol("=>")
  let _: Parser<Int> = std.parse.fail("failed")
  let _: Parser<Int> = std.parse.fail_error(error)
  let _: Parser<Int> = std.parse.fail_with_expectations("expected", std.collections.list.singleton("int"), "word")
  let _: Parser<Str> = std.parse.float()
  let _: Parser<()> = std.parse.forbid_bidi_controls()
  let _: Parser<Str> = std.parse.grapheme()
  std.parse.hspace0()
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_07_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn main() -> Int {
  let _: Parser<()> = std.parse.expect_symbol(1)
  let _: Parser<Int> = std.parse.fail(1)
  let _: Parser<Int> = std.parse.fail_error("error")
  let _: Parser<Int> = std.parse.fail_with_expectations("expected", "int", "word")
  let _: Parser<Float> = std.parse.float()
  let _: Parser<Str> = std.parse.hspace0()
  0
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第7 slice の誤ったsymbol/failure/list/float/hspace型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_08_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces() -> Parser<Str> {
  let _: Parser<()> = std.parse.hspace1()
  let _: Parser<Str> = std.parse.identifier()
  let _: IdentifierProfile = std.parse.identifier_profile.ascii_compat()
  let _: IdentifierProfile = std.parse.identifier_profile.unicode()
  let _: Parser<()> = std.parse.indent_eq(1)
  let _: Parser<()> = std.parse.indent_gt(1)
  let _: Parser<Str> = std.parse.int(16)
  std.parse.int10()
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_08_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn main() -> Int {
  let _: Parser<Str> = std.parse.hspace1()
  let _: Parser<()> = std.parse.identifier()
  let _: Str = std.parse.identifier_profile.ascii_compat()
  let _: Parser<()> = std.parse.indent_eq("1")
  let _: Parser<()> = std.parse.indent_gt(false)
  let _: Parser<Int> = std.parse.int("16")
  let _: Parser<Int> = std.parse.int10()
  0
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第8 slice の誤ったhspace/identifier/profile/indent/int型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_09_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(space: Parser<()>, parser: Parser<Int>, profile: LayoutProfile) -> Parser<Int> {
  let _: Parser<(Int, Str)> = std.parse.int_auto()
  let _: Parser<()> = std.parse.keyword(space, "let")
  let _: Parser<()> = std.parse.keyword_with("let", space)
  let _: Parser<Int> = std.parse.label("integer", parser)
  let _: Parser<Int> = std.parse.label_with(parser, "integer")
  let _: Parser<()> = std.parse.layout(profile)
  let _: Parser<()> = std.parse.layout_token(profile, "<indent>")
  std.parse.leading(space, parser)
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_09_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn main() -> Int {
  let space = std.parse.ok(())
  let parser = std.parse.ok(1)
  let _: Parser<Str> = std.parse.int_auto()
  let _: Parser<()> = std.parse.keyword("let", space)
  let _: Parser<()> = std.parse.keyword_with(space, "let")
  let _: Parser<Int> = std.parse.label(parser, "integer")
  let _: Parser<Int> = std.parse.label_with("integer", parser)
  let _: Parser<()> = std.parse.layout("profile")
  let _: Parser<()> = std.parse.layout_token("profile", "<indent>")
  let _: Parser<Int> = std.parse.leading(parser, space)
  0
}
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第9 slice の誤ったtuple/parser/text/profile/leading型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_10_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn transform(value: Int) -> Str { "mapped" }

fn surfaces(
  space: Parser<()>,
  parser: Parser<Int>,
  profile: IdentifierProfile,
  output: LexerOutput,
  item: Located<Int>
) -> Located<Str> {
  let _: LexProfile = std.parse.lex_profile.new(space, profile)
  let _: Parser<Int> = std.parse.lexeme(space, parser)
  let _: Parser<Int> = std.parse.lexeme_with(parser, space)
  let _: Str = std.parse.lexer_output.to_json(output, true)
  let _: Result<LexerSpec, Str> = std.parse.lexer_spec.decode("spec")
  let _: Parser<()> = std.parse.line_ending()
  let _: Parser<Located<Int>> = std.parse.located(parser)
  std.parse.location.map(item, transform)
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_10_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn wrong(value: Str) -> Int { 0 }

fn surfaces(
  space: Parser<()>,
  parser: Parser<Int>,
  profile: IdentifierProfile,
  output: LexerOutput,
  item: Located<Int>
) -> Int {
  let _: Str = std.parse.lex_profile.new(space, profile)
  let _: Parser<Int> = std.parse.lexeme(parser, space)
  let _: Parser<Int> = std.parse.lexeme_with(space, parser)
  let _: Str = std.parse.lexer_output.to_json(output, "lossless")
  let _: LexerSpec = std.parse.lexer_spec.decode("spec")
  let _: Parser<Str> = std.parse.line_ending()
  let _: Parser<Int> = std.parse.located(parser)
  let _: Located<Str> = std.parse.location.map(item, wrong)
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第10 slice の誤ったprofile/parser/output/result/located/callback型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_11_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn transform(value: Int) -> Str { "mapped" }

fn surfaces(parser: Parser<Int>, end: Parser<()>, item: Located<Int>, span: Span) -> Parser<Char> {
  let _: Located<Int> = std.parse.location.merge(item, span)
  let _: Parser<Int> = std.parse.lookahead(parser)
  let _: Parser<List<Int>> = std.parse.many(parser)
  let _: Parser<List<Int>> = std.parse.many1(parser)
  let _: Parser<List<Int>> = std.parse.many_till(parser, end)
  let _: Parser<Str> = std.parse.map(parser, transform)
  let _: Parser<Str> = std.parse.map_with(parser, transform)
  std.parse.none_of("abc")
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_11_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn wrong(value: Str) -> Int { 0 }

fn surfaces(parser: Parser<Int>, item: Located<Int>, span: Span) -> Int {
  let _: Located<Str> = std.parse.location.merge(item, span)
  let _: Parser<Str> = std.parse.lookahead(parser)
  let _: Parser<List<Str>> = std.parse.many(parser)
  let _: Parser<Int> = std.parse.many1(parser)
  let _: Parser<List<Int>> = std.parse.many_till(parser, "end")
  let _: Parser<Int> = std.parse.map(parser, wrong)
  let _: Parser<Int> = std.parse.map_with(parser, wrong)
  let _: Parser<Char> = std.parse.none_of(1)
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第11 slice の誤ったLocated/parser/list/callback/text型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_12_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(
  parser: Parser<Int>,
  bytes: Bytes,
  config: RunConfig,
  span: Span
) -> OpBuilder {
  let _: Parser<()> = std.parse.not_followed_by(parser)
  let _: ParseError = std.parse.numeric_overflow_error("999", "0", "255", "u8", 10, span)
  let _: ParseError = std.parse.numeric_parse_error("x", "invalid digit", span)
  let _: Str = std.parse.observe(parser, "1", config)
  let _: Str = std.parse.observe_bytes(parser, bytes, config)
  let _: Parser<Int> = std.parse.ok(1)
  let _: Parser<Char> = std.parse.one_of("abc")
  std.parse.op.op_builder.new()
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_12_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn surfaces(
  parser: Parser<Int>,
  bytes: Bytes,
  config: RunConfig,
  span: Span
) -> Int {
  let _: Parser<Int> = std.parse.not_followed_by(parser)
  let _: ParseError = std.parse.numeric_overflow_error("999", "0", "255", "u8", span, 10)
  let _: ParseError = std.parse.numeric_parse_error("x", span, "invalid digit")
  let _: Str = std.parse.observe(parser, bytes, config)
  let _: Str = std.parse.observe_bytes(parser, "bytes", config)
  let _: Parser<Str> = std.parse.ok(1)
  let _: Parser<Char> = std.parse.one_of(1)
  let _: Parser<Int> = std.parse.op.op_builder.new()
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第12 slice の誤ったparser/error/input/config/value/character/builder型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_13_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(parser: Parser<Int>, space: Parser<()>) -> ParseLimits {
  let _: PrecedenceBuilder<Int> = std.parse.op.precedence(parser, {})
  let _: Parser<Option<Int>> = std.parse.opt(parser)
  let _: Parser<Int> = std.parse.or(parser, parser)
  let _: Parser<Int> = std.parse.or_with(parser, parser)
  let _: Parser<Int> = std.parse.padded(parser, space)
  let _: Result<Float, StringError> = std.parse.parse_f64("1.5")
  let _: Result<Int, StringError> = std.parse.parse_i64("ff", 16)
  std.parse.parse_limits.new(1024, 64, 32, 128, 256)
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_13_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn surfaces(parser: Parser<Int>, wrong_space: Parser<Str>) -> Int {
  let _: Parser<Int> = std.parse.op.precedence(parser, {})
  let _: Parser<Int> = std.parse.opt(parser)
  let _: Parser<Str> = std.parse.or(parser, parser)
  let _: Parser<Int> = std.parse.or_with(parser, "right")
  let _: Parser<Int> = std.parse.padded(parser, wrong_space)
  let _: Result<Int, StringError> = std.parse.parse_f64("1.5")
  let _: Result<Int, StringError> = std.parse.parse_i64("ff", "16")
  let _: ParseLimits = std.parse.parse_limits.new(1, 2, 3, 4, "5")
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第13 slice の誤ったbuilder/option/parser/space/result/radix/limit型を拒否すること"
    );
}

#[test]
fn parse_test_only_reorganization_slice_28_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(parser: Parser<Int>, sync: Parser<()>) -> Parser<Int> {
  let _: Result<UInt, StringError> = std.parse.parse_u64("ff", 16)
  let _: Parser<Option<Char>> = std.parse.peek()
  let _: Parser<Span> = std.parse.position()
  let _: Parser<Int> = std.parse.preceded(sync, parser)
  let _: Parser<Int> = std.parse.recover(parser, sync, 0)
  let _: Parser<Int> = std.parse.recover_until(parser, sync, 0)
  let _: Parser<Int> = std.parse.recover_with_context(parser, sync, "expression", 0)
  std.parse.recover_with_default(parser, sync, 0)
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_reorganization_slice_28_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn surfaces(parser: Parser<Int>, sync: Parser<()>) -> Int {
  let _: Result<UInt, StringError> = std.parse.parse_u64("ff")
  let _: Parser<Char> = std.parse.peek()
  let _: Parser<Int> = std.parse.position()
  let _: Parser<Int> = std.parse.preceded(parser, sync)
  let _: Parser<Str> = std.parse.recover(parser, sync, 0)
  let _: Parser<Int> = std.parse.recover_until(parser, "sync", 0)
  let _: Parser<Int> = std.parse.recover_with_context(parser, sync, 1, 0)
  let _: Parser<Int> = std.parse.recover_with_default(parser, sync, "fallback")
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "再編第28 slice の誤ったradix/option/span/parser/sync/context/fallback型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_15_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(parser: Parser<Int>, sync: Parser<()>, open: Parser<()>, close: Parser<()>) -> Parser<Int> {
  let _: Parser<Int> = std.parse.recover_with_insert(parser, sync, ")", 0)
  let _: Parser<Int> = std.parse.recovery.panic_block(parser, open, close, 0)
  let _: Parser<Int> = std.parse.recovery.panic_until(parser, sync, 0)
  let _: Parser<Int> = std.parse.recovery.recover_missing(parser, sync, ";", 0)
  let _: Parser<()> = std.parse.recovery.sync_to(sync)
  let collect: RecoveryMode = std.parse.recovery_mode.collect()
  let _: RecoveryMode = std.parse.recovery_mode.fail_fast()
  let _: RecoveryProfile = std.parse.recovery_profile.new(collect, 8)
  parser
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_15_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn surfaces(parser: Parser<Int>, sync: Parser<()>) -> Int {
  let _: Parser<Int> = std.parse.recover_with_insert(parser, sync, 1, 0)
  let _: Parser<Int> = std.parse.recovery.panic_block(parser, sync, 0, 0)
  let _: Parser<Int> = std.parse.recovery.panic_until(parser, "sync", 0)
  let _: Parser<Int> = std.parse.recovery.recover_missing(parser, sync, ";", "fallback")
  let _: Parser<Int> = std.parse.recovery.sync_to(sync)
  let _: RecoveryProfile = std.parse.recovery_mode.collect()
  let _: RecoveryMode = std.parse.recovery_mode.fail_fast(1)
  let _: RecoveryProfile = std.parse.recovery_profile.new(1, "8")
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第15 slice の誤ったtoken/parser/fallback/result/mode/profile型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_14_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(parser: Parser<Int>, tokens: LexerOutput, lex: LexProfile, limits: ParseLimits, recovery: RecoveryProfile) -> Parser<Char> {
  let _: RunConfigBuilder = std.parse.run_config.builder()
  let base: RunConfig = std.parse.run_config.default()
  let lexed: RunConfig = std.parse.run_config.with_lex(base, lex)
  let limited: RunConfig = std.parse.run_config.with_limits(lexed, limits)
  let configured: RunConfig = std.parse.run_config.with_recovery(limited, recovery)
  let _: ParseResultWithRest<Int> = std.parse.run_partial(parser, "input", configured)
  let _: ParseResult<Int> = std.parse.run_tokens(parser, tokens, configured)
  std.parse.satisfy(|c| c == 'x')
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_14_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn surfaces(parser: Parser<Int>, tokens: LexerOutput, lex: LexProfile, limits: ParseLimits, recovery: RecoveryProfile) -> Int {
  let _: RunConfigBuilder = std.parse.run_config.builder(1)
  let _: RunConfigBuilder = std.parse.run_config.default()
  let base: RunConfig = std.parse.run_config.default()
  let _: RunConfig = std.parse.run_config.with_lex(base, limits)
  let _: RunConfig = std.parse.run_config.with_limits(base, recovery)
  let _: RunConfig = std.parse.run_config.with_recovery(base, lex)
  let _: ParseResultWithRest<Int> = std.parse.run_partial(parser, 1, base)
  let _: ParseResult<Int> = std.parse.run_tokens(parser, "tokens", base)
  let _: Parser<Int> = std.parse.satisfy(|c| c == 'x')
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第14 slice の誤ったbuilder/config/profile/input/token/callback/result型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_18_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(item: Parser<Int>, separator: Parser<Str>, trivia: Parser<()>) -> Parser<()> {
  let _: Parser<List<Int>> = std.parse.sep_by(item, separator)
  let _: Parser<List<Int>> = std.parse.sep_by1(item, separator)
  let _: Parser<Int> = std.parse.skip_l(trivia, item)
  let _: Parser<Int> = std.parse.skip_l_with(trivia, item)
  let _: Parser<()> = std.parse.skip_many(item)
  let _: Parser<Int> = std.parse.skip_r(item, trivia)
  let _: Parser<Int> = std.parse.skip_r_with(item, trivia)
  std.parse.space()
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_18_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn surfaces(item: Parser<Int>, separator: Parser<Str>, trivia: Parser<()>) -> Int {
  let _: Parser<List<Str>> = std.parse.sep_by(item, separator)
  let _: Parser<List<Int>> = std.parse.sep_by1(item, "separator")
  let _: Parser<Str> = std.parse.skip_l(trivia, item)
  let _: Parser<Int> = std.parse.skip_l_with(item, trivia)
  let _: Parser<Int> = std.parse.skip_many(item)
  let _: Parser<Str> = std.parse.skip_r(item, trivia)
  let _: Parser<Int> = std.parse.skip_r_with(trivia, item)
  let _: Parser<Char> = std.parse.space()
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第18 slice の誤ったlist/parser/discard/space結果型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_17_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(item: Parser<Int>, continuation: Continuation<Int>, another: Continuation<Int>) -> Parser<()> {
  let _: Parser<()> = std.parse.spaces0()
  let _: Span = std.parse.span(0, 1, 1, 2, 1, 3)
  let _: Span = std.parse.span.empty()
  let _: Parser<(Int, Span)> = std.parse.spanned(item)
  let _: DemandHint = std.parse.stream.DemandHint()
  let _: StreamOutcome<Int> = std.parse.stream.StreamOutcome(42)
  let _: StreamOutcome<Int> = std.parse.stream.cancel(continuation)
  let _: StreamOutcome<Int> = std.parse.stream.cancel_v2(another)
  std.parse.spaces0()
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_17_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn surfaces(item: Parser<Int>, continuation: Continuation<Int>, another: Continuation<Int>) -> Int {
  let _: Parser<Int> = std.parse.spaces0()
  let _: Span = std.parse.span(0, 1, 1, 2, 1, "3")
  let _: Parser<Span> = std.parse.span.empty()
  let _: Parser<(Str, Span)> = std.parse.spanned(item)
  let _: StreamOutcome<Int> = std.parse.stream.DemandHint()
  let _: StreamOutcome<Str> = std.parse.stream.StreamOutcome(42)
  let _: StreamOutcome<Str> = std.parse.stream.cancel(continuation)
  let _: StreamOutcome<Str> = std.parse.stream.cancel_v2(another)
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第17 slice の誤ったspace/span/stream factory/cancel型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_20_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(outcome: StreamOutcome<Int>, continuation: Continuation<Int>, another: Continuation<Int>, bytes: Bytes) -> StreamingConfig {
  let _: StreamingConfig = std.parse.stream.config(8388608, 65536, 65536, 65536, 16)
  let config: StreamingConfig = std.parse.stream.config_v2(8388608, 65536, 65536, 1099511627776, false)
  let _: Result<Continuation<Int>, StreamAccessError> = std.parse.stream.take_continuation(outcome)
  let _: Result<Continuation<Int>, StreamAccessError> = std.parse.stream.take_continuation_v2(outcome)
  let _: Feeder = std.parse.stream.feeder("chunk", false)
  let _: Feeder = std.parse.stream.feeder_bytes(bytes, true)
  let _: StreamOutcome<Int> = std.parse.stream.feeder_error_v2(continuation)
  let _: StreamOutcome<Int> = std.parse.stream.finish(another)
  config
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_20_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn surfaces(outcome: StreamOutcome<Int>, continuation: Continuation<Int>, another: Continuation<Int>, bytes: Bytes) -> Int {
  let _: Feeder = std.parse.stream.config(8388608, 65536, 65536, 65536, 16)
  let _: StreamingConfig = std.parse.stream.config_v2(8388608, 65536, 65536, 1099511627776, "false")
  let _: Result<Continuation<Str>, StreamAccessError> = std.parse.stream.take_continuation(outcome)
  let _: Result<Continuation<Str>, StreamAccessError> = std.parse.stream.take_continuation_v2(outcome)
  let _: Feeder = std.parse.stream.feeder(bytes, false)
  let _: Feeder = std.parse.stream.feeder_bytes("chunk", true)
  let _: StreamOutcome<Str> = std.parse.stream.feeder_error_v2(continuation)
  let _: StreamOutcome<Str> = std.parse.stream.finish(another)
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第20 slice の誤ったconfig/outcome/chunk/terminal型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_21_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(outcome: StreamOutcome<Int>, continuation: Continuation<Int>, another: Continuation<Int>, bytes: Bytes) -> StreamOutcome<Int> {
  let _: StreamOutcome<Int> = std.parse.stream.finish_v2(another)
  let _: Result<Int, StreamAccessError> = std.parse.stream.received_bytes_v2(outcome)
  let _: Result<Int, StreamAccessError> = std.parse.stream.reclaimed_bytes_v2(outcome)
  let _: Bytes = std.parse.stream.rest_v2(outcome)
  let _: StreamOutcome<Int> = std.parse.stream.resume(continuation, "text")
  let _: StreamOutcome<Int> = std.parse.stream.resume_bytes(continuation, bytes)
  let _: StreamOutcome<Int> = std.parse.stream.resume_bytes_v2(continuation, bytes)
  std.parse.stream.resume_v2(continuation, "text")
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_21_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn surfaces(outcome: StreamOutcome<Int>, continuation: Continuation<Int>, another: Continuation<Int>, bytes: Bytes) -> Int {
  let _: StreamOutcome<Str> = std.parse.stream.finish_v2(another)
  let _: Bytes = std.parse.stream.received_bytes_v2(outcome)
  let _: Str = std.parse.stream.reclaimed_bytes_v2(outcome)
  let _: Int = std.parse.stream.rest_v2(outcome)
  let _: StreamOutcome<Int> = std.parse.stream.resume(continuation, bytes)
  let _: StreamOutcome<Int> = std.parse.stream.resume_bytes(continuation, "bytes")
  let _: StreamOutcome<Int> = std.parse.stream.resume_bytes_v2(continuation, "bytes")
  let _: StreamOutcome<Int> = std.parse.stream.resume_v2(continuation, bytes)
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第21 slice の誤ったoutcome/chunk/metric/rest型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_22_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(parser: Parser<Int>, feeder: Feeder, config: StreamingConfig, outcome: StreamOutcome<Int>) -> Parser<Str> {
  let _: StreamOutcome<Int> = std.parse.stream.run_stream(parser, feeder, config)
  let _: StreamOutcome<Int> = std.parse.stream.run_stream_v2(parser, feeder, config)
  let _: Str = std.parse.stream.status(outcome)
  let _: Str = std.parse.stream.status_v2(outcome)
  let _: ParseResult<Int> = std.parse.stream.to_result(outcome)
  let _: ParseResult<Int> = std.parse.stream.to_result_v2(outcome)
  let _: Parser<Str> = std.parse.string("Exact")
  std.parse.string_case_insensitive("Straße")
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_22_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn surfaces(parser: Parser<Int>, feeder: Feeder, config: StreamingConfig, outcome: StreamOutcome<Int>) -> Int {
  let _: StreamOutcome<Str> = std.parse.stream.run_stream(parser, feeder, config)
  let _: StreamOutcome<Int> = std.parse.stream.run_stream_v2(parser, config, feeder)
  let _: Bytes = std.parse.stream.status(outcome)
  let _: Int = std.parse.stream.status_v2(outcome)
  let _: ParseResult<Str> = std.parse.stream.to_result(outcome)
  let _: Str = std.parse.stream.to_result_v2(outcome)
  let _: Parser<Int> = std.parse.string("Exact")
  let _: Parser<Str> = std.parse.string_case_insensitive(1)
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第22 slice の誤ったstream/literal引数・返却型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_23_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
fn surfaces(space: Parser<()>) -> Parser<Str> {
  let _: Parser<Str> = std.parse.string_lit()
  let _: Parser<Str> = std.parse.string_multiline(true)
  let _: Parser<Str> = std.parse.string_raw()
  let _: Parser<Str> = std.parse.string_raw_hash(2)
  let _: Parser<()> = std.parse.symbol(space, "+")
  let _: Parser<()> = std.parse.symbol_with("-", space)
  let _: Parser<Str> = std.parse.take(3)
  std.parse.take_codepoints(2)
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_23_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn surfaces(space: Parser<Int>) -> Int {
  let _: Parser<Int> = std.parse.string_lit()
  let _: Parser<Str> = std.parse.string_multiline(1)
  let _: Parser<Bytes> = std.parse.string_raw()
  let _: Parser<Str> = std.parse.string_raw_hash("2")
  let _: Parser<()> = std.parse.symbol(space, "+")
  let _: Parser<()> = std.parse.symbol_with("-", space)
  let _: Parser<Bytes> = std.parse.take(3)
  let _: Parser<Str> = std.parse.take_codepoints(false)
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第23 slice の誤ったliteral/symbol/take引数・返却型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_24_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
use std.parse as Parse

fn surfaces(left: Parser<Int>, right: Parser<Str>, end: Parser<Char>, space: Parser<()>) -> Parser<Str> {
  let _: Parser<Str> = std.parse.take_while(|c| c == 'あ')
  let _: Parser<Str> = std.parse.take_while1(|c| c == 'い')
  let _: Parser<Int> = std.parse.terminated(left, end)
  let _: Parser<(Int, Str)> = std.parse.then(left, right)
  let _: Parser<(Int, Str)> = std.parse.then_with(left, right)
  let _: Parser<Str> = std.parse.till(end)
  let _: Parser<(Int, Span)> = std.parse.token(left, space)
  let _: Parser<Str> = Parse.token_any
  std.parse.till(end)
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_24_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn surfaces(left: Parser<Int>, right: Parser<Str>, end: Parser<Char>, bad_space: Parser<Int>) -> Int {
  let _: Parser<Str> = std.parse.take_while(|c| c)
  let _: Parser<Int> = std.parse.take_while1(|c| c == 'い')
  let _: Parser<Str> = std.parse.terminated(left, end)
  let _: Parser<(Str, Int)> = std.parse.then(left, right)
  let _: Parser<Int> = std.parse.then_with(left, right)
  let _: Parser<Int> = std.parse.till(end)
  let _: Parser<(Int, Span)> = std.parse.token(left, bad_space)
  let _: Parser<Int> = std.parse.token_any
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第24 sliceの誤ったcallback/parser/tuple/space/token型を拒否すること"
    );
}

#[test]
fn parse_test_only_slice_25_preserves_eight_full_signatures() {
    let report = typecheck(
        r#"
use std.parse as Parse

fn surfaces(specification: LexerSpec, parser: Parser<TokenView>) -> LexerOutput {
  let _: Parser<TypedToken<Str>> = std.parse.token_decode(parser, |token| token.lexeme)
  let _: Parser<Str> = std.parse.token_kind(7)
  let _: Parser<Str> = std.parse.token_lexeme("name")
  let _: Parser<Span> = Parse.token_position
  let _: Parser<TokenView> = Parse.token_view_any
  let _: Parser<TokenView> = std.parse.token_view_kind(7)
  let _: Parser<TokenView> = std.parse.token_view_lexeme("name")
  std.parse.tokenize(specification, "fixture", "name")
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        report.violations.is_empty(),
        "{:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn parse_test_only_slice_25_rejects_invalid_argument_types() {
    let report = typecheck(
        r#"
fn surfaces(specification: LexerSpec, parser: Parser<TokenView>) -> Int {
  let _: Parser<TypedToken<Int>> = std.parse.token_decode(parser, |token| token.lexeme)
  let _: Parser<Str> = std.parse.token_kind("7")
  let _: Parser<TokenView> = std.parse.token_lexeme("name")
  let _: Parser<Int> = std.parse.token_position
  let _: Parser<Str> = std.parse.token_view_any
  let _: Parser<TokenView> = std.parse.token_view_kind("7")
  let _: Parser<Str> = std.parse.token_view_lexeme("name")
  let _: LexerOutput = std.parse.tokenize("specification", "fixture", "name")
  0
}

fn main() -> Int { 0 }
"#,
    );
    assert!(
        !report.violations.is_empty(),
        "第25 sliceの誤ったdecoder/kind/value/token view/tokenize型を拒否すること"
    );
}
