//! ParseResult span sidecar and transfer of nested ownership references.
use super::error_ownership::parse_error_ref_from_ptr;
use super::error_ownership::{reml_parse_error_release, reml_parse_error_retain};
use super::native_strings::string_value_from_str;
use super::{
    dec_ref, inc_ref, reml_parse_error_t, reml_parse_result_t, reml_parse_result_v2_t,
    reml_string_t, unit_value,
};
use crate::callback::OperationResult;
use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{Mutex, OnceLock},
};

struct ParseResultSpanOwner {
    ptr: usize,
    owners: usize,
    attachment: Option<Box<ParseResultSpanAttachment>>,
}

struct ParseResultSpanAttachment {
    diagnostics: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum SpanKey {
    Legacy(usize),
    Attached(usize),
}

static PARSE_RESULT_SPANS: OnceLock<Mutex<HashMap<SpanKey, ParseResultSpanOwner>>> =
    OnceLock::new();

fn parse_result_spans() -> &'static Mutex<HashMap<SpanKey, ParseResultSpanOwner>> {
    PARSE_RESULT_SPANS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn parse_result_identity(result: &reml_parse_result_t) -> usize {
    if result.value.is_null() {
        result.diagnostics as usize
    } else {
        result.value as usize
    }
}

pub(super) fn register_parse_result_span(value: *mut c_void, span: *mut c_void) {
    if value.is_null() || span.is_null() {
        return;
    }
    parse_result_spans()
        .lock()
        .expect("parse result span lock poisoned")
        .insert(
            SpanKey::Legacy(value as usize),
            ParseResultSpanOwner {
                ptr: span as usize,
                owners: 1,
                attachment: None,
            },
        );
}

/// Attaches a span to a compiler result using a distinct identity even when values are shared.
pub(super) fn attach_parse_result_span(
    mut result: reml_parse_result_t,
    span: *mut c_void,
) -> reml_parse_result_t {
    if span.is_null() {
        return result;
    }
    let mut attachment = Box::new(ParseResultSpanAttachment {
        diagnostics: result.diagnostics as usize,
    });
    result.diagnostics = std::ptr::from_mut(attachment.as_mut()).cast();
    parse_result_spans()
        .lock()
        .expect("parse result span lock poisoned")
        .insert(
            SpanKey::Attached(result.diagnostics as usize),
            ParseResultSpanOwner {
                ptr: span as usize,
                owners: 1,
                attachment: Some(attachment),
            },
        );
    result
}

fn span_key(
    result: &reml_parse_result_t,
    spans: &HashMap<SpanKey, ParseResultSpanOwner>,
) -> SpanKey {
    let attached = SpanKey::Attached(result.diagnostics as usize);
    if spans.contains_key(&attached) {
        attached
    } else {
        SpanKey::Legacy(parse_result_identity(result))
    }
}

#[export_name = "reml_std_parse_result_span"]
pub extern "C" fn reml_parse_result_span(result: reml_parse_result_t) -> *mut c_void {
    let spans = parse_result_spans()
        .lock()
        .expect("parse result span lock poisoned");
    spans
        .get(&span_key(&result, &spans))
        .map_or(std::ptr::null_mut(), |span| span.ptr as *mut c_void)
}

/// Retains both nested owners in the ParseResult value ABI.
#[export_name = "reml_std_parse_result_retain"]
pub extern "C" fn reml_parse_result_retain(result: reml_parse_result_t) -> bool {
    let identity = parse_result_identity(&result);
    if identity == 0 {
        return true;
    }
    if result.value != unit_value().ptr() {
        unsafe { inc_ref(result.value) };
    }
    if !retain_span(&result) {
        reml_parse_error_retain(result.diagnostics.cast());
    }
    true
}

impl OperationResult for reml_parse_result_t {
    fn discard(self) -> Self {
        reml_parse_result_release(self);
        Self {
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
        }
    }
}

impl OperationResult for reml_parse_result_v2_t {
    fn discard(self) -> Self {
        let empty = reml_parse_result_t {
            value: self.value,
            diagnostics: self.diagnostics,
        }
        .discard();
        Self {
            value: empty.value,
            diagnostics: empty.diagnostics,
            diagnostic_count: 0,
            ..self
        }
    }
}

/// Consumes one ParseResult ownership reference and destroys the span sidecar on the last release.
#[export_name = "reml_std_parse_result_release"]
pub extern "C" fn reml_parse_result_release(result: reml_parse_result_t) -> bool {
    let identity = parse_result_identity(&result);
    if identity == 0 {
        return true;
    }
    let (attached, released_span) = take_last_span(&result);
    if let Some(span) = released_span {
        unsafe { dec_ref(span.ptr as *mut c_void) };
        if let Some(attachment) = span.attachment {
            reml_parse_error_release(attachment.diagnostics as *mut reml_parse_error_t);
        }
    }
    if result.value != unit_value().ptr() {
        unsafe { dec_ref(result.value) };
    }
    if !attached {
        reml_parse_error_release(result.diagnostics.cast());
    }
    true
}
// Update the sidecar owner count after retaining the native references. This module owns the registry.
fn retain_span(result: &reml_parse_result_t) -> bool {
    let mut spans = parse_result_spans()
        .lock()
        .expect("parse result span lock poisoned");
    let key = span_key(result, &spans);
    if let Some(span) = spans.get_mut(&key) {
        span.owners = span.owners.saturating_add(1);
    }
    matches!(key, SpanKey::Attached(_))
}

// Move the last attachment out before calling any native release function.
fn take_last_span(result: &reml_parse_result_t) -> (bool, Option<ParseResultSpanOwner>) {
    let mut spans = parse_result_spans()
        .lock()
        .expect("parse result span lock poisoned");
    let key = span_key(result, &spans);
    let owner = match spans.get_mut(&key) {
        Some(span) if span.owners > 1 => {
            span.owners -= 1;
            None
        }
        Some(_) => spans.remove(&key),
        None => None,
    };
    (matches!(key, SpanKey::Attached(_)), owner)
}

fn result_diagnostics(result: &reml_parse_result_t) -> *mut reml_parse_error_t {
    parse_result_spans()
        .lock()
        .expect("parse result span lock poisoned")
        .get(&SpanKey::Attached(result.diagnostics as usize))
        .and_then(|span| span.attachment.as_ref())
        .map_or(result.diagnostics.cast(), |attachment| {
            attachment.diagnostics as *mut reml_parse_error_t
        })
}

#[no_mangle]
pub extern "C" fn reml_private_parse_result_recovered_v1(result: reml_parse_result_t) -> bool {
    !result.value.is_null() && !result_diagnostics(&result).is_null()
}

/// Gets the first diagnostic message as a string.
#[export_name = "reml_std_parse_diagnostics_first_message"]
pub extern "C" fn reml_parse_diagnostics_first_message(
    result: reml_parse_result_t,
) -> reml_string_t {
    let message = match parse_error_ref_from_ptr(result_diagnostics(&result)) {
        Some(error) => error.message.as_str(),
        None => "",
    };
    string_value_from_str(message)
}

#[cfg(test)]
pub(super) fn contains_span(identity: usize) -> bool {
    parse_result_spans()
        .lock()
        .unwrap()
        .contains_key(&SpanKey::Legacy(identity))
}

#[cfg(test)]
mod result_span_boundary_tests {
    use super::super::parse_error_into_ptr;
    use super::*;
    use crate::parse::combinator::{InputPosition, ParseError};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    unsafe extern "C" fn release_probe(payload: *mut c_void) {
        let releases = unsafe { Box::from_raw(payload.cast::<Arc<AtomicUsize>>()) };
        releases.fetch_add(1, Ordering::SeqCst);
    }

    fn span_probe(releases: &Arc<AtomicUsize>) -> *mut c_void {
        let payload = Box::into_raw(Box::new(Arc::clone(releases))).cast();
        unsafe { crate::reml_foreign_owner_new(payload, release_probe as *mut c_void) }
    }

    #[test]
    fn unit_pointer_is_not_native_rc_and_span_is_released_only_on_last_alias() {
        let releases = Arc::new(AtomicUsize::new(0));
        let result = reml_parse_result_t {
            value: unit_value().ptr(),
            diagnostics: std::ptr::null_mut(),
        };
        let span = span_probe(&releases);
        register_parse_result_span(result.value, span);
        assert!(reml_parse_result_retain(result));
        assert!(reml_parse_result_release(result));
        assert_eq!(reml_parse_result_span(result), span);
        assert_eq!(releases.load(Ordering::SeqCst), 0);
        assert!(reml_parse_result_release(result));
        assert!(reml_parse_result_span(result).is_null());
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        assert_eq!(unsafe { *unit_value().ptr().cast::<u8>() }, 0);
    }

    #[test]
    fn attached_spans_belong_to_results_instead_of_the_shared_payload() {
        let releases = Arc::new(AtomicUsize::new(0));
        let value = unit_value().ptr();
        let first_span = span_probe(&releases);
        let second_span = span_probe(&releases);
        let first = attach_parse_result_span(
            reml_parse_result_t {
                value,
                diagnostics: std::ptr::null_mut(),
            },
            first_span,
        );
        let diagnostic = parse_error_into_ptr(ParseError::new(
            "recovered",
            InputPosition {
                byte: 0,
                line: 1,
                column: 1,
            },
        ));
        let second = attach_parse_result_span(
            reml_parse_result_t {
                value,
                diagnostics: diagnostic.cast(),
            },
            second_span,
        );
        assert_ne!(first.diagnostics, second.diagnostics);
        assert!(!reml_private_parse_result_recovered_v1(first));
        assert!(reml_private_parse_result_recovered_v1(second));
        assert_eq!(result_diagnostics(&second), diagnostic);
        assert!(reml_parse_result_retain(first));
        assert!(reml_parse_result_release(first));
        assert_eq!(reml_parse_result_span(first), first_span);
        assert_eq!(reml_parse_result_span(second), second_span);
        assert_eq!(releases.load(Ordering::SeqCst), 0);
        assert!(reml_parse_result_release(second));
        assert_eq!(reml_parse_result_span(first), first_span);
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        assert!(reml_parse_result_release(first));
        assert_eq!(releases.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn diagnostics_identity_and_zero_identity_keep_reference_and_cleanup_order() {
        let releases = Arc::new(AtomicUsize::new(0));
        let diagnostics = parse_error_into_ptr(ParseError::new(
            "error",
            InputPosition {
                byte: 0,
                line: 1,
                column: 1,
            },
        ))
        .cast();
        let result = reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics,
        };
        let span = span_probe(&releases);
        register_parse_result_span(diagnostics, span);
        assert_eq!(parse_result_identity(&result), diagnostics as usize);
        assert!(reml_parse_result_retain(result));
        assert!(reml_parse_result_release(result));
        assert_eq!(reml_parse_result_span(result), span);
        assert_eq!(releases.load(Ordering::SeqCst), 0);
        assert!(reml_parse_result_release(result));
        assert!(reml_parse_result_span(result).is_null());
        assert_eq!(releases.load(Ordering::SeqCst), 1);
        let empty = reml_parse_result_t {
            value: std::ptr::null_mut(),
            diagnostics: std::ptr::null_mut(),
        };
        assert!(reml_parse_result_retain(empty));
        assert!(reml_parse_result_release(empty));
        assert!(reml_parse_result_span(empty).is_null());
    }
}
