//! Independent copy of the original Reply and ParseResult models.
use super::super::*;
impl<T> ParseResult<T> {
    fn before_from_value(value: T, span: Span) -> Self {
        Self {
            value: Some(value),
            span: Some(span),
            diagnostics: Vec::new(),
            recovered: false,
            legacy_error: None,
            profile: None,
        }
    }
    fn before_from_error(error: ParseError, legacy_result: bool) -> Self {
        Self {
            value: None,
            span: None,
            diagnostics: vec![error.clone()],
            recovered: false,
            legacy_error: legacy_result.then_some(error),
            profile: None,
        }
    }
    fn before_extend_diagnostics(&mut self, diagnostics: Vec<ParseError>) {
        self.diagnostics.extend(diagnostics);
    }
    fn before_guard_diagnostics(&self) -> Vec<GuardDiagnostic> {
        self.diagnostics
            .iter()
            .map(ParseError::to_guard_diagnostic)
            .collect()
    }
}
fn before_reply_progress<T>(reply: &Reply<T>, start_offset: usize) -> usize {
    match reply {
        Reply::Ok { rest, .. } => rest.byte_offset(),
        Reply::Err { .. } => start_offset,
    }
}
fn before_parse_result_to_guard_diagnostics<T>(result: &ParseResult<T>) -> Vec<GuardDiagnostic> {
    result.before_guard_diagnostics()
}
fn before_parse_errors_to_guard_diagnostics(errors: &[ParseError]) -> Vec<GuardDiagnostic> {
    errors.iter().map(ParseError::to_guard_diagnostic).collect()
}
fn error(bits: usize) -> ParseError {
    let mut value = ParseError::new(
        format!("β\0-{bits}"),
        InputPosition {
            byte: bits,
            line: 0,
            column: usize::MAX,
        },
    );
    if bits & 1 != 0 {
        value = value.with_code("reply-model.fixture");
    }
    if bits & 2 != 0 {
        value = value.with_expected_tokens(["β", "", "β"]);
    }
    if bits & 4 != 0 {
        value = value.with_source_dsl("β\0");
    }
    if bits & 8 != 0 {
        value = value
            .with_fixit(ParseFixIt::InsertToken { token: "".into() })
            .with_note("尾");
    }
    if bits & 16 != 0 {
        value =
            value.with_recover(RecoverMeta::collect(RecoverAction::Context).with_context("文脈"));
    }
    if bits & 32 != 0 {
        value = value
            .with_extension("parser.position", json!({"override":true}))
            .with_extension("custom", json!(["β", null]));
    }
    value
}
fn compare<T: fmt::Debug>(old: &ParseResult<T>, current: &ParseResult<T>) {
    assert_eq!(format!("{old:?}"), format!("{current:?}"));
    assert_eq!(
        format!("{:?}", old.before_guard_diagnostics()),
        format!("{:?}", current.guard_diagnostics())
    );
    assert_eq!(
        format!("{:?}", before_parse_result_to_guard_diagnostics(old)),
        format!("{:?}", parse_result_to_guard_diagnostics(current))
    );
    assert_eq!(
        format!(
            "{:?}",
            before_parse_errors_to_guard_diagnostics(&old.diagnostics)
        ),
        format!(
            "{:?}",
            parse_errors_to_guard_diagnostics(&current.diagnostics)
        )
    );
}
#[test]
fn result_construction_diagnostic_transfer_and_projection_preserve_fields_order_and_duplicates() {
    for bits in 0..64 {
        for legacy in [false, true] {
            let original = error(bits);
            let mut old = ParseResult::<String>::before_from_error(original.clone(), legacy);
            let mut current = ParseResult::<String>::from_error(original, legacy);
            compare(&old, &current);
            assert_eq!(current.legacy_error.is_some(), legacy);
            assert!(!current.recovered);
            assert_eq!(current.diagnostics.len(), 1);
            assert!(current.profile.is_none());
            let extra = vec![error(bits ^ 63), error(bits), error(bits ^ 63)];
            old.before_extend_diagnostics(extra.clone());
            current.extend_diagnostics(extra);
            compare(&old, &current);
            assert_eq!(current.diagnostics.len(), 4);
            let snapshot = format!("{current:?}");
            let guards = current.guard_diagnostics();
            assert_eq!(guards.len(), 4);
            assert_eq!(format!("{current:?}"), snapshot);
            old.before_extend_diagnostics(Vec::new());
            current.extend_diagnostics(Vec::new());
            compare(&old, &current);
            old.recovered = true;
            current.recovered = true;
            old.profile = Some(ParserProfile::default());
            current.profile = Some(ParserProfile::default());
            compare(&old, &current);
            let span = Span::new(
                InputPosition {
                    byte: bits,
                    line: 0,
                    column: 1,
                },
                InputPosition {
                    byte: bits + 3,
                    line: 7,
                    column: usize::MAX,
                },
            );
            let old = ParseResult::before_from_value("β\0".to_string(), span.clone());
            let current = ParseResult::from_value("β\0".to_string(), span.clone());
            compare(&old, &current);
            assert_eq!(current.value.as_deref(), Some("β\0"));
            assert_eq!(current.span, Some(span));
            assert!(current.diagnostics.is_empty());
            assert!(current.guard_diagnostics().is_empty());
            assert_eq!(current.legacy_error, None);
            assert!(!current.recovered);
            assert!(current.profile.is_none());
        }
    }
}
#[test]
fn reply_progress_uses_absolute_success_offset_or_failure_start_regardless_of_consumption() {
    for start in [0, 1, usize::MAX] {
        for offset in [0, 1, 2, 7, usize::MAX] {
            for consumed in [false, true] {
                for committed in [false, true] {
                    let mut rest = Input::new("β\n");
                    rest.byte_offset = offset;
                    let weak = Arc::downgrade(&rest.source);
                    let reply = Reply::Ok {
                        value: (),
                        span: Span::new(
                            InputPosition {
                                byte: 99,
                                line: 3,
                                column: 4,
                            },
                            InputPosition {
                                byte: 0,
                                line: 7,
                                column: 8,
                            },
                        ),
                        consumed,
                        committed,
                        rest,
                    };
                    assert_eq!(
                        before_reply_progress(&reply, start),
                        reply_progress(&reply, start)
                    );
                    assert_eq!(reply_progress(&reply, start), offset);
                    assert_eq!(weak.strong_count(), 1);
                    drop(reply);
                    assert_eq!(weak.strong_count(), 0);
                    let reply = Reply::<()>::Err {
                        error: error(63),
                        consumed,
                        committed,
                    };
                    assert_eq!(
                        before_reply_progress(&reply, start),
                        reply_progress(&reply, start)
                    );
                    assert_eq!(reply_progress(&reply, start), start);
                }
            }
        }
    }
}
#[derive(Debug)]
struct MoveOnly {
    bytes: Vec<u8>,
    drops: Arc<std::sync::atomic::AtomicUsize>,
}
impl Drop for MoveOnly {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
    }
}
#[test]
fn result_transfers_noncloneable_value_and_diagnostics_and_retains_original_legacy_error() {
    let drops = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let bytes = Vec::with_capacity(32);
    let ptr = bytes.as_ptr();
    let value = MoveOnly {
        bytes,
        drops: drops.clone(),
    };
    let span = empty_span(&Input::new(""));
    let result = ParseResult::from_value(value, span.clone());
    assert_eq!(result.value.as_ref().unwrap().bytes.as_ptr(), ptr);
    assert_eq!(result.value.as_ref().unwrap().bytes.capacity(), 32);
    assert_eq!(drops.load(Ordering::SeqCst), 0);
    drop(result);
    assert_eq!(drops.load(Ordering::SeqCst), 1);
    let mut message = String::with_capacity(32);
    message.push('β');
    let ptr = message.as_ptr();
    let original = ParseError::new(message, span.start);
    let mut result = ParseResult::<()>::from_error(original, true);
    assert_eq!(result.legacy_error.as_ref().unwrap().message.as_ptr(), ptr);
    assert_eq!(result.legacy_error.as_ref().unwrap().message.capacity(), 32);
    assert_ne!(result.diagnostics[0].message.as_ptr(), ptr);
    assert_eq!(result.diagnostics[0].message, "β");
    assert_eq!(result.diagnostics[0].message.capacity(), "β".len());
    result.diagnostics.reserve(32);
    let ptr = result.diagnostics.as_ptr();
    let cap = result.diagnostics.capacity();
    let next = error(0);
    let message = next.message.as_ptr();
    result.extend_diagnostics(vec![next]);
    assert_eq!(result.diagnostics.as_ptr(), ptr);
    assert_eq!(result.diagnostics.capacity(), cap);
    assert_eq!(result.diagnostics[1].message.as_ptr(), message);
    assert!(std::any::type_name::<Reply<()>>().contains("parse::combinator::Reply"));
    assert!(std::any::type_name::<ParseResult<()>>().contains("parse::combinator::ParseResult"));
}
