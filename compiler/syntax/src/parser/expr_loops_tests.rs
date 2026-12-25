use super::*;

#[test]
fn do_bodies_use_expressions_or_an_assignment_statement() {
    use crate::parser::{ParserDriver, StmtKind};

    for head in ["for x in xs", "while ready()", "while let Some(x) = next()"] {
        for (source_body, expected_assignment) in [("(work())", false), ("total[0] = 42", true)] {
            let source = format!("fn run() = {head} do {source_body}");
            let parsed = ParserDriver::parse(&source);
            assert!(
                parsed.diagnostics.is_empty(),
                "{source}: {:?}",
                parsed.diagnostics
            );
            let module = parsed.value.expect("ループを含むモジュール");
            let body = match &module.functions[0].body.kind {
                ExprKind::For { end, .. } => end,
                ExprKind::While { body, .. } => body,
                kind => panic!("ループを期待: {kind:?}"),
            };
            if expected_assignment {
                let ExprKind::Block { statements, .. } = &body.kind else {
                    panic!("代入文を含むブロックを期待: {body:?}");
                };
                assert_eq!(statements.len(), 1);
                assert!(matches!(statements[0].kind, StmtKind::Assign { .. }));
            } else {
                assert!(matches!(body.kind, ExprKind::Call { .. }), "{body:?}");
            }
        }
    }
}

#[test]
fn loop_separators_are_distinct_from_retired_effect_do() {
    use crate::diagnostic::DiagnosticSeverity;
    use crate::parser::ParserDriver;

    for source in [
        "fn run() = do State::get()",
        "fn run() = while false do do State::get()",
        "fn run() = for x in xs do",
        "fn run() = while ready() do let x = 0",
        "fn run() = while let Some(x) = next() do",
    ] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.severity_or_default() == DiagnosticSeverity::Error),
            "{source}: {:?}",
            parsed.diagnostics
        );
    }
}

#[test]
fn rejects_retired_clauses_and_keeps_same_named_calls() {
    use crate::parser::ParserDriver;

    for clause in [
        "invariant(true)",
        "decreases(n)",
        "invariant(n >= 0) decreases(n)",
    ] {
        let source = format!("fn run(n: i64) {{ while n > 0 {clause} {{ () }} }}");
        let result = ParserDriver::parse(&source);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains("証明節は廃止")),
            "{source}: {:?}",
            result.diagnostics
        );
    }
    let source = "fn run() { while false do invariant(true); decreases(42) }";
    let result = ParserDriver::parse(source);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
}
