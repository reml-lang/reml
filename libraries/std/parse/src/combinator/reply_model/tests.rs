//! Independent copy of the original Reply and ParseResult models.
use super::super::*;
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
