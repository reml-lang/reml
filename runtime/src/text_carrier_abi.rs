//! Opaque text and pretty-printing ownership and clones, plus native payloads for documents and templates.
use crate::{
    reml_box_float, reml_box_i64, reml_foreign_owner_new, reml_foreign_owner_payload,
    reml_get_type_tag, reml_record_from, runtime_box_string, runtime_owned_record,
    REML_TAG_FOREIGN_OWNER,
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
pub(crate) static TEXT_TEMPLATE_REGISTRY_OWNER_RELEASES: AtomicUsize = AtomicUsize::new(0);
#[cfg(test)]
pub(crate) static TEXT_OWNER_TEST_LOCK: Mutex<()> = Mutex::new(());

#[allow(dead_code)]
pub(crate) enum RuntimeTextOpaqueOwner {
    Grapheme(crate::text::Grapheme),
    GraphemeSeq(crate::text::GraphemeSeq),
    Locale(crate::text::LocaleId),
    Doc(crate::text::Doc),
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
