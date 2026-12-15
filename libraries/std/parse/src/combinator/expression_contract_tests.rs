//! Groups the preserved contract tests by the behavior they cover and retains their bodies, expectations, and shared helpers.

use super::*;

#[test]
fn nonassoc_level_rejects_a_second_operator_without_relying_on_eof() {
    let atom = symbol(None::<Parser<()>>, "n").map(|_| 1_i64);
    let operator =
        symbol(None::<Parser<()>>, "<").map(|_| Arc::new(|_: i64, _: i64| 1_i64) as BinaryOp<i64>);
    let parser = expr_builder(
        atom,
        vec![ExprOpLevel {
            infixn: vec![operator],
            ..ExprOpLevel::default()
        }],
        ExprBuilderConfig {
            space: None,
            operand_label: None,
            commit_style: ExprCommit::CommitOperators,
        },
    );

    assert!(run(&parser, "n<n", &RunConfig::default()).value.is_some());
    assert!(run(&parser, "n<n<n", &RunConfig::default()).value.is_none());
}
