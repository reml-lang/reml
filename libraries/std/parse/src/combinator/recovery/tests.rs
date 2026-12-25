//! Compares recovery control, input, diagnostics, and ownership with the original implementations.
use super::super::*;
use super::{limits, sync_token};
use std::panic::{catch_unwind, AssertUnwindSafe};
#[test]
fn public_recovery_preserves_sync_consumption_restoration_diagnostics_payload_and_saturation() {
    let cfg = RunConfig {
        packrat: false,
        profile: true,
        left_recursion: LeftRecursionStrategy::Auto,
        ..RunConfig::default()
    };
    let until = Parser::with_id(ParserId::from_raw(0x4000_0042), |state| Reply::Ok {
        value: (),
        span: empty_span(state.input()),
        consumed: true,
        committed: true,
        rest: state.input().clone(),
    });
    let parser = fail::<String>("初回").recover_with_payload(
        until,
        "既定".into(),
        RecoverMeta::collect(RecoverAction::Context).with_context("文脈"),
        Some(ParseFixIt::InsertToken {
            token: "欠落".into(),
        }),
    );
    let mut state = ParseState::new("βx", cfg.clone());
    state.recover_config.mode = RecoverMode::Collect;
    state.recover_config.notes = true;
    state.recoveries = usize::MAX;
    match parser.parse(&mut state) {
        Reply::Ok {
            value,
            span,
            consumed,
            committed,
            rest,
        } => {
            assert_eq!(value, "既定");
            assert_eq!(span.start.byte, 0);
            assert_eq!(span.end.byte, 0);
            assert!(consumed && !committed);
            assert_eq!(rest.byte_offset(), 0);
        }
        other => panic!("{other:?}"),
    }
    assert!(state.recovered);
    assert_eq!(state.recoveries, usize::MAX);
    assert_eq!(state.diagnostics.len(), 1);
    assert_eq!(state.diagnostics[0].notes, vec!["文脈".to_string()]);
    assert_eq!(
        state.diagnostics[0].fixits,
        vec![ParseFixIt::InsertToken {
            token: "欠落".into()
        }]
    );
    assert_eq!(
        state.diagnostics[0].recover.as_ref().unwrap().sync,
        Some("".into())
    );
    let parser = fail::<String>("初回").recover(cut_here(), "既定".into());
    let mut state = ParseState::new("x", cfg);
    state.recover_config.mode = RecoverMode::Collect;
    match parser.parse(&mut state) {
        Reply::Err {
            error,
            consumed,
            committed,
        } => {
            assert_eq!(error.message, "recover until が空成功しました");
            assert!(!consumed && !committed);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(state.input().byte_offset(), 0);
    assert!(state.diagnostics.is_empty());
    assert!(!state.recovered);
}
