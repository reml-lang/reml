use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver, TypecheckReport};
use std::fs;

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
fn retired_utf8_conversion_names_are_rejected_in_source() {
    for (path, argument) in [
        ("std.text.as_bytes", "text"),
        ("std.text.bytes.from_slice", "text"),
        ("std.text.bytes.decode_utf8", "bytes"),
    ] {
        let source =
            format!("fn old(text: string, bytes: bytes) {{ let _ = {path}({argument}); }}");
        let report = typecheck_source(&source);
        assert!(
            report
                .violations
                .iter()
                .any(|v| v.code == "language.scope.unresolved_ident"),
            "{path}: {:?}",
            report.violations
        );
    }
}

#[test]
fn normalization_form_dot_constructors_keep_the_four_mir_identities() {
    let report = typecheck_source(
        r#"
fn consume(_form: NormalizationForm) -> int { 0 }

fn main() -> int {
  let _ = consume(NormalizationForm.Nfc)
  let _ = consume(NormalizationForm.Nfd)
  let _ = consume(NormalizationForm.Nfkc)
  let _ = consume(NormalizationForm.Nfkd)
  0
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let mir = serde_json::to_string(&report.mir).expect("serialize MIR");
    for canonical in [
        "NormalizationForm::Nfc",
        "NormalizationForm::Nfd",
        "NormalizationForm::Nfkc",
        "NormalizationForm::Nfkd",
    ] {
        assert!(mir.contains(canonical), "canonical={canonical} mir={mir}");
    }
}

#[test]
fn text_pattern_dot_is_canonical_in_calls_and_patterns() {
    let report = typecheck_source(
        r#"
fn main() -> int {
  match TextPattern.Literal("reml") with
  | TextPattern.Literal(_) -> 42
  | _ -> 0
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let mir = serde_json::to_string(&report.mir).expect("serialize MIR");
    assert!(mir.contains("TextPattern::Literal"), "{mir}");
    let alias_report = typecheck_source("fn example() -> TextPattern { Literal(\"reml\") }");
    assert_eq!(
        alias_report.violations.len(),
        1,
        "{:?}",
        alias_report.violations
    );
    assert_eq!(alias_report.violations[0].code, "api.deprecated_alias");
    assert!(alias_report.violations[0]
        .message
        .contains("TextPattern.Literal"));
}

#[test]
fn text_public_readonly_record_fields_are_readable() {
    let report = typecheck_source(
        r#"
fn grapheme_count(stats: GraphemeStats) -> uint { stats.grapheme_count }
fn primary_script(stats: GraphemeStats) -> string { stats.primary_script }
fn cache_version(stats: GraphemeStats) -> uint { stats.cache_version }
fn string_error_offset(error: StringError) -> int { error.offset }
fn string_error_byte(error: StringError) -> uint { error.byte }
fn string_error_detail(error: StringError) -> string { error.detail }
fn unicode_error_kind(error: UnicodeError) -> UnicodeErrorKind { error.kind }
fn unicode_error_message(error: UnicodeError) -> string { error.message }
fn unicode_error_offset(error: UnicodeError) -> Option<int> { error.offset }
fn unicode_error_phase(error: UnicodeError) -> string { error.phase }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn text_public_readonly_records_cannot_be_forged_with_record_literals() {
    for source in [
        r#"
fn invalid() -> GraphemeStats {
  {
    grapheme_count: 0,
    total_bytes: 0,
    total_display_width: 0,
    avg_width: 0.0,
    emoji_ratio: 0.0,
    primary_script: "unknown",
    primary_ratio: 0.0,
    script_mix_ratio: 0.0,
    rtl_ratio: 0.0,
    cache_hits: 0,
    cache_miss: 0,
    cache_generation: 0,
    cache_version: 0,
    unicode_version: "unknown",
    version_mismatch_evictions: 0,
  }
}
"#,
        r#"
fn invalid() -> StringError {
  { offset: 0, byte: 0, detail: "forged" }
}
"#,
        r#"
fn invalid() -> UnicodeError {
  {
    kind: UnicodeErrorKind.InvalidUtf8,
    message: "forged",
    offset: None,
    phase: "decode",
  }
}
"#,
    ] {
        let report = typecheck_source(source);
        assert!(
            report
                .violations
                .iter()
                .any(|violation| violation.code == "type.mismatch"),
            "operation-generated readonly recordをliteralから偽造できないこと: {:?}",
            report.violations
        );
    }
}

#[test]
fn std_text_builder_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.text as Text

fn main() -> int {
  let _ = Text.empty()
  let _ = Text.is_empty("")
  let b = Text.builder.new()
  let _ = Text.builder.push_str(b, "reml")
  let text = Text.builder.finish(b)
  let _ = Text.len(text)
  let _ = Text.from_int(10)
  let _ = Text.starts_with(text, "re")
  0
}

"#,
    );

    assert!(
        report.violations.is_empty(),
        "std.text binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn text_builder_finish_consumes_unique_owner() {
    let report = typecheck_source(
        r#"
use std.text as Text

fn main() -> int {
  let builder = Text.builder.new()
  let _ = Text.builder.push_str(builder, "once")
  let _ = Text.builder.finish(builder)
  let _ = Text.builder.finish(builder)
  0
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "finish後のTextBuilder再利用を型検査で拒否すること: {:?}",
        report.violations
    );
}

#[test]
fn text_builder_cannot_be_copied_through_owned_function_arguments() {
    let report = typecheck_source(
        r#"
use std.text as Text

fn consume(_builder: TextBuilder) -> int { 0 }

fn main() -> int {
  let builder = Text.builder.new()
  let _ = consume(builder)
  let _ = Text.builder.finish(builder)
  0
}
"#,
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "owned引数渡し後のTextBuilder再利用を拒否すること: {:?}",
        report.violations
    );
}

#[test]
fn text_builder_compile_fail_fixture_rejects_use_after_finish() {
    let source = fs::read_to_string(
        "../../docs/books/programming/examples/V07/compile-fail/text_builder_use_after_finish.reml",
    )
    .expect("compile-fail fixture should exist");
    let report = typecheck_source(&source);
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "module header付きfixtureでもfinish後利用を拒否すること: {:?}",
        report.violations
    );
}

#[test]
fn std_text_pattern_find_replace_are_typechecked() {
    let report = typecheck_source(
        r##"
use std.text as Text
use std.text.unicode as Unicode
use std.text.char

fn normalize(input: string, use_grapheme: bool) -> Result<string, UnicodeError> {
  let pat =
    if use_grapheme {
      TextPattern.GraphemeSeq(Unicode.grapheme.graphemes("emoji"))
    } else {
      TextPattern.Literal("re")
    }
  Text.replace(input, pat, "x")
}

fn main() -> int {
  let literal = TextPattern.Literal("re")
  let grapheme = TextPattern.GraphemeSeq(Unicode.grapheme.graphemes("emoji"))
  let _ = Text.find("reml", literal)
  let _ = Text.find("reml", grapheme)
  let _ = Text.char_at("reml", 0)
  let _ = Text.byte_len("reml")
  let _ = Text.display_width("reml")
  let _ = Text.from_char('r')
  let _ = Text.char.is_digit('1')
  let _ = Text.char.is_alphanumeric('r')
  let _ = Text.char.is_whitespace(' ')
  let _ = Text.char.is_alphabetic('r')
  let _ = Text.char.is_numeric('1')
  let _ = Text.char.is_punctuation('.')
  let _ = Text.char.is_symbol('+')
  let start: uint = 0
  let end: uint = 2
  let span: Utf8ByteRange = { start_byte: start, end_byte: end }
  let _ = Text.slice_by_byte("reml", span)
  let _ = Text.slice_from_byte("reml", 1)
  let _ = Text.split_whitespace("reml language")
  let _ = Text.string.slice_by_scalar("reml", 0, 2)
  let _ = Text.string.slice_from_scalar("reml", 1)
  let _ = Text.string.all("reml", |c| c != 'x')
  let _ = Text.string.char_len("reml")
  let _ = Text.string.char_at("reml", 0)
  let _ = Text.string.chars("reml")
  let _ = Text.string.trim(" reml ")
  let _ = Text.string.split("reml,lang", ",")
  let _ = Text.string.is_empty("")
  let _ = Text.len("reml")
  let _ = Text.from_int(10)
  let _ = Text.string.repeat("#", 3)
  let _ = Text.string.to_lowercase("REML")
  let _ = Text.string.to_uppercase("reml")
  let _ = Unicode.prepare_identifier("reml")
  let _ = Unicode.to_casefold("REML")
  let _ = Unicode.normalize("reml", NormalizationForm.Nfc)
  let _ = Unicode.grapheme.graphemes("e\u{301}")
  let _ = Unicode.grapheme.slice_by_grapheme("e\u{301}", 0, 1)
  let _ = Text.bytes.slice_by_byte(Text.utf8.encode("é"), 0, 1)
  let _ = Unicode.grapheme.display_width("👩‍💻")
  let _ = Text.char.is_xid_start('r')
  let _ = Text.char.is_xid_continue('1')
  let _ = Text.char.utf8_len('r')
  let _ = normalize("reml", false)
  0
}

"##,
    );

    assert!(
        report.violations.is_empty(),
        "std.text / Text.unicode representative binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn unicode_error_kind_seven_canonical_constructors_are_typechecked() {
    let report = typecheck_source(
        r#"
fn consume(_kind: UnicodeErrorKind) -> int { 0 }

fn main() -> int {
  let _ = consume(UnicodeErrorKind.InvalidUtf8)
  let _ = consume(UnicodeErrorKind.UnsupportedScalar)
  let _ = consume(UnicodeErrorKind.UnsupportedLocale)
  let _ = consume(UnicodeErrorKind.InvalidIdentifier)
  let _ = consume(UnicodeErrorKind.InvalidRange)
  let _ = consume(UnicodeErrorKind.DecodeFailure)
  let _ = consume(UnicodeErrorKind.EncodeFailure)
  0
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn std_text_raw_bytes_constructor_preserves_result_carrier() {
    let report = typecheck_source(
        r#"
use std.text.bytes as Bytes
use std.collections.list as List

fn make_raw() -> Result<bytes, UnicodeError> {
  let tail = List.singleton(111)
  let middle = List.push_front(tail, 128)
  Bytes.from_list(List.push_front(middle, 102))
}

fn main() -> int {
  match make_raw() with
  | Ok(raw) ->
      match std.text.utf8.decode(raw) with
      | Ok(_) -> 1
      | Err(_) -> 0
  | Err(_) -> 2
}
"#,
    );
    assert!(
        report.violations.is_empty(),
        "raw Bytes binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_text_gap_closure_sample_s03_typechecks() {
    let source = fs::read_to_string(
        "../../tests/examples/spec-gap-closure/core/text/text-s03-builder-search.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "text-s03-builder-search.reml で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_text_base_text_practical_sample_is_typechecked() {
    let source = fs::read_to_string("../../tests/examples/practical/std_text/base_text/canonical.reml")
        .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std_text base_text practical representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_text_unicode_practical_sample_is_typechecked() {
    let source =
        fs::read_to_string("../../tests/examples/practical/std_text/unicode/grapheme_nfc_mix.reml")
            .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std_text unicode practical representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_text_pretty_extension_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.text.pretty as Pretty

fn main() -> string {
  let doc =
    Pretty.group(
      Pretty.concat(
        Pretty.text("let"),
        Pretty.nest(2, Pretty.concat(Pretty.softline(), Pretty.text("x = 1")))
      )
    )
  Pretty.render(doc, 10)
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Text.pretty extension binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_text_pretty_render_runtime_smoke_is_typechecked() {
    let source = std::fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-text-pretty-render-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);

    assert!(
        report.violations.is_empty(),
        "Text.pretty render runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_text_doc_extension_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.text.doc as Doc

fn main() -> string {
  let source = "/// add\nfn add(a: Int, b: Int) -> Int {{ a + b }}"
  match Doc.extract(source) with
  | Ok(page) -> {
      let _ = Doc.render_html(page)
      let _ = Doc.run_doctest(page)
      Doc.render_markdown(page)
    }
  | Err(_) -> "doc:error"
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Text.doc extension binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_text_doc_practical_sample_is_typechecked() {
    let source = fs::read_to_string("../../tests/examples/practical/std_text_doc/basic_generate_ok.reml")
        .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std_text doc practical representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_text_doc_run_doctest_runtime_smoke_is_typechecked() {
    let source = fs::read_to_string(
        "../../tests/examples/runtime_smoke/std-canonical-text-doc-run-doctest-smoke.reml",
    )
    .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "Text.doc run_doctest runtime smoke で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_text_regex_extension_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.text.regex as Regex

fn main() -> int {
  let options = Regex.options.default()
  let mode = Regex.run_mode.default()
  match Regex.compile("reml", options) with
  | Ok(rx) -> {
      let _ = Regex.is_match(rx, "hello reml")
      let _ = Regex.run(rx, "hello reml", mode)
      0
    }
  | Err(err) -> {
      let _ = Regex.to_diagnostic(err)
      1
    }
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Text.regex extension binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_text_regex_practical_sample_is_typechecked() {
    let source = fs::read_to_string("../../tests/examples/practical/std_text/regex/canonical.reml")
        .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std_text regex practical representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_text_template_extension_bindings_are_typechecked() {
    let report = typecheck_source(
        r#"
use std.collections.map as Map
use std.text.template as Template

fn main() -> int {
  let registry = Template.filter_registry.empty()
  let context: Map<string, string> = Map.empty_map()
  match Template.compile("hello reml", registry) with
  | Ok(program) -> {
      let _ = Template.render_to_string(program, context)
      0
    }
  | Err(err) -> {
      let _ = Template.to_diagnostic(err)
      1
    }
}
"#,
    );

    assert!(
        report.violations.is_empty(),
        "Text.template extension binding で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn std_text_template_practical_sample_is_typechecked() {
    let source = fs::read_to_string("../../tests/examples/practical/std_text/template/canonical.reml")
        .expect("sample file should exist");
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "std_text template practical representative で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
