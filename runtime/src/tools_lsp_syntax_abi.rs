//! Typed Arc ownership, input decoding, and public ABI for syntax tools and LSP.
use crate::{
    reml_get_type_tag, runtime_collect_ptr_list, runtime_string_from_abi, runtime_string_to_abi,
    RemlArray, REML_TAG_ARRAY,
};
use std::ffi::c_void;
use std::sync::Arc;

#[repr(C)]
#[derive(Debug)]
pub(crate) struct StdToolsSyntaxDeriveModelHandle {
    pub(crate) value: crate::lsp::derive::DeriveModel,
}

#[repr(C)]
#[derive(Debug)]
pub(crate) struct StdToolsSyntaxCapabilitiesHandle {
    pub(crate) value: crate::lsp::LspCapabilities,
}

#[repr(C)]
#[derive(Debug)]
pub(crate) struct StdToolsSyntaxServerHandle {
    pub(crate) value: crate::lsp::LspServer,
}

#[repr(C)]
#[derive(Debug)]
pub(crate) struct StdToolsLspPositionHandle {
    pub(crate) value: crate::lsp::Position,
}

#[repr(C)]
#[derive(Debug)]
pub(crate) struct StdToolsLspRangeHandle {
    pub(crate) value: crate::lsp::Range,
}

#[repr(C)]
#[derive(Debug)]
pub(crate) struct StdToolsLspSeverityHandle {
    pub(crate) value: crate::lsp::DiagnosticSeverity,
}

unsafe fn std_tools_syntax_model_from_ptr(
    model_ptr: *mut c_void,
) -> Option<crate::lsp::derive::DeriveModel> {
    if model_ptr.is_null() {
        return None;
    }
    let handle = std::mem::ManuallyDrop::new(unsafe {
        Arc::from_raw(model_ptr as *const StdToolsSyntaxDeriveModelHandle)
    });
    Some(handle.value.clone())
}

unsafe fn std_tools_syntax_server_from_ptr(server_ptr: *mut c_void) -> crate::lsp::LspServer {
    if server_ptr.is_null() {
        return crate::lsp::LspServer::new();
    }
    let handle = std::mem::ManuallyDrop::new(unsafe {
        Arc::from_raw(server_ptr as *const StdToolsSyntaxServerHandle)
    });
    handle.value.clone()
}

unsafe fn std_tools_lsp_range_from_ptr(range_ptr: *mut c_void) -> crate::lsp::Range {
    if range_ptr.is_null() {
        return crate::lsp::range(0, 0, 0, 0);
    }
    let handle = std::mem::ManuallyDrop::new(unsafe {
        Arc::from_raw(range_ptr as *const StdToolsLspRangeHandle)
    });
    handle.value
}

unsafe fn std_tools_lsp_severity_from_ptr(
    severity_ptr: *mut c_void,
) -> crate::lsp::DiagnosticSeverity {
    if severity_ptr.is_null() {
        return crate::lsp::DiagnosticSeverity::Warning;
    }
    let handle = std::mem::ManuallyDrop::new(unsafe {
        Arc::from_raw(severity_ptr as *const StdToolsLspSeverityHandle)
    });
    handle.value
}

pub(crate) unsafe fn std_tools_lsp_diagnostic_from_ptr(
    diagnostic_ptr: *mut c_void,
) -> Option<crate::lsp::LspDiagnostic> {
    let payload = unsafe {
        crate::reml_foreign_owner_payload_for(diagnostic_ptr, release_lsp_diagnostic as *mut c_void)
    };
    unsafe { payload.cast::<crate::lsp::LspDiagnostic>().as_ref() }.cloned()
}

unsafe extern "C" fn release_lsp_diagnostic(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<crate::lsp::LspDiagnostic>()) });
    }
}

fn owned_lsp_diagnostic(value: crate::lsp::LspDiagnostic) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast();
    // Ordinary List<LspDiagnostic> and Array<LspDiagnostic> retain native owners.
    let owner =
        unsafe { crate::reml_foreign_owner_new(payload, release_lsp_diagnostic as *mut c_void) };
    if owner.is_null() {
        unsafe { release_lsp_diagnostic(payload) };
    }
    owner
}

#[export_name = "reml_std_tools_lsp_diagnostic_retain_v1"]
pub unsafe extern "C" fn std_tools_lsp_diagnostic_retain(value: *mut c_void) {
    unsafe { crate::inc_ref(value) };
}

#[export_name = "reml_std_tools_lsp_diagnostic_release_v1"]
pub unsafe extern "C" fn std_tools_lsp_diagnostic_release(value: *mut c_void) {
    unsafe { crate::dec_ref(value) };
}

pub(crate) unsafe fn std_tools_lsp_collect_diagnostics(
    diagnostics_ptr: *mut c_void,
) -> Vec<crate::lsp::LspDiagnostic> {
    if diagnostics_ptr.is_null() {
        return Vec::new();
    }
    if unsafe { reml_get_type_tag(diagnostics_ptr) } == REML_TAG_ARRAY {
        let array = unsafe { &*(diagnostics_ptr as *const RemlArray) };
        return unsafe { collect_array_diagnostics(array) };
    }
    unsafe { runtime_collect_ptr_list(diagnostics_ptr) }
        .into_iter()
        .filter_map(|item| unsafe { std_tools_lsp_diagnostic_from_ptr(item) })
        .collect()
}

macro_rules! define_std_tools_arc_lifecycle {
    ($retain_fn:ident, $retain_symbol:literal, $release_fn:ident, $release_symbol:literal, $handle:ty) => {
        #[export_name = $retain_symbol]
        /// Called by generated backend code to add a shared owner.
        ///
        /// # Safety
        ///
        /// `value` must be null or a live typed Arc handle from the corresponding constructor.
        pub unsafe extern "C" fn $retain_fn(value: *mut c_void) {
            if !value.is_null() {
                unsafe { Arc::increment_strong_count(value as *const $handle) };
            }
        }

        #[export_name = $release_symbol]
        /// Called by generated backend code to release a shared owner.
        ///
        /// # Safety
        ///
        /// `value` must be null or a live typed Arc handle with the corresponding retained owner.
        pub unsafe extern "C" fn $release_fn(value: *mut c_void) {
            if !value.is_null() {
                unsafe { Arc::decrement_strong_count(value as *const $handle) };
            }
        }
    };
}

define_std_tools_arc_lifecycle!(
    std_tools_lsp_position_retain,
    "reml_std_tools_lsp_position_retain_v1",
    std_tools_lsp_position_release,
    "reml_std_tools_lsp_position_release_v1",
    StdToolsLspPositionHandle
);
define_std_tools_arc_lifecycle!(
    std_tools_lsp_range_retain,
    "reml_std_tools_lsp_range_retain_v1",
    std_tools_lsp_range_release,
    "reml_std_tools_lsp_range_release_v1",
    StdToolsLspRangeHandle
);
define_std_tools_arc_lifecycle!(
    std_tools_lsp_severity_retain,
    "reml_std_tools_lsp_severity_retain_v1",
    std_tools_lsp_severity_release,
    "reml_std_tools_lsp_severity_release_v1",
    StdToolsLspSeverityHandle
);
define_std_tools_arc_lifecycle!(
    std_tools_syntax_derive_model_retain,
    "reml_std_tools_syntax_derive_model_retain_v1",
    std_tools_syntax_derive_model_release,
    "reml_std_tools_syntax_derive_model_release_v1",
    StdToolsSyntaxDeriveModelHandle
);
define_std_tools_arc_lifecycle!(
    std_tools_syntax_lsp_capabilities_retain,
    "reml_std_tools_syntax_lsp_capabilities_retain_v1",
    std_tools_syntax_lsp_capabilities_release,
    "reml_std_tools_syntax_lsp_capabilities_release_v1",
    StdToolsSyntaxCapabilitiesHandle
);
define_std_tools_arc_lifecycle!(
    std_tools_lsp_server_retain,
    "reml_std_tools_lsp_server_retain_v1",
    std_tools_lsp_server_release,
    "reml_std_tools_lsp_server_release_v1",
    StdToolsSyntaxServerHandle
);

#[export_name = "Lsp_u002Eserver"]
pub extern "C" fn std_tools_lsp_server() -> *mut c_void {
    Arc::into_raw(Arc::new(StdToolsSyntaxServerHandle {
        value: crate::lsp::LspServer::new(),
    }))
    .cast_mut()
    .cast()
}

#[export_name = "Lsp_u002Eposition"]
pub extern "C" fn std_tools_lsp_position(line: i64, character: i64) -> *mut c_void {
    Arc::into_raw(Arc::new(StdToolsLspPositionHandle {
        value: crate::lsp::position(line, character),
    }))
    .cast_mut()
    .cast()
}

#[export_name = "Lsp_u002Eutf16_character"]
pub extern "C" fn std_tools_lsp_utf16_character(
    line_text: crate::parse::ffi::reml_string_t,
    byte_offset: i64,
) -> i64 {
    let line_text = unsafe { runtime_string_from_abi(line_text) };
    crate::lsp::utf16_character(&line_text, byte_offset).unwrap_or(-1)
}

#[export_name = "Lsp_u002Erange"]
pub extern "C" fn std_tools_lsp_range(
    start_line: i64,
    start_char: i64,
    end_line: i64,
    end_char: i64,
) -> *mut c_void {
    Arc::into_raw(Arc::new(StdToolsLspRangeHandle {
        value: crate::lsp::range(start_line, start_char, end_line, end_char),
    }))
    .cast_mut()
    .cast()
}

#[export_name = "Lsp_u002Ediagnostic"]
pub extern "C" fn std_tools_lsp_diagnostic(
    range_ptr: *mut c_void,
    severity_ptr: *mut c_void,
    message: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let range = unsafe { std_tools_lsp_range_from_ptr(range_ptr) };
    let severity = unsafe { std_tools_lsp_severity_from_ptr(severity_ptr) };
    let message = unsafe { runtime_string_from_abi(message) };
    owned_lsp_diagnostic(crate::lsp::diagnostic(range, severity, message))
}

#[export_name = "Lsp_u002Ediagnostic_related"]
pub extern "C" fn std_tools_lsp_diagnostic_related(
    range_ptr: *mut c_void,
    severity_ptr: *mut c_void,
    message: crate::parse::ffi::reml_string_t,
    related_uri: crate::parse::ffi::reml_string_t,
    related_range_ptr: *mut c_void,
    related_message: crate::parse::ffi::reml_string_t,
) -> *mut c_void {
    let range = unsafe { std_tools_lsp_range_from_ptr(range_ptr) };
    let severity = unsafe { std_tools_lsp_severity_from_ptr(severity_ptr) };
    let message = unsafe { runtime_string_from_abi(message) };
    let related_uri = unsafe { runtime_string_from_abi(related_uri) };
    let related_range = unsafe { std_tools_lsp_range_from_ptr(related_range_ptr) };
    let related_message = unsafe { runtime_string_from_abi(related_message) };
    owned_lsp_diagnostic(crate::lsp::diagnostic_related(
        range,
        severity,
        message,
        related_uri,
        related_range,
        related_message,
    ))
}

#[export_name = "Lsp_u002Eencode_publish"]
pub extern "C" fn std_tools_lsp_encode_publish(
    uri: crate::parse::ffi::reml_string_t,
    diagnostics_ptr: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    let uri = unsafe { runtime_string_from_abi(uri) };
    let diagnostics = unsafe { std_tools_lsp_collect_diagnostics(diagnostics_ptr) };
    let encoded = crate::lsp::encode_publish(uri, diagnostics);
    unsafe { runtime_string_to_abi(&encoded) }
}

#[export_name = "Lsp_u002Eencode_publish_versioned"]
pub extern "C" fn std_tools_lsp_encode_publish_versioned(
    uri: crate::parse::ffi::reml_string_t,
    version: i64,
    diagnostics_ptr: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    let uri = unsafe { runtime_string_from_abi(uri) };
    let diagnostics = unsafe { std_tools_lsp_collect_diagnostics(diagnostics_ptr) };
    let encoded = crate::lsp::encode_publish_versioned(uri, version, diagnostics);
    unsafe { runtime_string_to_abi(&encoded) }
}

#[export_name = "Lsp_u002EDiagnosticSeverity_u003A_u003AError"]
pub extern "C" fn std_tools_lsp_severity_error() -> *mut c_void {
    Arc::into_raw(Arc::new(StdToolsLspSeverityHandle {
        value: crate::lsp::DiagnosticSeverity::Error,
    }))
    .cast_mut()
    .cast()
}

#[export_name = "Lsp_u002EDiagnosticSeverity_u003A_u003AWarning"]
pub extern "C" fn std_tools_lsp_severity_warning() -> *mut c_void {
    Arc::into_raw(Arc::new(StdToolsLspSeverityHandle {
        value: crate::lsp::DiagnosticSeverity::Warning,
    }))
    .cast_mut()
    .cast()
}

#[export_name = "Lsp_u002EDiagnosticSeverity_u003A_u003AInformation"]
pub extern "C" fn std_tools_lsp_severity_information() -> *mut c_void {
    Arc::into_raw(Arc::new(StdToolsLspSeverityHandle {
        value: crate::lsp::DiagnosticSeverity::Information,
    }))
    .cast_mut()
    .cast()
}

#[export_name = "Lsp_u002EDiagnosticSeverity_u003A_u003AHint"]
pub extern "C" fn std_tools_lsp_severity_hint() -> *mut c_void {
    Arc::into_raw(Arc::new(StdToolsLspSeverityHandle {
        value: crate::lsp::DiagnosticSeverity::Hint,
    }))
    .cast_mut()
    .cast()
}

#[export_name = "Syntax_u002Ecollect"]
pub extern "C" fn std_tools_syntax_collect(parser: *mut c_void) -> *mut c_void {
    std_tools_syntax_collect_with_source(
        parser,
        crate::parse::ffi::reml_string_t {
            data: std::ptr::null(),
            length: 0,
        },
        std::ptr::null_mut(),
    )
}

#[export_name = "Syntax_u002Ecollect_with_source"]
pub extern "C" fn std_tools_syntax_collect_with_source(
    _parser: *mut c_void,
    source: crate::parse::ffi::reml_string_t,
    _cfg: *mut c_void,
) -> *mut c_void {
    let source_text = unsafe { runtime_string_from_abi(source) };
    let mut model = crate::lsp::derive::DeriveModel::default();
    if !source_text.is_empty() {
        model.completions.push(crate::lsp::derive::CompletionItem {
            label: "derived".to_string(),
            kind: "keyword".to_string(),
        });
        model.hovers.push(crate::lsp::derive::HoverEntry {
            name: "source".to_string(),
            doc: source_text,
        });
    }
    Arc::into_raw(Arc::new(StdToolsSyntaxDeriveModelHandle { value: model }))
        .cast_mut()
        .cast()
}

#[export_name = "Syntax_u002Estandard_capabilities"]
pub extern "C" fn std_tools_syntax_standard_capabilities(model_ptr: *mut c_void) -> *mut c_void {
    let model = unsafe { std_tools_syntax_model_from_ptr(model_ptr) }.unwrap_or_default();
    let capabilities = crate::lsp::derive::Derive::standard_capabilities(&model);
    Arc::into_raw(Arc::new(StdToolsSyntaxCapabilitiesHandle {
        value: capabilities,
    }))
    .cast_mut()
    .cast()
}

#[export_name = "Syntax_u002Eapply_standard_capabilities"]
pub extern "C" fn std_tools_syntax_apply_standard_capabilities(
    model_ptr: *mut c_void,
    server_ptr: *mut c_void,
) -> *mut c_void {
    let model = unsafe { std_tools_syntax_model_from_ptr(model_ptr) }.unwrap_or_default();
    let server = unsafe { std_tools_syntax_server_from_ptr(server_ptr) };
    let server = crate::lsp::derive::Derive::apply_standard_capabilities(&model, server);
    Arc::into_raw(Arc::new(StdToolsSyntaxServerHandle { value: server }))
        .cast_mut()
        .cast()
}

unsafe fn collect_array_diagnostics(array: &RemlArray) -> Vec<crate::lsp::LspDiagnostic> {
    let mut diagnostics = Vec::with_capacity(array.len.max(0) as usize);
    for index in 0..array.len.max(0) as usize {
        let item = unsafe { *array.items.add(index) };
        if let Some(diagnostic) = unsafe { std_tools_lsp_diagnostic_from_ptr(item) } {
            diagnostics.push(diagnostic);
        }
    }
    diagnostics
}

#[cfg(test)]
mod tools_lsp_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, reml_array_from, runtime_build_ptr_list_payload, runtime_release_string_abi,
    };

    fn text(value: &str) -> crate::parse::ffi::reml_string_t {
        crate::parse::ffi::reml_string_t {
            data: value.as_ptr(),
            length: value.len() as i64,
        }
    }

    #[test]
    fn diagnostic_collections_hold_owners_after_constructor_values_are_released() {
        let first =
            std_tools_lsp_diagnostic(std::ptr::null_mut(), std::ptr::null_mut(), text("first"));
        let second =
            std_tools_lsp_diagnostic(std::ptr::null_mut(), std::ptr::null_mut(), text("second"));
        let mut values = [first, std::ptr::null_mut(), second];
        let native = unsafe { reml_array_from(3, values.as_mut_ptr()) };
        let list = unsafe { runtime_build_ptr_list_payload(&values) };
        let array = native as *mut RemlArray;
        unsafe {
            std_tools_lsp_diagnostic_release(first);
            std_tools_lsp_diagnostic_release(second);
        }
        let decoded = unsafe { std_tools_lsp_collect_diagnostics(native) };
        unsafe {
            (*array).len = -1;
        }
        let negative = unsafe { std_tools_lsp_collect_diagnostics(native) };
        unsafe {
            (*array).len = 3;
            dec_ref(native);
        }
        let decoded_list = unsafe { std_tools_lsp_collect_diagnostics(list) };
        unsafe { dec_ref(list) };
        assert_eq!(
            decoded
                .iter()
                .map(|value| value.message.as_str())
                .collect::<Vec<_>>(),
            ["first", "second"]
        );
        assert_eq!(
            decoded_list
                .iter()
                .map(|value| value.message.as_str())
                .collect::<Vec<_>>(),
            ["first", "second"]
        );
        assert!(negative.is_empty());
        assert!(unsafe { std_tools_lsp_collect_diagnostics(std::ptr::null_mut()) }.is_empty());
    }

    #[test]
    fn publish_null_diagnostics_and_utf16_offsets_keep_legacy_results() {
        let output = std_tools_lsp_encode_publish_versioned(
            text("file:///input.reml"),
            4,
            std::ptr::null_mut(),
        );
        let encoded = unsafe { runtime_string_from_abi(output) };
        unsafe {
            runtime_release_string_abi(output);
        }
        let json: serde_json::Value = serde_json::from_str(&encoded).expect("publish JSON");
        assert_eq!(json["params"]["uri"], "file:///input.reml");
        assert_eq!(json["params"]["version"], 4);
        assert_eq!(json["params"]["diagnostics"], serde_json::json!([]));
        let unversioned =
            std_tools_lsp_encode_publish(text("file:///input.reml"), std::ptr::null_mut());
        let encoded = unsafe { runtime_string_from_abi(unversioned) };
        unsafe {
            runtime_release_string_abi(unversioned);
        }
        let json: serde_json::Value = serde_json::from_str(&encoded).expect("unversioned JSON");
        assert_eq!(json["params"]["uri"], "file:///input.reml");
        assert_eq!(json["params"]["diagnostics"], serde_json::json!([]));
        assert!(json["params"].get("version").is_none());
        assert_eq!(std_tools_lsp_utf16_character(text("A🙂"), 5), 3);
        for offset in [-1, 2, 6] {
            assert_eq!(std_tools_lsp_utf16_character(text("A🙂"), offset), -1);
        }
    }

    #[test]
    fn publish_serializes_lsp_severity_and_omits_absent_optional_fields() {
        use crate::lsp::{diagnostic, encode_publish, range, DiagnosticSeverity};
        let levels = [
            DiagnosticSeverity::Error,
            DiagnosticSeverity::Warning,
            DiagnosticSeverity::Information,
            DiagnosticSeverity::Hint,
        ];
        let diagnostics = levels
            .iter()
            .map(|&severity| diagnostic(range(0, 0, 0, 1), severity, "message"))
            .collect();
        let wire = encode_publish("file:///fixture.reml", diagnostics);
        let json: serde_json::Value = serde_json::from_str(&wire).unwrap();
        assert!(json["params"].get("version").is_none());
        let diagnostics = json["params"]["diagnostics"].as_array().unwrap();
        assert_eq!(diagnostics.len(), levels.len());
        for (index, diagnostic) in diagnostics.iter().enumerate() {
            assert_eq!(diagnostic["severity"], index + 1);
            assert_eq!(diagnostic["message"], "message");
            assert!(diagnostic.get("code").is_none());
        }
    }
}
