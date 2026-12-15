//! Groups the preserved contract tests by the behavior they cover and retains their bodies, expectations, and shared helpers.

use super::*;

use super::repetition_contract_tests::empty_success_parser;

#[test]
fn four_recovery_modes_distinguish_actions_context_and_progress_boundaries() {
    let subject = symbol(None::<Parser<()>>, "ok").map(|_| 7_i64);
    let sync = symbol(None::<Parser<()>>, ";");
    let cases = [
        (
            subject.clone().recover(sync.clone(), 11),
            RecoverAction::Skip,
            None,
        ),
        (
            subject.clone().recover_until(sync.clone(), 12),
            RecoverAction::Skip,
            None,
        ),
        (
            subject
                .clone()
                .recover_with_context(sync.clone(), "expression", 13),
            RecoverAction::Context,
            Some("expression"),
        ),
        (
            subject.recover_with_default(sync, 14),
            RecoverAction::Default,
            None,
        ),
    ];
    for (index, (parser, action, context)) in cases.into_iter().enumerate() {
        let result = run_with_recovery(&parser, "bad;tail");
        assert_eq!(result.value, Some(11 + index as i64));
        assert!(result.recovered);
        let recover = result.diagnostics[0]
            .recover
            .as_ref()
            .expect("recover metadata");
        assert_eq!(recover.action, Some(action));
        assert_eq!(recover.context.as_deref(), context);
    }

    let parser = symbol(None::<Parser<()>>, "ok")
        .map(|_| 1_i64)
        .recover(empty_success_parser(), 0);
    let result = run_with_recovery(&parser, "bad");
    assert!(result.value.is_none());
    assert!(result
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.message.contains("空成功")));
}

#[test]
fn insertion_recovery_succeeds_without_consuming_and_adds_one_fixit() {
    let subject = symbol(None::<Parser<()>>, "ok").map(|_| 7_i64);
    let sync = symbol(None::<Parser<()>>, ";");
    let parser = subject.recover_with_insert(sync, ")", 9);
    let result = run_with_recovery(&parser, "bad;");
    assert_eq!(result.value, Some(9));
    let span = result.span.expect("insert span");
    assert_eq!(span.start.byte, 0);
    assert_eq!(span.end.byte, 0);
    assert!(result.recovered);
    let diagnostic = &result.diagnostics[0];
    let recover = diagnostic.recover.as_ref().expect("recover metadata");
    assert_eq!(recover.action, Some(RecoverAction::Insert));
    assert_eq!(recover.inserted.as_deref(), Some(")"));
    assert!(matches!(
        diagnostic.fixits.as_slice(),
        [ParseFixIt::InsertToken { token }] if token == ")"
    ));
}
