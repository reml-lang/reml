//! Tracks Rust Box ownership of ParseError and its structured diagnostic sidecar.
use super::{reml_parse_error_t, ParseError, PlanDiagnostic};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

static STRUCTURED_PARSE_DIAGNOSTICS: OnceLock<Mutex<HashMap<usize, Vec<PlanDiagnostic>>>> =
    OnceLock::new();

static PARSE_ERROR_OWNER_COUNTS: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();

fn structured_parse_diagnostics() -> &'static Mutex<HashMap<usize, Vec<PlanDiagnostic>>> {
    STRUCTURED_PARSE_DIAGNOSTICS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn parse_error_owner_counts() -> &'static Mutex<HashMap<usize, usize>> {
    PARSE_ERROR_OWNER_COUNTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Converts a `ParseError` into an FFI handle.
pub(super) fn parse_error_into_ptr(error: ParseError) -> *mut reml_parse_error_t {
    let ptr = Box::into_raw(Box::new(error)) as *mut reml_parse_error_t;
    parse_error_owner_counts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(ptr as usize, 1);
    ptr
}

/// Gets a `ParseError` from an FFI handle.
pub(super) fn parse_error_from_ptr(ptr: *mut reml_parse_error_t) -> Option<ParseError> {
    if ptr.is_null() {
        return None;
    }
    let registered = parse_error_owner_counts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .contains_key(&(ptr as usize));
    registered.then(|| unsafe { &*(ptr as *const ParseError) }.clone())
}

/// Borrows a `ParseError` through an FFI handle.
pub(super) fn parse_error_ref_from_ptr(
    ptr: *mut reml_parse_error_t,
) -> Option<&'static ParseError> {
    if ptr.is_null() {
        return None;
    }
    Some(unsafe { &*(ptr as *const ParseError) })
}

pub(super) fn register_structured_diagnostics(
    ptr: *mut reml_parse_error_t,
    diagnostics: Vec<PlanDiagnostic>,
) {
    if ptr.is_null() || diagnostics.is_empty() {
        return;
    }
    structured_parse_diagnostics()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(ptr as usize, diagnostics);
}

pub(super) fn structured_diagnostic_count(ptr: *mut reml_parse_error_t) -> usize {
    if ptr.is_null() {
        return 0;
    }
    structured_parse_diagnostics()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&(ptr as usize))
        .map(Vec::len)
        .unwrap_or(1)
}

pub(super) fn clone_structured_diagnostics(ptr: *mut reml_parse_error_t) -> Vec<PlanDiagnostic> {
    if ptr.is_null() {
        return Vec::new();
    }
    structured_parse_diagnostics()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&(ptr as usize))
        .cloned()
        .unwrap_or_default()
}

#[cfg(test)]
pub(super) fn structured_diagnostics_json(ptr: *mut reml_parse_error_t) -> String {
    if ptr.is_null() {
        return "[]".into();
    }
    structured_parse_diagnostics()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&(ptr as usize))
        .and_then(|diagnostics| serde_json::to_string(diagnostics).ok())
        .unwrap_or_else(|| "[]".into())
}

/// Releases the `ParseError` handle.
///
/// # Notes
///
/// - A null pointer is a no-op.
#[export_name = "reml_std_parse_error_release"]
pub extern "C" fn reml_parse_error_release(_error: *mut reml_parse_error_t) {
    if _error.is_null() {
        return;
    }
    let last_owner = take_last_error_owner(_error as usize);
    if last_owner {
        release_error_payload(_error);
    }
}

/// Retains one shared ownership reference to the ParseError handle.
#[export_name = "reml_std_parse_error_retain"]
pub extern "C" fn reml_parse_error_retain(error: *mut reml_parse_error_t) -> bool {
    if error.is_null() {
        return true;
    }
    let mut owners = parse_error_owner_counts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let count = owners.entry(error as usize).or_insert(1);
    *count = count.saturating_add(1);
    true
}
// Leave the owner lock before dropping the sidecar and Box.
fn take_last_error_owner(identity: usize) -> bool {
    let mut owners = parse_error_owner_counts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match owners.get_mut(&identity) {
        Some(count) if *count > 1 => {
            *count -= 1;
            false
        }
        Some(_) => {
            owners.remove(&identity);
            true
        }
        None => true,
    }
}

// Drop the Box after removing the metadata and dropping the removal statement's temporaries.
fn release_error_payload(_error: *mut reml_parse_error_t) {
    structured_parse_diagnostics()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .remove(&(_error as usize));
    unsafe {
        drop(Box::from_raw(_error as *mut ParseError));
    }
}

#[cfg(test)]
pub(super) fn owner_count(identity: usize) -> Option<usize> {
    parse_error_owner_counts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&identity)
        .copied()
}

#[cfg(test)]
mod parse_error_owner_boundary_tests {
    use super::super::{DiagnosticCause, DiagnosticSeverity, InputPosition};
    use super::*;
    use std::collections::BTreeMap;

    fn error() -> ParseError {
        ParseError::new(
            "a\0界",
            InputPosition {
                byte: 7,
                line: 2,
                column: 3,
            },
        )
        .with_code("parse.borrowed")
        .with_expected_tokens(["item"])
    }

    fn diagnostic(code: &'static str) -> PlanDiagnostic {
        PlanDiagnostic {
            code: code.into(),
            message: Some("a\0界".into()),
            severity: DiagnosticSeverity::Error,
            cause: DiagnosticCause::Syntactic,
            unexpected: None,
            expected: Default::default(),
            context: Default::default(),
            secondary_spans: Vec::new(),
            primary_span: None,
            action: None,
            stage: Some("parser".into()),
            notes: Vec::new(),
            extensions: BTreeMap::new(),
            fix: None,
        }
    }

    #[test]
    fn registered_owner_alias_retains_sidecar_and_owned_clone_survives_last_drop() {
        let ptr = parse_error_into_ptr(error());
        let clone = parse_error_from_ptr(ptr).unwrap();
        let diagnostics = vec![diagnostic("parse.first"), diagnostic("parse.second")];
        let expected = serde_json::to_string(&diagnostics).unwrap();
        register_structured_diagnostics(ptr, diagnostics);
        assert!(reml_parse_error_retain(ptr));
        reml_parse_error_release(ptr);
        assert_eq!(structured_diagnostic_count(ptr), 2);
        assert_eq!(structured_diagnostics_json(ptr), expected);
        assert_eq!(parse_error_ref_from_ptr(ptr).unwrap().position.byte, 7);
        reml_parse_error_release(ptr);
        assert!(parse_error_from_ptr(ptr).is_none());
        assert_eq!(structured_diagnostics_json(ptr), "[]");
        assert_eq!(structured_diagnostic_count(ptr), 1);
        assert_eq!(clone.message, "a\0界");
        assert_eq!(clone.expected_tokens, ["item"]);
    }

    #[test]
    fn null_and_unregistered_owned_box_preserve_legacy_behavior() {
        let null = std::ptr::null_mut();
        assert!(reml_parse_error_retain(null));
        reml_parse_error_release(null);
        assert!(parse_error_from_ptr(null).is_none());
        assert!(parse_error_ref_from_ptr(null).is_none());
        assert_eq!(structured_diagnostic_count(null), 0);
        register_structured_diagnostics(null, vec![diagnostic("parse.null")]);
        assert_eq!(structured_diagnostics_json(null), "[]");
        let ptr = Box::into_raw(Box::new(error())).cast::<reml_parse_error_t>();
        assert!(parse_error_from_ptr(ptr).is_none());
        assert_eq!(parse_error_ref_from_ptr(ptr).unwrap().message, "a\0界");
        register_structured_diagnostics(ptr, vec![diagnostic("parse.unregistered")]);
        register_structured_diagnostics(ptr, Vec::new());
        assert_eq!(structured_diagnostic_count(ptr), 1);
        reml_parse_error_release(ptr);
        assert_eq!(structured_diagnostics_json(ptr), "[]");
    }
}
