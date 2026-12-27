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

fn has_violation(report: &TypecheckReport, code: &str) -> bool {
    report
        .violations
        .iter()
        .any(|violation| violation.code == code)
}

#[test]
fn result_constructor_coverage_accounts_for_nested_payloads() {
    let complete = r#"
fn classify(value: Result<int, ArithmeticError>) -> int =
  match value with
  | Ok(value) -> value
  | Err(.DivisionByZero) -> 1
  | Err(_) -> 2
"#;
    let module = parse_module(complete);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let missing = complete.replace("  | Err(_) -> 2\n", "");
    let module = parse_module(&missing);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(has_violation(&report, "pattern.exhaustiveness.missing"));
}

#[test]
fn option_constructor_coverage_combines_nested_variants() {
    let complete = r#"
type Choice = | A | B
fn classify(value: Option<Choice>) -> int =
  match value with
  | Option.None -> 0
  | Some(Choice.A) -> 1
  | Some(Choice.B) -> 2
"#;
    let module = parse_module(complete);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn contextual_variants_follow_the_expected_type_and_support_record_payloads() {
    let source = r#"
type Tree = | Empty | Node { value: int, left: Tree }
type Other = | Empty | Node { label: string }

fn leaf(value: int) -> Tree = .Node { value, left: .Empty }
fn other() -> Other = Other.Node { label: "a" }

fn main() -> int {
  let tree: Tree = .Empty
  let first = leaf(42)
  if let Tree.Node { value, left: .Empty } = first {
    match tree with
    | .Empty -> value
    | .Node(_) -> 0
  } else {
    0
  }
}
"#;
    let module = parse_module(source);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(report.violations.is_empty(), "{:?}", report.violations);
}

#[test]
fn contextual_variant_without_an_expected_owner_reports_a_diagnostic() {
    let module =
        parse_module("type Tree = | Empty\nfn main() -> int {\n  let value = .Empty\n  0\n}\n");
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "type.constructor.context_required"),
        "{:?}",
        report.violations
    );
}

#[test]
fn a_read_borrow_from_a_variant_cannot_escape_as_a_value() {
    let module = parse_module(
        r#"
type Tree = | Empty | Node(int, Tree)
impl Tree {
  fn child(&self) -> &Tree =
    match self with
    | .Empty -> self
    | .Node(_, child) -> child
}
"#,
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "ownership.storage.borrow_escape"),
        "{:?}",
        report.violations
    );
}

#[test]
fn write_borrows_reject_parent_overlap_and_escaping_children() {
    let module = parse_module(
        r#"
type Tree = | Empty | Node { left: Tree }
fn clear(tree: &write Tree) -> () { *tree = .Empty }
fn both(a: &write Tree, b: &write Tree) -> () { clear(a); clear(b) }

fn overlap(tree: &write Tree) -> () =
  match tree with
  | .Empty -> ()
  | .Node { left } -> both(left, tree)

fn duplicate(tree: &write Tree) -> () =
  match tree with
  | .Empty -> ()
  | .Node { left } -> both(left, left)

fn escape(tree: &write Tree) -> &write Tree =
  match tree with
  | .Empty -> tree
  | .Node { left } -> left
"#,
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert_eq!(
        report
            .violations
            .iter()
            .filter(|violation| violation.code == "ownership.storage.borrow_conflict")
            .count(),
        2,
        "{:?}",
        report.violations,
    );
    assert!(
        has_violation(&report, "ownership.storage.borrow_escape"),
        "{:?}",
        report.violations
    );
}

#[test]
fn unreachable_arm_after_total_active_pattern() {
    let source = r#"
pattern (|Total|)(x) = x
fn run(x: int) -> int =
  match x with
  | (|Total|) v -> v
  | _ -> 0
"#;
    let module = parse_module(source);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "pattern.unreachable_arm"),
        "完全 Active Pattern の後続アームは到達不能になるはず"
    );
    assert!(
        !has_violation(&report, "pattern.exhaustiveness.missing"),
        "完全 Active Pattern のみで網羅性は満たされるはず"
    );
}

#[test]
fn slice_without_empty_arm_reports_missing_exhaustiveness() {
    let source = r#"
fn take(xs: Array<int>) -> int =
  match xs with
  | [head, ..tail] -> head
"#;
    let module = parse_module(source);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "pattern.exhaustiveness.missing"),
        "空スライス分岐が無い場合は網羅性警告が出るはず"
    );
}

#[test]
fn wildcard_first_arm_marks_following_range_unreachable() {
    let source = r#"
fn classify(x: int) -> int =
  match x with
  | _ -> 0
  | 1..=2 -> 1
"#;
    let module = parse_module(source);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "pattern.unreachable_arm"),
        "ワイルドカード後の範囲は到達不能として報告されるはず"
    );
}

#[test]
fn sum_type_missing_arm_reports_exhaustiveness() {
    let source = r#"
type Foo = | Bar(int) | Baz
fn classify(x: Foo) -> int =
  match x with
  | Bar(_) -> 1
"#;
    let module = parse_module(source);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        has_violation(&report, "pattern.exhaustiveness.missing"),
        "合成型の分岐が欠ける場合は網羅性診断が必要"
    );
}

#[test]
fn sum_type_all_arms_satisfy_exhaustiveness() {
    let source = r#"
type Foo = | Bar(int) | Baz
fn classify(x: Foo) -> int =
  match x with
  | Bar(_) -> 1
  | Foo.Baz -> 0
"#;
    let module = parse_module(source);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        !has_violation(&report, "pattern.exhaustiveness.missing"),
        "合成型の全分岐がある場合は網羅性診断が不要"
    );
}

#[test]
fn sum_list_payload_combines_empty_and_nonempty_patterns() {
    let source = r#"
type Items<T> = List<T>
type Packet<T> = | Entries(Items<T>)
fn count(packet: Packet<i64>) -> i64 =
  match packet with
  | Packet.Entries([]) -> 0
  | Packet.Entries([head, ..tail]) -> head
"#;
    let module = parse_module(source);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let trailing = format!("{source}  | Packet.Entries(_) -> 1\n");
    let module = parse_module(&trailing);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(has_violation(&report, "pattern.unreachable_arm"));
    assert!(!has_violation(&report, "pattern.exhaustiveness.missing"));
}

#[test]
fn sum_list_payload_requires_all_lengths_and_elements_without_guards() {
    for (body, expected_missing) in [
        ("| Packet.Entries([]) -> 0", true),
        ("| Packet.Entries([head, ..tail]) -> head", true),
        ("| Packet.Entries([]) -> 0\n  | Packet.Entries([1, ..]) -> 1", true),
        ("| Packet.Entries([]) -> 0\n  | Packet.Entries([head, ..tail]) when head > 0 -> head", true),
        ("| Packet.Entries([head, ..tail]) -> head\n  | Packet.Entries([]) -> 0", false),
        ("| Packet.Entries([]) -> 0\n  | Packet.Entries([head]) -> head\n  | Packet.Entries([head, _, ..]) -> head", false),
    ] {
        let source = format!(
            "type Packet = | Entries(List<i64>)\nfn count(packet: Packet) -> i64 =\n  match packet with\n  {body}\n"
        );
        let module = parse_module(&source);
        let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
        assert_eq!(
            has_violation(&report, "pattern.exhaustiveness.missing"),
            expected_missing,
            "{body}\n{:?}",
            report.violations
        );
        assert!(
            report
                .violations
                .iter()
                .all(|violation| violation.code == "pattern.exhaustiveness.missing"),
            "{body}\n{:?}",
            report.violations
        );
        if expected_missing {
            assert!(report.violations.iter().any(|violation| {
                violation.pattern_missing_variants.as_deref() == Some(&["Entries".to_string()])
            }));
        }
    }
}

#[test]
fn sum_list_payload_coverage_includes_the_other_arguments() {
    let source = r#"
type Packet<T> = | Entries(List<T>, bool) | Missing
fn count(packet: Packet<i64>) -> i64 =
  match packet with
  | Packet.Entries([], _) -> 0
  | Packet.Entries([head, ..tail], true) -> head
  | Packet.Entries([head, ..tail], false) -> head
  | Packet.Missing -> -1
"#;
    let module = parse_module(source);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(report.violations.is_empty(), "{:?}", report.violations);

    let missing = source.replace("  | Packet.Entries([head, ..tail], false) -> head\n", "");
    let module = parse_module(&missing);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(has_violation(&report, "pattern.exhaustiveness.missing"));
    assert!(!has_violation(&report, "pattern.unreachable_arm"));
}

#[test]
fn bare_constructor_spelling_binds_the_whole_value() {
    let source = r#"
fn keep(value: Option<int>) -> Option<int> {
  let None = value
  match None with | None -> None
}
"#;
    let module = parse_module(source);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    // let の束縛とアームの返り値は有効。照合位置の単独名だけを警告する。
    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    let warning = &report.violations[0];
    assert_eq!(warning.code, "pattern.binding.variant_name");
    assert_eq!(warning.span.unwrap().start as usize, source.find("None ->").unwrap());
}

#[test]
fn empty_constructor_pattern_requires_its_owner() {
    let source = r#"
fn unwrap(value: Option<int>) -> int =
  match value with | None() -> 0 | Some(payload) -> payload
"#;
    let module = parse_module(source);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(has_violation(&report, "pattern.constructor.owner_required"));
}

#[test]
fn constructor_pattern_requires_a_declared_case_of_the_matched_type() {
    let source = r#"
enum Status = | Ready
enum Other = | Ready
fn qualified(value: Status) -> int =
  match value with | Other.Ready -> 1 | _ -> 0
fn unresolved(value: Status) -> int =
  match value with | missing(payload) -> 1 | _ -> 0
"#;
    let module = parse_module(source);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(has_violation(&report, "type.mismatch"));
    assert!(has_violation(&report, "language.scope.unresolved_ident"));
}

#[test]
fn nested_match_body_does_not_break_outer_sum_exhaustiveness() {
    let source = r#"
type RepeatKind = | ZeroOrMore | OneOrMore
type AnchorKind = | Start | End
type Regex =
  | Literal(string)
  | CharClass(int)
  | Dot
  | Concat(List<Regex>)
  | Alternation(List<Regex>)
  | Repeat(Regex, RepeatKind)
  | Group(Regex)
  | Anchor(AnchorKind)

fn check(regex: Regex) -> bool =
  match regex with
  | Literal(_s) -> true
  | CharClass(_cs) -> true
  | Regex.Dot -> true
  | Concat(_terms) -> true
  | Alternation(_alts) -> true
  | Repeat(_inner, kind) ->
    match kind with
    | RepeatKind.ZeroOrMore -> true
    | RepeatKind.OneOrMore -> true
  | Group(_inner) -> true
  | Anchor(kind) ->
    match kind with
    | AnchorKind.Start -> true
    | AnchorKind.End -> true
"#;
    let module = parse_module(source);
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        !has_violation(&report, "pattern.exhaustiveness.missing"),
        "nested match を含んでも outer sum の網羅性診断は不要: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
    assert!(
        !has_violation(&report, "pattern.unreachable_arm"),
        "nested match を含んでも outer arm が到達不能扱いされないこと: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn patterns_of_unrelated_types_are_rejected() {
    let declarations = r#"
type Choice = | A(int) | B
type Id = int
struct Point { x: int }
"#;
    let check = |ty: &str, pattern: &str| {
        let source = format!(
            "{declarations}fn read(value: {ty}) -> int = match value with | {pattern} -> 1 | _ -> 0\n"
        );
        let module = parse_module(&source);
        TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
    };
    for (ty, pattern) in [
        ("int", "Some(v)"),
        ("int", "Ok(v)"),
        ("Id", "Some(v)"),
        ("bool", "A(v)"),
        ("Choice", "Some(v)"),
        ("Option<int>", "Ok(v)"),
        ("Option<int>", "A(v)"),
        ("Result<int, string>", "Some(v)"),
        ("(int, int)", "Some(v)"),
        ("(int, int)", "(Some(v), _)"),
        ("Option<int>", "Some(Some(v))"),
        ("Option<int>", "1"),
        ("int", "1.5"),
        ("int", "\"a\""),
        ("int", "'a'"),
        ("string", "1"),
        ("int", "()"),
        ("Option<int>", "{ x }"),
    ] {
        let report = check(ty, pattern);
        assert!(
            has_violation(&report, "type.mismatch"),
            "{ty}: {pattern}: {:?}",
            report.violations
        );
    }
    for (ty, pattern) in [
        ("Id", "1"),
        ("Choice", "A(v)"),
        ("Option<Choice>", "Some(A(v))"),
        ("Option<int>", "Some(1)"),
        ("Result<int, string>", "Err(\"a\")"),
        ("float", "1.5"),
        ("char", "'a'"),
        ("Point", "{ x }"),
    ] {
        let report = check(ty, pattern);
        assert!(
            !has_violation(&report, "type.mismatch"),
            "{ty}: {pattern}: {:?}",
            report.violations
        );
    }
}
