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
            .map(|diagnostic| &diagnostic.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("ASTを取得できるはず")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

fn assert_success(source: &str) {
    let report = typecheck_source(source);
    assert!(
        report.violations.is_empty() && report.can_publish_mir(),
        "共有error型が型検査できること: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn diagnostic_builder_owner_cannot_be_finished_twice_or_reused() {
    assert_success(
        r#"
fn valid_transfer() -> int {
  let builder = std.errors.diagnostic.builder("transfer")
  let forwarded = builder
  let _ = forwarded.finish()
  0
}

fn valid_setter_transfer() -> int {
  let builder = std.errors.diagnostic.builder("setter transfer")
  let updated = std.errors.diagnostic.with_code(builder, "updated.code")
  let _ = std.errors.diagnostic.finish(updated)
  0
}

fn valid_exclusive_branch(flag: bool) -> int {
  let builder = std.errors.diagnostic.builder("branch transfer")
  let _ = if flag then {
    let _ = std.errors.diagnostic.finish(builder)
    0
  } else {
    let _ = std.errors.diagnostic.finish(builder)
    0
  }
  0
}

fn forward(builder: DiagnosticBuilder) -> DiagnosticBuilder { builder }

fn valid_return_transfer() -> int {
  let builder = std.errors.diagnostic.builder("return transfer")
  let returned = forward(builder)
  let _ = std.errors.diagnostic.finish(returned)
  0
}
"#,
    );

    let double_finish = typecheck_source(
        r#"
fn invalid() -> int {
  let builder = std.errors.diagnostic.builder("single use")
  let _ = builder.finish()
  let _ = builder.finish()
  0
}
"#,
    );
    assert!(
        double_finish
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "double finishを拒否すること: {:?}",
        double_finish.violations
    );

    let use_after_finish = typecheck_source(
        r#"
fn invalid() -> int {
  let builder = std.errors.diagnostic.builder("single use")
  let _ = std.errors.diagnostic.finish(builder)
  let _ = std.errors.diagnostic.with_code(builder, "late.code")
  0
}
"#,
    );
    assert!(
        use_after_finish
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "finish後の再利用を拒否すること: {:?}",
        use_after_finish.violations
    );

    let alias_reuse = typecheck_source(
        r#"
fn invalid() -> int {
  let builder = std.errors.diagnostic.builder("single owner")
  let forwarded = builder
  let _ = forwarded.finish()
  let _ = builder.finish()
  0
}
"#,
    );
    assert!(
        alias_reuse
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "alias経由の二重消費を拒否すること: {:?}",
        alias_reuse.violations
    );

    let parameter_reuse = typecheck_source(
        r#"
fn consume_twice(builder: DiagnosticBuilder) -> int {
  let _ = std.errors.diagnostic.finish(builder)
  let _ = std.errors.diagnostic.finish(builder)
  0
}
"#,
    );
    assert!(
        parameter_reuse
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "引数として受けたownerの二重消費を拒否すること: {:?}",
        parameter_reuse.violations
    );

    let call_transfer_reuse = typecheck_source(
        r#"
fn consume(builder: DiagnosticBuilder) -> int {
  let _ = std.errors.diagnostic.finish(builder)
  0
}

fn invalid() -> int {
  let builder = std.errors.diagnostic.builder("call transfer")
  let _ = consume(builder)
  let _ = std.errors.diagnostic.finish(builder)
  0
}
"#,
    );
    assert!(
        call_transfer_reuse
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "関数引数へ移譲したownerの再利用を拒否すること: {:?}",
        call_transfer_reuse.violations
    );

    let branch_join_reuse = typecheck_source(
        r#"
fn invalid(flag: bool) -> int {
  let builder = std.errors.diagnostic.builder("branch join")
  let _ = if flag then {
    let _ = std.errors.diagnostic.finish(builder)
    0
  } else {
    0
  }
  let _ = std.errors.diagnostic.finish(builder)
  0
}
"#,
    );
    assert!(
        branch_join_reuse
            .violations
            .iter()
            .any(|violation| violation.code == "ownership.unique.use_after_move"),
        "一経路で消費されたownerの分岐後再利用を拒否すること: {:?}",
        branch_join_reuse.violations
    );
}
