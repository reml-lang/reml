//! Opaque text and pretty-printing ownership and clones, plus native payloads for documents, regexes, and templates.
use crate::tools_cst_owner_abi::cst_node_handle;
use crate::{
    dec_ref, net_string_from_value, p50_record_field, reml_box_float, reml_box_i64,
    reml_foreign_owner_new, reml_foreign_owner_payload, reml_get_type_tag, reml_record_from,
    runtime_box_string, runtime_build_guard_diagnostic_payload, runtime_build_ptr_list_payload,
    runtime_collect_ptr_list, runtime_owned_list, runtime_owned_record, REML_TAG_ARRAY,
    REML_TAG_FOREIGN_OWNER, REML_TAG_LIST,
};
use once_cell::sync::Lazy;
use std::collections::BTreeSet;
use std::ffi::c_void;
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[cfg(test)]
pub(crate) static TEXT_GRAPHEME_OWNER_RELEASES: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
pub(crate) static TEXT_GRAPHEME_SEQ_OWNER_RELEASES: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
pub(crate) static TEXT_LOCALE_OWNER_RELEASES: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
pub(crate) static TEXT_DOC_OWNER_RELEASES: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
pub(crate) static TEXT_CST_PRINTER_OWNER_RELEASES: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
pub(crate) static TEXT_TEMPLATE_REGISTRY_OWNER_RELEASES: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
pub(crate) static TEXT_OWNER_TEST_LOCK: Mutex<()> = Mutex::new(());

#[allow(dead_code)]
pub(crate) enum RuntimeTextOpaqueOwner {
    Grapheme(crate::text::Grapheme),
    GraphemeSeq(crate::text::GraphemeSeq),
    Locale(crate::text::LocaleId),
    Doc(crate::text::Doc),
    CstPrinter(crate::text::CstPrinter),
    TemplateFilterRegistry(crate::text::TemplateFilterRegistry),
}

static TEXT_OPAQUE_PAYLOADS: Lazy<Mutex<BTreeSet<usize>>> =
    Lazy::new(|| Mutex::new(BTreeSet::new()));

pub(crate) extern "C" fn release_text_opaque_owner(payload: *mut c_void) {
    if payload.is_null()
        || !TEXT_OPAQUE_PAYLOADS
            .lock()
            .unwrap()
            .remove(&(payload as usize))
    {
        return;
    }
    let value = unsafe { Box::from_raw(payload as *mut RuntimeTextOpaqueOwner) };
    #[cfg(test)]
    match value.as_ref() {
        RuntimeTextOpaqueOwner::Grapheme(_) => {
            TEXT_GRAPHEME_OWNER_RELEASES.fetch_add(1, Ordering::SeqCst);
        }
        RuntimeTextOpaqueOwner::GraphemeSeq(_) => {
            TEXT_GRAPHEME_SEQ_OWNER_RELEASES.fetch_add(1, Ordering::SeqCst);
        }
        RuntimeTextOpaqueOwner::Locale(_) => {
            TEXT_LOCALE_OWNER_RELEASES.fetch_add(1, Ordering::SeqCst);
        }
        RuntimeTextOpaqueOwner::Doc(_) => {
            TEXT_DOC_OWNER_RELEASES.fetch_add(1, Ordering::SeqCst);
        }
        RuntimeTextOpaqueOwner::CstPrinter(_) => {
            TEXT_CST_PRINTER_OWNER_RELEASES.fetch_add(1, Ordering::SeqCst);
        }
        RuntimeTextOpaqueOwner::TemplateFilterRegistry(_) => {
            TEXT_TEMPLATE_REGISTRY_OWNER_RELEASES.fetch_add(1, Ordering::SeqCst);
        }
    }
    drop(value);
}

pub(crate) fn runtime_text_opaque_owner(value: RuntimeTextOpaqueOwner) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast::<c_void>();
    TEXT_OPAQUE_PAYLOADS
        .lock()
        .unwrap()
        .insert(payload as usize);
    let owner =
        unsafe { reml_foreign_owner_new(payload, release_text_opaque_owner as *mut c_void) };
    if owner.is_null() {
        release_text_opaque_owner(payload);
    }
    owner
}

#[allow(dead_code)]
pub(crate) fn runtime_text_grapheme_owner(value: crate::text::Grapheme) -> *mut c_void {
    runtime_text_opaque_owner(RuntimeTextOpaqueOwner::Grapheme(value))
}

#[allow(dead_code)]
pub(crate) fn runtime_text_grapheme_seq_owner(value: crate::text::GraphemeSeq) -> *mut c_void {
    runtime_text_opaque_owner(RuntimeTextOpaqueOwner::GraphemeSeq(value))
}

#[allow(dead_code)]
pub(crate) fn runtime_text_locale_owner(value: crate::text::LocaleId) -> *mut c_void {
    runtime_text_opaque_owner(RuntimeTextOpaqueOwner::Locale(value))
}

pub(crate) fn runtime_pretty_doc_owner(value: crate::text::Doc) -> *mut c_void {
    runtime_text_opaque_owner(RuntimeTextOpaqueOwner::Doc(value))
}

pub(crate) fn runtime_pretty_cst_printer_owner(value: crate::text::CstPrinter) -> *mut c_void {
    runtime_text_opaque_owner(RuntimeTextOpaqueOwner::CstPrinter(value))
}

pub(crate) fn runtime_template_filter_registry_owner(
    value: crate::text::TemplateFilterRegistry,
) -> *mut c_void {
    runtime_text_opaque_owner(RuntimeTextOpaqueOwner::TemplateFilterRegistry(value))
}

pub(crate) unsafe fn runtime_text_owner_payload(
    owner: *mut c_void,
) -> Option<&'static RuntimeTextOpaqueOwner> {
    if owner.is_null() || unsafe { reml_get_type_tag(owner) } != REML_TAG_FOREIGN_OWNER {
        return None;
    }
    let payload = unsafe { reml_foreign_owner_payload(owner) };
    if payload.is_null()
        || !TEXT_OPAQUE_PAYLOADS
            .lock()
            .unwrap()
            .contains(&(payload as usize))
    {
        return None;
    }
    let payload = payload as *const RuntimeTextOpaqueOwner;
    unsafe { payload.as_ref() }
}

pub(crate) unsafe fn runtime_pretty_doc_clone(doc_ptr: *mut c_void) -> Option<crate::text::Doc> {
    match unsafe { runtime_text_owner_payload(doc_ptr) }? {
        RuntimeTextOpaqueOwner::Doc(doc) => Some(doc.clone()),
        _ => None,
    }
}

pub(crate) unsafe fn runtime_pretty_cst_printer_clone(
    printer_ptr: *mut c_void,
) -> Option<crate::text::CstPrinter> {
    match unsafe { runtime_text_owner_payload(printer_ptr) }? {
        RuntimeTextOpaqueOwner::CstPrinter(printer) => Some(*printer),
        _ => None,
    }
}

pub(crate) unsafe fn runtime_cst_node_clone(
    node_ptr: *mut c_void,
) -> Option<crate::parse::CstNode> {
    if node_ptr.is_null() {
        return None;
    }
    if let Some(handle) = unsafe { cst_node_handle(node_ptr) } {
        return handle.clone_node();
    }
    let node = unsafe { &*(node_ptr as *mut crate::parse::CstNode) };
    Some(node.clone())
}

pub(crate) unsafe fn runtime_doc_page_clone(page_ptr: *mut c_void) -> Option<crate::doc::DocPage> {
    let items = p50_record_field(page_ptr, 0, 1)?;
    if !items.is_null()
        && !matches!(
            unsafe { reml_get_type_tag(items) },
            REML_TAG_LIST | REML_TAG_ARRAY
        )
    {
        return None;
    }
    let items = unsafe { runtime_collect_ptr_list(items) }
        .into_iter()
        .map(|item| unsafe { decode_doc_item(item) })
        .collect::<Option<Vec<_>>>()?;
    Some(crate::doc::DocPage { items })
}

unsafe fn decode_doc_item(item: *mut c_void) -> Option<crate::doc::DocItem> {
    let name = unsafe { net_string_from_value(p50_record_field(item, 0, 4)?) }?;
    let summary = unsafe { net_string_from_value(p50_record_field(item, 1, 4)?) }?;
    let body = unsafe { net_string_from_value(p50_record_field(item, 2, 4)?) }?;
    let examples = p50_record_field(item, 3, 4)?;
    if !examples.is_null()
        && !matches!(
            unsafe { reml_get_type_tag(examples) },
            REML_TAG_LIST | REML_TAG_ARRAY
        )
    {
        return None;
    }
    let examples = unsafe { runtime_collect_ptr_list(examples) }
        .into_iter()
        .map(|value| unsafe { net_string_from_value(value) })
        .collect::<Option<Vec<_>>>()?;
    Some(crate::doc::DocItem {
        name,
        summary,
        body,
        examples,
    })
}

pub(crate) unsafe fn runtime_regex_options_clone(
    options_ptr: *mut c_void,
) -> Option<crate::text::RegexOptions> {
    if options_ptr.is_null() {
        return None;
    }
    let options = unsafe { &*(options_ptr as *mut crate::text::RegexOptions) };
    Some(options.clone())
}

pub(crate) unsafe fn runtime_regex_run_mode_clone(
    mode_ptr: *mut c_void,
) -> Option<crate::text::RegexRunMode> {
    if mode_ptr.is_null() {
        return None;
    }
    let mode = unsafe { &*(mode_ptr as *mut crate::text::RegexRunMode) };
    Some(mode.clone())
}

pub(crate) unsafe fn runtime_regex_handle_clone(
    handle_ptr: *mut c_void,
) -> Option<crate::text::RegexHandle> {
    if handle_ptr.is_null() {
        return None;
    }
    let handle = unsafe { &*(handle_ptr as *mut crate::text::RegexHandle) };
    Some(handle.clone())
}

pub(crate) unsafe fn runtime_template_registry_clone(
    registry_ptr: *mut c_void,
) -> Option<crate::text::TemplateFilterRegistry> {
    if registry_ptr.is_null() {
        return None;
    }
    let registry = unsafe { &*(registry_ptr as *mut crate::text::TemplateFilterRegistry) };
    Some(registry.clone())
}

pub(crate) unsafe fn runtime_template_program_clone(
    program_ptr: *mut c_void,
) -> Option<crate::text::TemplateProgram> {
    if program_ptr.is_null() {
        return None;
    }
    let program = unsafe { &*(program_ptr as *mut crate::text::TemplateProgram) };
    Some(program.clone())
}

pub(crate) fn runtime_doc_error_kind_tag(kind: crate::doc::DocErrorKind) -> i64 {
    match kind {
        crate::doc::DocErrorKind::ParseFailed => 0,
        crate::doc::DocErrorKind::RenderFailed => 1,
        crate::doc::DocErrorKind::DoctestFailed => 2,
    }
}

pub(crate) unsafe fn runtime_build_doc_error_payload(error: &crate::doc::DocError) -> *mut c_void {
    let kind = unsafe { reml_box_i64(runtime_doc_error_kind_tag(error.kind)) };
    let message = unsafe { runtime_box_string(&error.message) };
    unsafe { runtime_owned_record(vec![kind, message]) }
}

pub(crate) unsafe fn runtime_build_doc_item_payload(item: &crate::doc::DocItem) -> *mut c_void {
    let examples = item
        .examples
        .iter()
        .map(|value| unsafe { runtime_box_string(value) })
        .collect::<Vec<_>>();
    let examples = unsafe { runtime_owned_list(examples) };
    unsafe {
        runtime_owned_record(vec![
            runtime_box_string(&item.name),
            runtime_box_string(&item.summary),
            runtime_box_string(&item.body),
            examples,
        ])
    }
}

pub(crate) unsafe fn runtime_build_doc_page_payload(page: &crate::doc::DocPage) -> *mut c_void {
    let items = page
        .items
        .iter()
        .map(|item| unsafe { runtime_build_doc_item_payload(item) })
        .collect::<Vec<_>>();
    let items = unsafe { runtime_owned_list(items) };
    unsafe { runtime_owned_record(vec![items]) }
}

pub(crate) unsafe fn runtime_build_grapheme_stats_payload(
    stats: &crate::text::GraphemeStats,
) -> *mut c_void {
    let stats = stats.to_public_record();
    let uint = |value: u64| unsafe { reml_box_i64(i64::try_from(value).unwrap_or(i64::MAX)) };
    unsafe {
        runtime_owned_record(vec![
            uint(stats.grapheme_count),
            uint(stats.total_bytes),
            uint(stats.total_display_width),
            reml_box_float(stats.avg_width),
            reml_box_float(stats.emoji_ratio),
            runtime_box_string(&stats.primary_script),
            reml_box_float(stats.primary_ratio),
            reml_box_float(stats.script_mix_ratio),
            reml_box_float(stats.rtl_ratio),
            uint(stats.cache_hits),
            uint(stats.cache_miss),
            uint(stats.cache_generation),
            uint(stats.cache_version),
            runtime_box_string(&stats.unicode_version),
            uint(stats.version_mismatch_evictions),
        ])
    }
}

pub(crate) unsafe fn runtime_build_regex_span_payload(
    span: &crate::text::SpanBytes,
) -> *mut c_void {
    let start = unsafe { reml_box_i64(span.start as i64) };
    let end = unsafe { reml_box_i64(span.end as i64) };
    let mut fields = [start, end];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(start);
        dec_ref(end);
    }
    record
}

pub(crate) unsafe fn runtime_build_regex_match_payload(
    result: &crate::text::RegexMatch,
) -> *mut c_void {
    let (_span_items, spans) = unsafe { build_regex_spans(&result.spans) };

    let (_capture_items, captures) = unsafe { build_regex_captures(&result.captures) };

    let remainder = result
        .remainder
        .as_ref()
        .map_or(std::ptr::null_mut(), |span| unsafe {
            runtime_build_regex_span_payload(span)
        });

    let (_diagnostic_items, diagnostics) = unsafe { build_regex_diagnostics(&result.diagnostics) };

    let mut fields = [spans, captures, remainder, diagnostics];
    let record = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe {
        dec_ref(spans);
        dec_ref(captures);
        if !remainder.is_null() {
            dec_ref(remainder);
        }
        dec_ref(diagnostics);
    }
    record
}

pub(crate) unsafe fn runtime_build_template_error_payload(
    error: &crate::text::TemplateError,
) -> *mut c_void {
    let (kind_tag, message) = match error {
        crate::text::TemplateError::ParseError(message) => (0_i64, message.as_str()),
        crate::text::TemplateError::RenderFailure(message) => (1_i64, message.as_str()),
    };
    let kind = unsafe { reml_box_i64(kind_tag) };
    let message = unsafe { runtime_box_string(message) };
    let mut fields = [kind, message];
    unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) }
}

unsafe fn build_regex_spans(
    values: &[Option<crate::text::SpanBytes>],
) -> (Vec<*mut c_void>, *mut c_void) {
    let span_items = values
        .iter()
        .map(|span| match span {
            Some(span) => unsafe { runtime_build_regex_span_payload(span) },
            None => std::ptr::null_mut(),
        })
        .collect::<Vec<_>>();
    let spans = unsafe { runtime_build_ptr_list_payload(&span_items) };
    for item in &span_items {
        if !item.is_null() {
            unsafe { dec_ref(*item) };
        }
    }

    (span_items, spans)
}

unsafe fn build_regex_captures(values: &[Option<String>]) -> (Vec<*mut c_void>, *mut c_void) {
    let capture_items = values
        .iter()
        .map(|capture| match capture {
            Some(capture) => unsafe { runtime_box_string(capture) },
            None => std::ptr::null_mut(),
        })
        .collect::<Vec<_>>();
    let captures = unsafe { runtime_build_ptr_list_payload(&capture_items) };
    for item in &capture_items {
        if !item.is_null() {
            unsafe { dec_ref(*item) };
        }
    }

    (capture_items, captures)
}

unsafe fn build_regex_diagnostics(
    values: &[crate::prelude::ensure::GuardDiagnostic],
) -> (Vec<*mut c_void>, *mut c_void) {
    let diagnostic_items = values
        .iter()
        .map(|diagnostic| unsafe { runtime_build_guard_diagnostic_payload(diagnostic) })
        .collect::<Vec<_>>();
    let diagnostics = unsafe { runtime_build_ptr_list_payload(&diagnostic_items) };
    for item in &diagnostic_items {
        if !item.is_null() {
            unsafe { dec_ref(*item) };
        }
    }

    (diagnostic_items, diagnostics)
}

pub(crate) unsafe fn clone_grapheme_sequence(
    owner: *mut c_void,
) -> Option<crate::text::GraphemeSeq> {
    match unsafe { runtime_text_owner_payload(owner) }? {
        RuntimeTextOpaqueOwner::GraphemeSeq(sequence) => Some(sequence.clone()),
        _ => None,
    }
}

pub(crate) unsafe fn clone_locale(owner: *mut c_void) -> Option<crate::text::LocaleId> {
    match unsafe { runtime_text_owner_payload(owner) }? {
        RuntimeTextOpaqueOwner::Locale(locale) => Some(locale.clone()),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) fn test_live_payload_count() -> usize {
    TEXT_OPAQUE_PAYLOADS.lock().unwrap().len()
}

#[cfg(test)]
pub(crate) fn test_register_payload(payload: *mut c_void) {
    TEXT_OPAQUE_PAYLOADS
        .lock()
        .unwrap()
        .insert(payload as usize);
}

#[cfg(test)]
mod text_carrier_boundary_tests {
    use super::*;
    use crate::{
        dec_ref, net_string_from_value, p50_record_field, reml_box_i64, runtime_collect_ptr_list,
        runtime_owned_record,
    };

    #[test]
    fn doc_page_decode_copies_fields_and_rejects_malformed_items() {
        let page = crate::doc::DocPage {
            items: vec![crate::doc::DocItem {
                name: "name".to_owned(),
                summary: "summary".to_owned(),
                body: "body".to_owned(),
                examples: vec!["first".to_owned(), "second".to_owned()],
            }],
        };
        let native = unsafe { runtime_build_doc_page_payload(&page) };
        let decoded = unsafe { runtime_doc_page_clone(native) }.expect("DocPage decode");
        unsafe {
            dec_ref(native);
        }
        assert_eq!(decoded, page);
        let wrong_items = unsafe { runtime_owned_record(vec![reml_box_i64(1)]) };
        assert!(unsafe { runtime_doc_page_clone(wrong_items) }.is_none());
        unsafe {
            dec_ref(wrong_items);
        }
    }

    #[test]
    fn regex_match_payload_retains_optional_entries_in_field_order() {
        let result = crate::text::RegexMatch {
            spans: vec![Some(crate::text::SpanBytes { start: 2, end: 4 }), None],
            captures: vec![Some("ab".to_owned()), None],
            remainder: Some(crate::text::SpanBytes { start: 4, end: 7 }),
            diagnostics: vec![],
        };
        let native = unsafe { runtime_build_regex_match_payload(&result) };
        let spans = unsafe { runtime_collect_ptr_list(p50_record_field(native, 0, 4).unwrap()) };
        let captures = unsafe { runtime_collect_ptr_list(p50_record_field(native, 1, 4).unwrap()) };
        assert_eq!(spans.len(), 2);
        assert!(spans[1].is_null());
        assert_eq!(
            unsafe { crate::reml_unbox_i64(p50_record_field(spans[0], 0, 2).unwrap()) },
            2
        );
        assert_eq!(
            unsafe { crate::reml_unbox_i64(p50_record_field(spans[0], 1, 2).unwrap()) },
            4
        );
        assert_eq!(
            unsafe { net_string_from_value(captures[0]) },
            Some("ab".to_owned())
        );
        assert!(captures[1].is_null());
        let remainder = p50_record_field(native, 2, 4).unwrap();
        assert_eq!(
            unsafe { crate::reml_unbox_i64(p50_record_field(remainder, 0, 2).unwrap()) },
            4
        );
        assert_eq!(
            unsafe { crate::reml_unbox_i64(p50_record_field(remainder, 1, 2).unwrap()) },
            7
        );
        assert!(
            unsafe { runtime_collect_ptr_list(p50_record_field(native, 3, 4).unwrap()) }.is_empty()
        );
        // The getter borrows. The record's child payloads are released through the record.
        unsafe {
            dec_ref(native);
        }
    }
}
