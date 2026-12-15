//! Builds recovery values and diagnostics independently of host, plan, input, and evaluation state.

use crate::{ByteSpan, MachineFix, PlanDiagnostic, PlanValue, RecoveryAction, Reply};

pub(super) fn insert_recovery_reply(
    value: &PlanValue,
    token: &str,
    recovered_diagnostic: PlanDiagnostic,
    start: usize,
    start_byte: usize,
) -> Reply {
    let recovered_diagnostic = insert_recovery_diagnostic(recovered_diagnostic, token, start_byte);
    Reply {
        value: Some(value.clone()),
        offset: start,
        consumed: false,
        committed: false,
        recovered: true,
        callback_failed: false,
        resource_limited: false,
        diagnostics: vec![recovered_diagnostic],
    }
}

fn insert_recovery_diagnostic(
    mut recovered_diagnostic: PlanDiagnostic,
    token: &str,
    start_byte: usize,
) -> PlanDiagnostic {
    recovered_diagnostic.code = "parse.recovered.insert".into();
    recovered_diagnostic.primary_span = Some(ByteSpan {
        start: start_byte,
        end: start_byte,
    });
    recovered_diagnostic.action = Some(RecoveryAction::Insert {
        token: token.to_owned(),
    });
    recovered_diagnostic.fix = Some(MachineFix {
        span: ByteSpan {
            start: start_byte,
            end: start_byte,
        },
        replacement: token.to_owned(),
        applicable: true,
    });
    recovered_diagnostic
}

pub(super) fn delete_recovery_reply(
    value: &PlanValue,
    recovered_diagnostic: PlanDiagnostic,
    next: usize,
    start_byte: usize,
    end_byte: usize,
) -> Reply {
    let recovered_diagnostic =
        delete_recovery_diagnostic(recovered_diagnostic, start_byte, end_byte);
    Reply {
        value: Some(value.clone()),
        offset: next,
        consumed: true,
        committed: false,
        recovered: true,
        callback_failed: false,
        resource_limited: false,
        diagnostics: vec![recovered_diagnostic],
    }
}

fn delete_recovery_diagnostic(
    mut recovered_diagnostic: PlanDiagnostic,
    start_byte: usize,
    end_byte: usize,
) -> PlanDiagnostic {
    let span = ByteSpan {
        start: start_byte,
        end: end_byte,
    };
    recovered_diagnostic.code = "parse.recovered.delete".into();
    recovered_diagnostic.primary_span = Some(span.clone());
    recovered_diagnostic.action = Some(RecoveryAction::Delete { span: span.clone() });
    recovered_diagnostic.fix = Some(MachineFix {
        span,
        replacement: String::new(),
        applicable: true,
    });
    recovered_diagnostic
}

pub(super) fn skip_recovery_reply(
    value: &PlanValue,
    recovered_diagnostic: PlanDiagnostic,
    sync_offset: usize,
    start: usize,
    start_byte: usize,
    end_byte: usize,
    until_label: std::sync::Arc<str>,
) -> Reply {
    let recovered_diagnostic =
        skip_recovery_diagnostic(recovered_diagnostic, start_byte, end_byte, until_label);
    Reply {
        value: Some(value.clone()),
        offset: sync_offset,
        consumed: sync_offset > start,
        committed: false,
        recovered: true,
        callback_failed: false,
        resource_limited: false,
        diagnostics: vec![recovered_diagnostic],
    }
}

fn skip_recovery_diagnostic(
    mut recovered_diagnostic: PlanDiagnostic,
    start_byte: usize,
    end_byte: usize,
    until_label: std::sync::Arc<str>,
) -> PlanDiagnostic {
    let skipped = ByteSpan {
        start: start_byte,
        end: end_byte,
    };
    recovered_diagnostic.code = "parse.recovered.skip".into();
    recovered_diagnostic.primary_span = Some(skipped.clone());
    recovered_diagnostic.action = Some(RecoveryAction::Skip {
        span: skipped,
        until: until_label,
    });
    recovered_diagnostic
}

#[cfg(test)]
#[path = "recovery_actions_tests.rs"]
mod tests;
