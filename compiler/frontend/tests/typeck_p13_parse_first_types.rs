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

fn codes(report: &TypecheckReport) -> Vec<&str> {
    report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

#[test]
fn comment_pair_and_config_trivia_profile_are_read_only_input_records() {
    let report = check(
        r#"
fn pair(start: Str, end: Str, nested: Bool) -> CommentPair {
  { start: start, end: end, nested: nested }
}
fn profile(lines: List<Str>, blocks: List<CommentPair>, doc: Option<Str>) -> ConfigTriviaProfile {
  { line: lines, block: blocks, shebang: true, hash_inline: false, doc_comment: doc }
}
fn pair_start(value: CommentPair) -> Str { value.start }
fn profile_doc(value: ConfigTriviaProfile) -> Option<Str> { value.doc_comment }
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    for source in [
        "fn bad(value: CommentPair) !{mut} { value.nested =  false }",
        "fn bad(value: ConfigTriviaProfile) !{mut} { value.shebang =  false }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"language.record.immutable_assignment"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn binary_uint_allows_field_access_but_rejects_raw_literal_construction() {
    let projection = check(
        r#"
fn width(value: BinaryUInt) -> Int { value.bit_width }
fn bytes(value: BinaryUInt) -> Bytes { value.bytes_be }
"#,
    );
    assert!(
        projection.violations.is_empty(),
        "{:?}",
        projection.violations
    );

    let forged = check(
        "fn bad(width: Int, bytes: Bytes) -> BinaryUInt { { bit_width: width, bytes_be: bytes } }",
    );
    assert!(
        codes(&forged).contains(&"type.mismatch"),
        "{:?}",
        forged.violations
    );
}

#[test]
fn parse_first_opaque_types_reject_raw_values_and_record_literals() {
    for source in [
        "fn bad() -> DemandHint { 0 }",
        "fn bad() -> Feeder { 0 }",
        "fn bad() -> Continuation<Int> { 0 }",
        "fn bad() -> EmbeddedNode<Int> { 0 }",
        "fn bad() -> DemandHint { {} }",
        "fn bad() -> EmbeddedNode<Int> { {} }",
    ] {
        let report = check(source);
        assert!(
            codes(&report).contains(&"type.mismatch"),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn continuation_and_embedded_node_require_one_type_argument() {
    let valid = check(
        r#"
fn continuation(value: Continuation<Int>) -> Continuation<Int> { value }
fn embedded(value: EmbeddedNode<Str>) -> EmbeddedNode<Str> { value }
"#,
    );
    assert!(valid.violations.is_empty(), "{:?}", valid.violations);

    for source in [
        "fn bad(value: Continuation) -> Continuation { value }",
        "fn bad(value: Continuation<Int, Str>) -> Continuation<Int, Str> { value }",
        "fn bad(value: EmbeddedNode) -> EmbeddedNode { value }",
        "fn bad(value: EmbeddedNode<Int, Str>) -> EmbeddedNode<Int, Str> { value }",
    ] {
        assert!(!check(source).violations.is_empty(), "{source}");
    }
}

#[test]
fn continuation_rejects_reuse_after_a_direct_move() {
    let report = check(
        r#"
fn invalid(value: Continuation<Int>) -> Continuation<Int> {
  let transferred = value
  value
}
"#,
    );
    assert!(
        codes(&report).contains(&"ownership.unique.use_after_move"),
        "{:?}",
        report.violations
    );
}

#[test]
fn stream_operations_borrow_the_continuation_and_allow_resuming_after_need_more() {
    let report = check(
        r#"
use std.parse as Parse
fn resume_twice(value: Continuation<Int>, bytes: Bytes) {
  let _ = Parse.stream.resume_bytes(value, bytes)
  let _ = Parse.stream.resume_bytes(value, bytes)
}
"#,
    );
    assert!(
        !codes(&report).contains(&"ownership.unique.use_after_move"),
        "{:?}",
        report.violations
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn feeder_can_be_copied_as_an_immutable_shared_value() {
    let report = check(
        r#"
fn copy(value: Feeder) -> Feeder {
  let copied = value
  value
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn embedded_mode_dot_constructors_keep_the_three_mir_identities() {
    let report = check(
        r#"
fn consume(_mode: EmbeddedMode) -> Int { 0 }
fn main() -> Int {
  let _ = consume(EmbeddedMode.ParallelSafe)
  let _ = consume(EmbeddedMode.SequentialOnly)
  let _ = consume(EmbeddedMode.Exclusive)
  0
}
"#,
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    let mir = serde_json::to_string(&report.mir).expect("serialize MIR");
    for variant in ["ParallelSafe", "SequentialOnly", "Exclusive"] {
        let canonical = format!("\"name\":\"EmbeddedMode::{variant}\"");
        assert_eq!(
            mir.matches(&canonical).count(),
            1,
            "canonical={canonical} mir={mir}"
        );
        for legacy in [
            format!("\"name\":\"{variant}\""),
            format!("\"name\":\"EmbeddedMode.{variant}\""),
        ] {
            assert!(!mir.contains(&legacy), "legacy={legacy} mir={mir}");
        }
    }
    assert_eq!(mir.matches("\"ty\":\"EmbeddedMode\"").count(), 4, "{mir}");
}
