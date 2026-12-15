use reml_frontend::parser::ast::LiteralKind;
use reml_frontend::parser::{ParserDriver, ParserOptions, RunConfig};
use reml_frontend::semantics::mir::MirExprKind;
use reml_frontend::typeck::{
    ComptimeCacheOptions, TypecheckConfig, TypecheckDriver, TypecheckReport,
};

fn check(source: &str) -> TypecheckReport {
    check_with_config(source, &TypecheckConfig::default())
}

fn check_with_config(source: &str, config: &TypecheckConfig) -> TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    TypecheckDriver::infer_module(parsed.value.as_ref(), config)
}

#[test]
fn recompiles_changed_inputs_and_recovers_from_invalid_cached_values() {
    use sha2::{Digest, Sha256};
    use std::fs;
    let cache = tempfile::tempdir().unwrap();
    let mut config = TypecheckConfig {
        comptime_cache: Some(ComptimeCacheOptions {
            directory: cache.path().to_path_buf(),
            target: "native-test".into(),
        }),
        ..Default::default()
    };
    let source = r#"
comptime let BASE = 40
fn main() -> (Int, Bytes) = comptime { (BASE + 2, std.text.utf8.encode("任意")) }
"#;
    let checked = |source: &str, config: &TypecheckConfig| {
        let report = check_with_config(source, config);
        assert!(report.is_success(), "{:?}", report.violations);
        serde_json::to_value(report.mir).unwrap()
    };
    let original = checked(source, &config);
    let paths = || {
        fs::read_dir(cache.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect::<Vec<_>>()
    };
    let entries = paths();
    assert_eq!(entries.len(), 2);
    for path in &entries {
        let mut bytes = fs::read(path).unwrap();
        bytes.push(b'\n');
        fs::write(path, bytes).unwrap();
    }
    assert_eq!(checked(source, &config), original);
    assert!(entries
        .iter()
        .all(|path| fs::read(path).unwrap().ends_with(b"\n")));

    let cached_tuple = entries
        .iter()
        .find(|path| {
            let contents: serde_json::Value =
                serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            contents["value"]["kind"] == "tuple"
        })
        .unwrap();
    fs::write(cached_tuple, b"{").unwrap();
    assert_eq!(checked(source, &config), original);
    let mut repaired: serde_json::Value =
        serde_json::from_slice(&fs::read(cached_tuple).unwrap()).unwrap();
    assert_eq!(repaired["value"]["kind"], "tuple");
    let wrong_type = serde_json::json!({"kind": "bool", "value": true});
    repaired["value_sha256"] = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&wrong_type).unwrap())
    )
    .into();
    repaired["value"] = wrong_type;
    fs::write(cached_tuple, serde_json::to_vec(&repaired).unwrap()).unwrap();
    assert_eq!(checked(source, &config), original);
    let repaired: serde_json::Value =
        serde_json::from_slice(&fs::read(cached_tuple).unwrap()).unwrap();
    assert_eq!(repaired["value"]["kind"], "tuple");
    assert!(checked(&source.replace("40", "41"), &config) != original);
    assert_eq!(paths().len(), 4);

    config.comptime_cache.as_mut().unwrap().target = "wasm-test".into();
    assert_eq!(checked(source, &config), original);
    assert_eq!(paths().len(), 6);
}

#[test]
fn embeds_the_result_of_a_checked_block_without_runtime_operations() {
    let report = check(
        r#"
fn main() -> Int = comptime {
  let buffer = Buffer([0, 0])
  let view = std.collections.buffer.view(buffer)
  var index = 0
  while index < 2 {
    buffer[index] = 40 + index
    index = index + 1
  }
  let prior = view[1]
  comptime { prior + 1 }
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let main = &report.mir.functions[0];
    assert_eq!(main.exprs.len(), 1);
    assert!(matches!(
        &main.exprs[0].kind,
        MirExprKind::Literal(literal) if matches!(literal.value, LiteralKind::Int { value: 42, .. })
    ));
    assert!(main.effects.is_empty());
}

#[test]
fn checks_builtin_copy_for_a_resized_buffer_in_a_comptime_declaration() {
    let report = check(
        r#"
use std.collections.buffer as Work

comptime let ANSWER = {
  let allocated: Result<Buffer<int>, CollectError> = Work.with_capacity(8)
  match allocated with
  | Ok(buffer) -> {
    let increased = Work.reserve(buffer, 16)
    Work.push(buffer, 41)
    let decreased = Work.shrink_to_fit(buffer)
    match (increased, decreased) with
    | (Ok(_), Ok(_)) -> Work.len(buffer) + buffer[0]
    | _ -> 0
  }
  | Err(_) -> 0
}

fn main() -> int { ANSWER }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let main = report
        .mir
        .functions
        .iter()
        .find(|f| f.name == "main")
        .unwrap();
    assert!(main.exprs.iter().any(|expr| matches!(
        &expr.kind,
        MirExprKind::Literal(literal) if matches!(literal.value, LiteralKind::Int { value: 42, .. })
    )));
    assert!(main.exprs.iter().all(|expr| expr.std_api_id.is_none()));
    assert!(main.effects.is_empty());
}

#[test]
fn embeds_frozen_lists_and_rejects_mutable_results() {
    let report = check(
        r#"
pub let saved: List<Int> = comptime {
  let buffer = Buffer([0])
  buffer[0] = 42
  std.collections.buffer.freeze(buffer)
}
fn main() -> Int = 0
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let initializer = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "__reml_module_binding__saved")
        .unwrap();
    assert!(initializer.exprs.iter().any(|expr| matches!(
        &expr.kind,
        MirExprKind::Array { elements } if elements.len() == 1
    )));
    assert!(initializer
        .exprs
        .iter()
        .all(|expr| expr.std_api_id.is_none()));
    let rejected = check("let saved = comptime { Slot(1) }\nfn main() -> Int = 0");
    assert!(rejected
        .violations
        .iter()
        .any(|error| error.code == "comptime.result_not_embeddable"));
}

#[test]
fn embeds_exact_byte_sequences_without_runtime_conversion() {
    let report = check(
        r#"
use std.text.bytes as ByteOps
comptime let OCTETS = std.collections.buffer.freeze(Buffer([65, 0, 255, 42]))
pub comptime let RAW: Bytes = match ByteOps.from_list(OCTETS) with
  | Ok(value) -> value
  | Err(_) -> std.text.utf8.encode("")
pub comptime let EMPTY: Bytes = std.text.utf8.encode("")
pub fn raw() -> Bytes = comptime { RAW }
pub fn empty() -> Bytes = comptime { EMPTY }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    for (name, expected) in [("raw", &[65, 0, 255, 42][..]), ("empty", &[][..])] {
        let function = report
            .mir
            .functions
            .iter()
            .find(|f| f.name == name)
            .unwrap();
        assert_eq!(function.exprs.len(), 1);
        assert!(matches!(
            &function.exprs[0].kind,
            MirExprKind::Literal(literal)
                if matches!(&literal.value, LiteralKind::Bytes { value } if value == expected)
        ));
        assert!(function.effects.is_empty());
    }
}

#[test]
fn rejects_runtime_dependencies_and_reports_evaluation_failures() {
    for (source, code) in [
        (
            "fn f(runtime: Int) -> Int = comptime { if true then 42 else runtime }",
            "comptime.runtime_dependency",
        ),
        (
            "fn main() -> Int = comptime { return 42 }",
            "comptime.control_escape",
        ),
        (
            "fn main() -> Int = comptime { let buffer = Buffer([42]); buffer[1] }",
            "comptime.evaluation_failed",
        ),
        (
            "fn main() -> Int = comptime { while true { () }; 42 }",
            "comptime.resource_limit",
        ),
    ] {
        let report = check(source);
        assert!(
            report.violations.iter().any(|error| error.code == code),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn sample_mode_checks_a_top_level_comptime_expression() {
    let config = RunConfig {
        allow_top_level_expr: true,
        ..RunConfig::default()
    };
    let parsed = ParserDriver::parse_with_options_and_run_config(
        "comptime { let buffer = Buffer([42]); buffer[1] }",
        ParserOptions::from_run_config(&config),
        config,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert!(report
        .violations
        .iter()
        .any(|error| error.code == "comptime.evaluation_failed"));
}

#[test]
fn resolves_named_values_before_signatures_and_infers_fixed_lengths() {
    let report = check(
        r#"
pub comptime let WIDTH = BASE + 1
comptime let ROW: [Int; WIDTH] = [40, 42]
comptime let BASE: Int = 1
type Row = Int[WIDTH]
fn second<T>(row: T[WIDTH]) -> T = row[1]
fn main() -> Int {
  let row: Row = ROW
  let width = comptime { WIDTH }
  second(row) + width - 2
}
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    assert!(report
        .mir
        .functions
        .iter()
        .any(|function| { function.name == "second" && function.params[0].ty.ends_with("; 2]") }));
    let initializer = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "__reml_module_binding__WIDTH")
        .unwrap();
    assert!(matches!(
        &initializer.exprs[0].kind,
        MirExprKind::Literal(literal) if matches!(literal.value, LiteralKind::Int { value: 2, .. })
    ));
}

#[test]
fn checks_trait_signatures_using_the_evaluated_array_lengths() {
    let source = r#"
comptime let WIDTH = 2
trait Measure<T> { fn measure(value: T) -> Int; }
impl Measure<[Int; WIDTH]> for [Int; WIDTH] {
  fn measure(value: [Int; 0x02]) -> Int = value[1]
}

fn main() -> Int {
  let row: [Int; WIDTH] = [40, 42]
  Measure.measure(row)
}
"#;
    let report = check(source);
    assert!(report.is_success(), "{:?}", report.violations);

    let report = check(&source.replace("0x02", "3"));
    assert!(report
        .violations
        .iter()
        .any(|error| error.code == "typeclass.impl.signature_mismatch"));
}

#[test]
fn evaluates_the_associated_value_of_the_selected_impl() {
    let report = check(
        r#"
comptime let ANSWER = Width.WIDTH
comptime let BASE = 40
trait Width<T> {
  comptime let BASE_WIDTH: Int = BASE
  comptime let WIDTH: Int
}
impl Width<Int> for Int {
  comptime let WIDTH: Int = Width.BASE_WIDTH + 2
}
fn main() -> Int = comptime { ANSWER }
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let main = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap();
    assert!(main.exprs.iter().any(|expr| matches!(
        &expr.kind,
        MirExprKind::Literal(literal) if matches!(literal.value, LiteralKind::Int { value: 42, .. })
    )));
}

#[test]
fn checks_associated_value_stages_and_cycles() {
    for (source, code) in [
        (
            "trait Limits<T> { comptime let MAX: Int; }\nimpl Limits<Int> for Int { const MAX: Int = 1; }",
            "comptime.associated_stage_mismatch",
        ),
        (
            "trait Limits<T> { comptime let FIRST: Int; comptime let SECOND: Int; }\n\
             impl Limits<Int> for Int { comptime let FIRST: Int = Limits.SECOND; comptime let SECOND: Int = Limits.FIRST; }",
            "comptime.dependency_cycle",
        ),
        (
            "let runtime = 42\ntrait Limits<T> { comptime let MAX: Int; }\nimpl Limits<Int> for Int { comptime let MAX: Int = runtime; }",
            "comptime.runtime_dependency",
        ),
    ] {
        let report = check(source);
        assert!(
            report.violations.iter().any(|error| error.code == code),
            "{source}: {:?}",
            report.violations,
        );
    }
}

#[test]
fn projects_a_concrete_comptime_associated_value_into_an_array_type() {
    let report = check(
        r#"
trait Width<T> { comptime let WIDTH: Int; }
impl Width<Int> for Int { comptime let WIDTH: Int = 2; }
impl Width<Bool> for Bool { comptime let WIDTH: Int = 1; }
comptime let SAVED: [Int; <Int as Width<Int>>::WIDTH] = [40, 41]
type Pair = [Int; <Int as Width<Int>>::WIDTH]
type Single = Int[<Bool as Width<Bool>>::WIDTH]
fn last(row: Pair, first: Single) -> Int = row[1] + first[0]
fn main() -> Int = last(SAVED, [1])
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let last = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "last")
        .unwrap();
    assert!(last.params[0].ty.ends_with("; 2]"));
    assert!(last.params[1].ty.ends_with("; 1]"));
}
#[test]
fn resolves_implementation_heads_that_depend_on_staged_values() {
    let report = check(
        r#"
trait Width<T> { comptime let N: Int; }
trait Count<T> { comptime let N: Int; }
trait Final<T> { comptime let N: Int; }
impl Final<[Int; <[Int; 2] as Count<[Int; 2]>>::N]> for [Int; 3] {
  comptime let N: Int = 2
}
impl Count<[Int; <Bool as Width<Bool>>::N]> for [Int; <Bool as Width<Bool>>::N] {
  comptime let N: Int = 3
}
impl Width<Bool> for Bool { comptime let N: Int = 2; }
type Values = [Int; <[Int; 3] as Final<[Int; 3]>>::N]
fn answer(values: Values) -> Int = values[1]
fn main() -> Int = answer([40, 42])
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
    let answer = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "answer")
        .unwrap();
    assert!(answer.params[0].ty.ends_with("; 2]"));
}

#[test]
fn detects_a_cycle_through_an_implementation_head() {
    let source = r#"
comptime let WIDTH = Count.N
trait Count<T> { comptime let N: Int; }
impl Count<[Int; WIDTH]> for [Int; WIDTH] { comptime let N: Int = 2; }
fn main() -> Int = 0
"#;
    for ready in ["", "impl Count<Int> for Int { comptime let N: Int = 2; }\n"] {
        let source = source.replace("fn main", &format!("{ready}fn main"));
        let report = check(&source);
        let cycle = report
            .violations
            .iter()
            .find(|error| error.code == "comptime.dependency_cycle")
            .unwrap_or_else(|| panic!("{:?}", report.violations));
        assert!(cycle.message.contains("impl Count<[Int; WIDTH]>"));
        assert!(cycle.notes.iter().any(|note| note.span.is_some()));
    }
}

#[test]
fn detects_a_cycle_through_an_implementation_requirement() {
    let report = check(
        r#"
comptime let WIDTH = Count.N
trait Ready<T> {}
impl Ready<[Int; WIDTH]> for [Int; WIDTH] {}
trait Count<T> { comptime let N: Int; }
impl Count<[Int; 2]> for [Int; 2] where [Int; 2]: Ready<[Int; 2]> {
  comptime let N: Int = 2
}
fn main() -> Int = 0
"#,
    );
    assert!(
        report.violations.iter().any(|error| {
            error.code == "comptime.dependency_cycle"
                && error.message.contains("impl Ready<[Int; WIDTH]>")
        }),
        "{:?}",
        report.violations
    );
}

#[test]
fn resolves_an_explicit_projection_with_a_different_head_still_pending() {
    let report = check(
        r#"
trait Count<T> { comptime let N: Int; }
impl Count<Int> for Int { comptime let N: Int = 2; }
comptime let ROW: [Int; <Int as Count<Int>>::N] = [40, 42]
comptime let WIDTH = ROW[0] - 38
impl Count<[Int; WIDTH]> for [Int; WIDTH] { comptime let N: Int = 3; }
fn main() -> Int = ROW[1]
"#,
    );
    assert!(report.is_success(), "{:?}", report.violations);
}

#[test]
fn rejects_cycles_runtime_lengths_and_non_integer_lengths() {
    for (source, code) in [
        (
            "comptime let A = B + 1\ncomptime let B = A + 1",
            "comptime.dependency_cycle",
        ),
        (
            "comptime let ROW: Int[WIDTH] = [42]\ncomptime let WIDTH = ROW[0]",
            "comptime.dependency_cycle",
        ),
        (
            "let runtime = 2\nfn take(xs: Int[runtime]) -> Int = xs[0]",
            "comptime.length_unresolved",
        ),
        (
            "let runtime = 2\ncomptime let answer = runtime + 1",
            "comptime.runtime_dependency",
        ),
        (
            "comptime let WIDTH = -1\nfn take(xs: Int[WIDTH]) -> Int = xs[0]",
            "comptime.length_invalid",
        ),
        (
            "comptime let WIDTH = true\nfn take(xs: Int[WIDTH]) -> Int = xs[0]",
            "comptime.length_invalid",
        ),
        (
            "comptime let WIDTH = 2\nfn take(xs: [Int; WIDTH]) -> Int = xs[0]\nfn main() -> Int = take([1, 2, 3])",
            "type.mismatch",
        ),
        (
            "comptime let width = 2\nfn f(width: Int) -> Int = comptime { width }",
            "comptime.runtime_dependency",
        ),
    ] {
        let report = check(source);
        assert!(
            report.violations.iter().any(|error| error.code == code),
            "{source}: {:?}",
            report.violations
        );
    }
}

#[test]
fn evaluation_is_optional_and_cache_keys_include_the_evaluator_version() {
    let cache = tempfile::tempdir().unwrap();
    let mut config = TypecheckConfig {
        comptime_cache: Some(ComptimeCacheOptions {
            directory: cache.path().to_path_buf(),
            target: "evaluation-test".into(),
        }),
        ..Default::default()
    };
    let source = "fn main() -> Int = comptime { 40 + 2 }";
    let first = check_with_config(source, &config);
    assert!(first.is_success(), "{:?}", first.violations);
    let entries = || std::fs::read_dir(cache.path()).unwrap().count();
    let initial = entries();
    assert!(initial > 0);
    let mut evaluator = config.comptime_evaluator.take().unwrap();
    assert!(check_with_config("fn main() -> Int = 42", &config).is_success());
    let disabled = check_with_config(source, &config);
    assert!(disabled
        .violations
        .iter()
        .any(|issue| issue.code == "comptime.evaluation_failed"));
    assert_eq!(initial, entries());
    evaluator.version = "different-rules/1";
    config.comptime_evaluator = Some(evaluator);
    assert!(check_with_config(source, &config).is_success());
    assert!(entries() > initial);
}
