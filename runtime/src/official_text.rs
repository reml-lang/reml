//! Bounded native provider for `reml-official-text`.

use std::collections::HashMap;
use std::ffi::c_void;
use std::ops::Range;
use std::sync::{Arc, Mutex};

use once_cell::sync::Lazy;

mod template;

const OWNER_MAGIC: u64 = 0x4f54_4558_545f_5631;
const MAX_REGEX_OUTPUT_BYTES: usize = 16 * 1_048_576;
static LIVE_VALUES: Lazy<Mutex<HashMap<usize, usize>>> = Lazy::new(|| Mutex::new(HashMap::new()));

#[derive(Debug)]
enum Compiled {
    Regex(regex::Regex),
    Template(template::Template),
    SecureTemplate(template::Template),
    FilterRegistry(Arc<template::FilterRegistry>),
}

#[derive(Debug)]
struct Owner {
    magic: u64,
    compiled: Compiled,
}

unsafe extern "C" fn release_owner(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<Owner>()) });
    }
}

fn owner(compiled: Compiled) -> *mut c_void {
    let payload = Box::into_raw(Box::new(Owner {
        magic: OWNER_MAGIC,
        compiled,
    }))
    .cast::<c_void>();
    let value = unsafe { crate::reml_foreign_owner_new(payload, release_owner as *mut c_void) };
    if value.is_null() {
        unsafe { release_owner(payload) };
    }
    value
}

unsafe fn owner_ref(value: *mut c_void) -> Option<&'static Owner> {
    if value.is_null()
        || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_FOREIGN_OWNER
    {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(value) }.cast::<Owner>();
    if payload.is_null() || unsafe { (*payload).magic } != OWNER_MAGIC {
        return None;
    }
    Some(unsafe { &*payload })
}

fn track(value: *mut c_void) -> *mut c_void {
    if !value.is_null() {
        *LIVE_VALUES
            .lock()
            .unwrap()
            .entry(value as usize)
            .or_insert(0) += 1;
    }
    value
}

#[derive(Debug)]
struct Failure {
    code: &'static str,
    message: String,
    template_span: Option<Range<usize>>,
}

impl Failure {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            template_span: None,
        }
    }

    fn at(code: &'static str, message: impl Into<String>, span: Range<usize>) -> Self {
        Self {
            code,
            message: format!(
                "{} テンプレートのUTF-8バイト範囲は {}..{} です。",
                message.into(),
                span.start,
                span.end
            ),
            template_span: Some(span),
        }
    }
}

unsafe fn integer(value: *mut c_void) -> Option<usize> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_INT {
        return None;
    }
    usize::try_from(unsafe { crate::reml_unbox_i64(value) }).ok()
}

unsafe fn boolean(value: *mut c_void) -> Option<bool> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_BOOL {
        return None;
    }
    Some(unsafe { crate::reml_unbox_bool(value) })
}

unsafe fn string(value: *mut c_void) -> Option<String> {
    unsafe { crate::net_string_from_value(value) }
}

unsafe fn failure_value(failure: Failure) -> *mut c_void {
    unsafe {
        let mut fields = vec![
            crate::runtime_box_string(failure.code),
            crate::runtime_box_string(&failure.message),
        ];
        if let Some(span) = failure.template_span {
            fields.push(crate::reml_box_i64(
                i64::try_from(span.start).unwrap_or(i64::MAX),
            ));
            fields.push(crate::reml_box_i64(
                i64::try_from(span.end).unwrap_or(i64::MAX),
            ));
        }
        crate::runtime_owned_record(fields)
    }
}

unsafe fn result_value(result: Result<*mut c_void, Failure>) -> *mut c_void {
    let (tag, payload) = match result {
        Ok(value) => (crate::RESULT_TAG_OK, value),
        Err(error) => (crate::RESULT_TAG_ERR, unsafe { failure_value(error) }),
    };
    let result = unsafe { crate::reml_adt_new(tag, payload) };
    if !payload.is_null() {
        unsafe { crate::dec_ref(payload) };
    }
    track(result)
}

unsafe fn regex_owner(value: *mut c_void) -> Result<&'static regex::Regex, Failure> {
    match unsafe { owner_ref(value) }.map(|owner| &owner.compiled) {
        Some(Compiled::Regex(regex)) => Ok(regex),
        _ => Err(Failure::new(
            "official.text.regex.invalid_owner",
            "Regex owner is invalid",
        )),
    }
}

unsafe fn match_value(matched: regex::Match<'_>) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(i64::try_from(matched.start()).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::try_from(matched.end()).unwrap_or(i64::MAX)),
            crate::runtime_box_string(matched.as_str()),
        ])
    }
}

fn diagnostic_code(domain: &'static str, code: &str) -> &'static str {
    match (domain, code) {
        ("regex", "official.text.regex.syntax") => "regex.syntax",
        ("regex", "official.text.regex.too_many_nodes") => "regex.too_many_nodes",
        ("regex", "official.text.regex.invalid_limit") => "regex.limit.invalid",
        ("regex", "official.text.regex.invalid_owner") => "regex.owner.invalid",
        ("template", "official.text.template.parse") => "template.parse",
        ("template", "official.text.template.missing_value") => "template.value.missing",
        ("template", "official.text.template.control_type") => "template.control.type",
        ("template", "official.text.template.output_limit") => "template.output.limit",
        ("template", "official.text.template.html_context") => "template.html.unsupported_context",
        ("template", "official.text.template.unknown_filter") => "template.filter.unknown",
        ("template", "official.text.template.filter_invalid") => "template.filter.invalid",
        ("template", "official.text.template.filter_duplicate") => "template.filter.duplicate",
        ("template", "official.text.template.filter_failed") => "template.filter.failure",
        ("template", "official.text.template.filter_panic") => "template.filter.panic",
        ("template", "official.text.template.filter_capability_missing") => {
            "template.capability.missing"
        }
        ("template", "official.text.template.requires_secure_template") => {
            "template.filter.requires_secure_template"
        }
        ("template", "official.text.template.sink_failed") => "template.sink.failure",
        ("template", "official.text.template.sink_invalid") => "template.sink.invalid",
        ("template", "official.text.template.sink_panic") => "template.sink.panic",
        ("template", "official.text.template.invalid_owner") => "template.owner.invalid",
        ("regex", _) => "regex.failure",
        ("template", _) => "template.render.failure",
        _ => "official.text.failure",
    }
}

unsafe fn diagnostic_from_error(error: *mut c_void, domain: &'static str) -> *mut c_void {
    let code = error_field(error, 0)
        .and_then(|value| unsafe { string(value) })
        .unwrap_or_else(|| "official.text.invalid_error".into());
    let message = error_field(error, 1)
        .and_then(|value| unsafe { string(value) })
        .unwrap_or_else(|| "official.text error carrier is invalid".into());
    let mut extensions = serde_json::Map::new();
    let offset = |index| {
        crate::p50_record_field(error, index, 4).and_then(|value| unsafe { integer(value) })
    };
    if let (Some(start), Some(end)) = (offset(2), offset(3)) {
        extensions.insert(
            "template.source_span".into(),
            serde_json::json!({
                "start": start,
                "end": end,
            }),
        );
    }
    let diagnostic = crate::prelude::ensure::GuardDiagnostic {
        code: diagnostic_code(domain, &code),
        domain,
        severity: crate::prelude::ensure::DiagnosticSeverity::Error,
        message,
        notes: Vec::new(),
        extensions,
        audit_metadata: serde_json::Map::new(),
    };
    track(unsafe { crate::runtime_build_guard_diagnostic_payload(&diagnostic) })
}

fn error_field(error: *mut c_void, index: usize) -> Option<*mut c_void> {
    crate::p50_record_field(error, index, 4).or_else(|| crate::p50_record_field(error, index, 2))
}

#[export_name = "reml_official_text_regex_options_default_v1"]
pub extern "C" fn regex_options_default_v1() -> *mut c_void {
    track(unsafe {
        crate::runtime_owned_record(vec![crate::reml_box_bool(0), crate::reml_box_i64(4096)])
    })
}

#[export_name = "reml_official_text_regex_run_mode_default_v1"]
pub extern "C" fn regex_run_mode_default_v1() -> *mut c_void {
    track(unsafe {
        crate::runtime_owned_record(vec![
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            crate::reml_box_bool(0),
        ])
    })
}

#[export_name = "reml_official_text_regex_to_diagnostic_v1"]
pub extern "C" fn regex_to_diagnostic_v1(error: *mut c_void) -> *mut c_void {
    unsafe { diagnostic_from_error(error, "regex") }
}

#[export_name = "reml_official_text_template_to_diagnostic_v1"]
pub extern "C" fn template_to_diagnostic_v1(error: *mut c_void) -> *mut c_void {
    unsafe { diagnostic_from_error(error, "template") }
}

#[export_name = "reml_official_text_regex_compile_v1"]
pub extern "C" fn regex_compile_v1(pattern: *mut c_void, options: *mut c_void) -> *mut c_void {
    unsafe {
        result_value((|| {
            let pattern = string(pattern).ok_or_else(|| {
                Failure::new("official.text.regex.invalid_input", "pattern must be Str")
            })?;
            let literal = boolean(crate::p50_record_field(options, 0, 2).ok_or_else(|| {
                Failure::new(
                    "official.text.regex.invalid_options",
                    "RegexOptions is invalid",
                )
            })?)
            .ok_or_else(|| {
                Failure::new(
                    "official.text.regex.invalid_options",
                    "literal must be Bool",
                )
            })?;
            let max_nodes = integer(crate::p50_record_field(options, 1, 2).ok_or_else(|| {
                Failure::new(
                    "official.text.regex.invalid_options",
                    "RegexOptions is invalid",
                )
            })?)
            .filter(|limit| *limit > 0)
            .ok_or_else(|| {
                Failure::new(
                    "official.text.regex.invalid_limit",
                    "max_ast_nodes must be nonzero",
                )
            })?;
            let source = if literal {
                regex::escape(&pattern)
            } else {
                pattern
            };
            let hir = regex_syntax::Parser::new()
                .parse(&source)
                .map_err(|error| Failure::new("official.text.regex.syntax", error.to_string()))?;
            fn nodes(hir: &regex_syntax::hir::Hir) -> usize {
                1usize.saturating_add(hir.kind().subs().iter().map(nodes).sum())
            }
            if nodes(&hir) > max_nodes {
                return Err(Failure::new(
                    "official.text.regex.too_many_nodes",
                    "regex syntax tree exceeds max_ast_nodes",
                ));
            }
            let regex = regex::Regex::new(&source)
                .map_err(|error| Failure::new("official.text.regex.syntax", error.to_string()))?;
            Ok(owner(Compiled::Regex(regex)))
        })())
    }
}

#[export_name = "reml_official_text_regex_is_match_v1"]
pub extern "C" fn regex_is_match_v1(regex: *mut c_void, text: *mut c_void) -> *mut c_void {
    unsafe {
        result_value((|| {
            let regex = regex_owner(regex)?;
            let text = string(text).ok_or_else(|| {
                Failure::new("official.text.regex.invalid_input", "text must be Str")
            })?;
            Ok(crate::reml_box_bool(regex.is_match(&text) as u8))
        })())
    }
}

#[export_name = "reml_official_text_regex_find_v1"]
pub extern "C" fn regex_find_v1(regex: *mut c_void, text: *mut c_void) -> *mut c_void {
    unsafe {
        result_value((|| {
            let regex = regex_owner(regex)?;
            let text = string(text).ok_or_else(|| {
                Failure::new("official.text.regex.invalid_input", "text must be Str")
            })?;
            Ok(regex
                .find(&text)
                .map(|matched| match_value(matched))
                .unwrap_or(std::ptr::null_mut()))
        })())
    }
}

#[export_name = "reml_official_text_regex_captures_v1"]
pub extern "C" fn regex_captures_v1(regex: *mut c_void, text: *mut c_void) -> *mut c_void {
    unsafe {
        result_value((|| {
            let regex = regex_owner(regex)?;
            let text = string(text).ok_or_else(|| {
                Failure::new("official.text.regex.invalid_input", "text must be Str")
            })?;
            let Some(captures) = regex.captures(&text) else {
                return Ok(std::ptr::null_mut());
            };
            let groups = captures
                .iter()
                .map(|item| {
                    item.map(|matched| match_value(matched))
                        .unwrap_or(std::ptr::null_mut())
                })
                .collect();
            let groups = crate::runtime_owned_list(groups);
            Ok(crate::runtime_owned_record(vec![groups]))
        })())
    }
}

#[export_name = "reml_official_text_regex_replace_v1"]
pub extern "C" fn regex_replace_v1(
    regex: *mut c_void,
    text: *mut c_void,
    replacement: *mut c_void,
    limit: *mut c_void,
) -> *mut c_void {
    unsafe {
        result_value((|| {
            let regex = regex_owner(regex)?;
            let text = string(text).ok_or_else(|| {
                Failure::new("official.text.regex.invalid_input", "text must be Str")
            })?;
            let limit = integer(limit).ok_or_else(|| {
                Failure::new("official.text.regex.invalid_limit", "limit must be USize")
            })?;
            let payload = string(crate::reml_adt_payload(replacement)).ok_or_else(|| {
                Failure::new(
                    "official.text.regex.invalid_replacement",
                    "replacement payload must be Str",
                )
            })?;
            let rendered = if limit == 0 {
                text
            } else if crate::reml_is_ctor_tag(replacement, 0) {
                regex
                    .replacen(&text, limit, regex::NoExpand(&payload))
                    .into_owned()
            } else if crate::reml_is_ctor_tag(replacement, 1) {
                regex.replacen(&text, limit, payload.as_str()).into_owned()
            } else {
                return Err(Failure::new(
                    "official.text.regex.invalid_replacement",
                    "unknown Replacement constructor",
                ));
            };
            if rendered.len() > MAX_REGEX_OUTPUT_BYTES {
                return Err(Failure::new(
                    "official.text.regex.output_limit",
                    "replacement output exceeds package limit",
                ));
            }
            Ok(crate::runtime_box_string(&rendered))
        })())
    }
}

#[export_name = "reml_official_text_template_compile_v1"]
pub extern "C" fn template_compile_v1(source: *mut c_void, limits: *mut c_void) -> *mut c_void {
    compile_template(source, limits, None, false)
}

#[export_name = "reml_official_text_template_filters_empty_v1"]
pub extern "C" fn template_filters_empty_v1() -> *mut c_void {
    track(owner(Compiled::FilterRegistry(Arc::default())))
}

#[export_name = "reml_official_text_template_filters_register_pure_v1"]
pub extern "C" fn template_filters_register_pure_v1(
    registry: *mut c_void,
    name: *mut c_void,
    callback: *mut c_void,
) -> *mut c_void {
    unsafe {
        result_value((|| {
            let registry = filter_registry(registry)?;
            let name = string(name).ok_or_else(|| {
                Failure::new(
                    "official.text.template.filter_invalid",
                    "フィルター名には Str が必要です。",
                )
            })?;
            let next = registry.with_filter(name, callback, None, 0)?;
            Ok(owner(Compiled::FilterRegistry(Arc::new(next))))
        })())
    }
}

#[export_name = "reml_official_text_template_filters_register_secure_v1"]
pub extern "C" fn template_filters_register_secure_v1(
    registry: *mut c_void,
    name: *mut c_void,
    callback: *mut c_void,
    capability: *mut c_void,
    required_stage: *mut c_void,
    launch: u64,
) -> *mut c_void {
    unsafe {
        result_value((|| {
            let registry = filter_registry(registry)?;
            let invalid = || {
                Failure::new(
                    "official.text.template.filter_invalid",
                    "フィルター名・権限名・要求Stageの指定が不正です。",
                )
            };
            let name = string(name).ok_or_else(invalid)?;
            let id = crate::capability_abi_decode::capability_abi_string_from_ptr(capability)
                .ok_or_else(invalid)?;
            let stage = (0..=2)
                .find(|&tag| crate::reml_is_ctor_tag(required_stage, tag))
                .and_then(|tag| crate::stage::StageId::from_public_tag(i64::from(tag)).ok())
                .ok_or_else(invalid)?;
            let capability = template::FilterCapability { id, stage };
            let next = registry.with_filter(name, callback, Some(capability), launch)?;
            Ok(owner(Compiled::FilterRegistry(Arc::new(next))))
        })())
    }
}

#[export_name = "reml_official_text_template_compile_with_filters_v1"]
pub extern "C" fn template_compile_with_filters_v1(
    source: *mut c_void,
    limits: *mut c_void,
    registry: *mut c_void,
) -> *mut c_void {
    compile_template(source, limits, Some(registry), false)
}

#[export_name = "reml_official_text_template_compile_with_capabilities_v1"]
pub extern "C" fn template_compile_with_capabilities_v1(
    source: *mut c_void,
    limits: *mut c_void,
    registry: *mut c_void,
) -> *mut c_void {
    compile_template(source, limits, Some(registry), true)
}

unsafe fn filter_registry(
    value: *mut c_void,
) -> Result<&'static Arc<template::FilterRegistry>, Failure> {
    match unsafe { owner_ref(value) }.map(|owner| &owner.compiled) {
        Some(Compiled::FilterRegistry(registry)) => Ok(registry),
        _ => Err(Failure::new(
            "official.text.template.filter_invalid",
            "フィルターの登録表が不正です。",
        )),
    }
}

fn compile_template(
    source: *mut c_void,
    limits: *mut c_void,
    registry: Option<*mut c_void>,
    with_capabilities: bool,
) -> *mut c_void {
    unsafe {
        result_value((|| {
            let source = string(source).ok_or_else(|| {
                Failure::new("official.text.template.invalid_input", "source must be Str")
            })?;
            let max_source = integer(crate::p50_record_field(limits, 0, 3).ok_or_else(|| {
                Failure::new(
                    "official.text.template.invalid_limits",
                    "TemplateLimits is invalid",
                )
            })?)
            .unwrap_or(0);
            let max_nodes = integer(crate::p50_record_field(limits, 1, 3).ok_or_else(|| {
                Failure::new(
                    "official.text.template.invalid_limits",
                    "TemplateLimits is invalid",
                )
            })?)
            .unwrap_or(0);
            let max_depth = integer(crate::p50_record_field(limits, 2, 3).ok_or_else(|| {
                Failure::new(
                    "official.text.template.invalid_limits",
                    "TemplateLimits is invalid",
                )
            })?)
            .unwrap_or(0);
            if max_source == 0 || max_nodes == 0 || max_depth == 0 || source.len() > max_source {
                return Err(Failure::new(
                    "official.text.template.limit",
                    "template limits are zero or exceeded",
                ));
            }
            let template = match registry {
                Some(value) => template::Template::compile_with_filters(
                    source,
                    max_nodes,
                    max_depth,
                    Arc::clone(filter_registry(value)?),
                )?,
                None => template::Template::compile(source, max_nodes, max_depth)?,
            };
            if with_capabilities {
                Ok(owner(Compiled::SecureTemplate(template)))
            } else {
                template.check_pure_filters()?;
                Ok(owner(Compiled::Template(template)))
            }
        })())
    }
}

unsafe fn render_template_value(
    value: *mut c_void,
    depth: usize,
    max_depth: usize,
    output: &mut template::Output,
) -> Result<(), Failure> {
    if depth > max_depth {
        return Err(Failure::new(
            "official.text.template.depth_limit",
            "TemplateValue exceeds max_depth",
        ));
    }
    if crate::reml_is_ctor_tag(value, 0) {
        return output.literal("null");
    }
    let payload = crate::reml_adt_payload(value);
    if crate::reml_is_ctor_tag(value, 1) {
        let value = boolean(payload).ok_or_else(|| {
            Failure::new(
                "official.text.template.invalid_value",
                "Bool payload is invalid",
            )
        })?;
        return output.literal(if value { "true" } else { "false" });
    }
    if crate::reml_is_ctor_tag(value, 2) || crate::reml_is_ctor_tag(value, 3) {
        let value = integer(payload).ok_or_else(|| {
            Failure::new(
                "official.text.template.invalid_value",
                "integer payload is invalid",
            )
        })?;
        return output.literal(&value.to_string());
    }
    if crate::reml_is_ctor_tag(value, 4)
        && crate::reml_get_type_tag(payload) == crate::REML_TAG_FLOAT
    {
        return output.literal(&crate::reml_unbox_float(payload).to_string());
    }
    if crate::reml_is_ctor_tag(value, 5) {
        let value = string(payload).ok_or_else(|| {
            Failure::new(
                "official.text.template.invalid_value",
                "Str payload is invalid",
            )
        })?;
        return output.value(&value);
    }
    if crate::reml_is_ctor_tag(value, 6) {
        output.literal("[")?;
        for (index, item) in crate::runtime_collect_ptr_list(payload)
            .into_iter()
            .enumerate()
        {
            if index != 0 {
                output.literal(", ")?;
            }
            render_template_value(item, depth + 1, max_depth, output)?;
        }
        return output.literal("]");
    }
    if crate::reml_is_ctor_tag(value, 7) {
        let entries = crate::runtime_map_entries(payload).ok_or_else(|| {
            Failure::new(
                "official.text.template.invalid_value",
                "Object payload is invalid",
            )
        })?;
        output.literal("{")?;
        for (index, (key, value)) in entries.into_iter().enumerate() {
            if index != 0 {
                output.literal(", ")?;
            }
            output.value(&string(key).unwrap_or_default())?;
            output.literal(": ")?;
            render_template_value(value, depth + 1, max_depth, output)?;
        }
        return output.literal("}");
    }
    Err(Failure::new(
        "official.text.template.invalid_value",
        "unknown TemplateValue constructor",
    ))
}

#[export_name = "reml_official_text_template_render_v1"]
pub extern "C" fn template_render_v1(
    template: *mut c_void,
    values: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    render_template(template, values, options, None, None)
}

#[export_name = "reml_official_text_template_render_with_capabilities_v1"]
pub extern "C" fn template_render_with_capabilities_v1(
    template: *mut c_void,
    values: *mut c_void,
    options: *mut c_void,
    launch: u64,
) -> *mut c_void {
    render_template(template, values, options, Some(launch), None)
}

#[export_name = "reml_official_text_template_render_to_sink_v1"]
pub extern "C" fn template_render_to_sink_v1(
    template: *mut c_void,
    values: *mut c_void,
    options: *mut c_void,
    sink: *mut c_void,
) -> *mut c_void {
    render_template(template, values, options, None, Some(sink))
}

#[export_name = "reml_official_text_template_render_to_sink_with_capabilities_v1"]
pub extern "C" fn template_render_to_sink_with_capabilities_v1(
    template: *mut c_void,
    values: *mut c_void,
    options: *mut c_void,
    sink: *mut c_void,
    launch: u64,
) -> *mut c_void {
    render_template(template, values, options, Some(launch), Some(sink))
}

fn render_template(
    template: *mut c_void,
    values: *mut c_void,
    options: *mut c_void,
    launch: Option<u64>,
    sink: Option<*mut c_void>,
) -> *mut c_void {
    unsafe {
        result_value((|| {
            let owner = owner_ref(template).ok_or_else(|| {
                Failure::new(
                    "official.text.template.invalid_owner",
                    "Template owner is invalid",
                )
            })?;
            let template = match (&owner.compiled, launch) {
                (Compiled::Template(template), None)
                | (Compiled::SecureTemplate(template), Some(_)) => template,
                _ => {
                    return Err(Failure::new(
                        "official.text.template.invalid_owner",
                        "描画入口に対応するテンプレート型を渡してください。",
                    ))
                }
            };
            let escape = boolean(crate::p50_record_field(options, 0, 2).ok_or_else(|| {
                Failure::new(
                    "official.text.template.invalid_options",
                    "RenderOptions is invalid",
                )
            })?)
            .unwrap_or(false);
            let max_output = integer(crate::p50_record_field(options, 1, 2).ok_or_else(|| {
                Failure::new(
                    "official.text.template.invalid_options",
                    "RenderOptions is invalid",
                )
            })?)
            .unwrap_or(0);
            if max_output == 0 {
                return Err(Failure::new(
                    "official.text.template.output_limit",
                    "max_output_bytes must be nonzero",
                ));
            }
            if escape {
                template.check_html()?;
            }
            let entries = crate::runtime_map_entries(values).ok_or_else(|| {
                Failure::new(
                    "official.text.template.invalid_values",
                    "values must be Map",
                )
            })?;
            let mut lookup = HashMap::new();
            for (key, value) in entries {
                if let Some(key) = string(key) {
                    lookup.insert(key, value);
                }
            }
            let mut out = match sink {
                Some(sink) => {
                    template::Output::with_sink(escape, max_output, template::Sink::new(sink)?)
                }
                None => template::Output::new(escape, max_output),
            };
            template.render(&lookup, &mut out, launch.unwrap_or_default())?;
            Ok(out
                .text()
                .map_or(std::ptr::null_mut(), |text| crate::runtime_box_string(text)))
        })())
    }
}

#[export_name = "reml_official_text_value_retain_v1"]
pub extern "C" fn value_retain_v1(value: *mut c_void) -> bool {
    if value.is_null() {
        return false;
    }
    unsafe { crate::inc_ref(value) };
    *LIVE_VALUES
        .lock()
        .unwrap()
        .entry(value as usize)
        .or_insert(0) += 1;
    true
}

#[export_name = "reml_official_text_value_release_v1"]
pub extern "C" fn value_release_v1(value: *mut c_void) -> bool {
    let mut live = LIVE_VALUES.lock().unwrap();
    let Some(count) = live.get_mut(&(value as usize)) else {
        return false;
    };
    *count -= 1;
    if *count == 0 {
        live.remove(&(value as usize));
    }
    drop(live);
    unsafe { crate::dec_ref(value) };
    true
}

/// Bounded fixture helpers for an independent artifact consumer.
#[export_name = "reml_official_text_string_fixture_v1"]
pub extern "C" fn string_fixture_v1(data: *const u8, length: usize) -> *mut c_void {
    if length > MAX_REGEX_OUTPUT_BYTES || (data.is_null() && length != 0) {
        return std::ptr::null_mut();
    }
    let bytes = if length == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(data, length) }
    };
    let Ok(value) = std::str::from_utf8(bytes) else {
        return std::ptr::null_mut();
    };
    unsafe { crate::runtime_box_string(value) }
}

#[export_name = "reml_official_text_usize_fixture_v1"]
pub extern "C" fn usize_fixture_v1(value: usize) -> *mut c_void {
    unsafe { crate::reml_box_i64(i64::try_from(value).unwrap_or(i64::MAX)) }
}

#[export_name = "reml_official_text_regex_options_fixture_v1"]
pub extern "C" fn regex_options_fixture_v1(literal: bool, max_nodes: usize) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_bool(literal as u8),
            crate::reml_box_i64(i64::try_from(max_nodes).unwrap_or(i64::MAX)),
        ])
    }
}

#[export_name = "reml_official_text_replacement_fixture_v1"]
pub extern "C" fn replacement_fixture_v1(
    expand: bool,
    data: *const u8,
    length: usize,
) -> *mut c_void {
    let payload = string_fixture_v1(data, length);
    if payload.is_null() {
        return std::ptr::null_mut();
    }
    let value = unsafe { crate::reml_adt_new(i32::from(expand), payload) };
    unsafe { crate::dec_ref(payload) };
    value
}

#[export_name = "reml_official_text_template_limits_fixture_v1"]
pub extern "C" fn template_limits_fixture_v1(
    max_source_bytes: usize,
    max_nodes: usize,
    max_depth: usize,
) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_i64(i64::try_from(max_source_bytes).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::try_from(max_nodes).unwrap_or(i64::MAX)),
            crate::reml_box_i64(i64::try_from(max_depth).unwrap_or(i64::MAX)),
        ])
    }
}

#[export_name = "reml_official_text_render_options_fixture_v1"]
pub extern "C" fn render_options_fixture_v1(
    escape_html: bool,
    max_output_bytes: usize,
) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::reml_box_bool(escape_html as u8),
            crate::reml_box_i64(i64::try_from(max_output_bytes).unwrap_or(i64::MAX)),
        ])
    }
}

#[export_name = "reml_official_text_template_values_fixture_v1"]
pub extern "C" fn template_values_fixture_v1(
    key_data: *const u8,
    key_length: usize,
    value_data: *const u8,
    value_length: usize,
) -> *mut c_void {
    let key = string_fixture_v1(key_data, key_length);
    let raw = string_fixture_v1(value_data, value_length);
    if key.is_null() || raw.is_null() {
        unsafe {
            crate::dec_ref(key);
            crate::dec_ref(raw);
        }
        return std::ptr::null_mut();
    }
    let value = unsafe { crate::reml_adt_new(5, raw) };
    unsafe { crate::dec_ref(raw) };
    unsafe { crate::runtime_map_insert_owned_local(crate::Map_u002Eempty_map(), key, value) }
}

#[export_name = "reml_official_text_result_is_ok_v1"]
pub extern "C" fn result_is_ok_v1(value: *mut c_void) -> bool {
    !value.is_null() && unsafe { crate::reml_is_ctor_tag(value, crate::RESULT_TAG_OK) }
}

#[export_name = "reml_official_text_result_payload_v1"]
pub extern "C" fn result_payload_v1(value: *mut c_void) -> *mut c_void {
    if value.is_null() {
        return std::ptr::null_mut();
    }
    unsafe { crate::reml_adt_payload(value) }
}

#[export_name = "reml_official_text_record_int_v1"]
pub extern "C" fn record_int_v1(value: *mut c_void, index: usize, fields: usize) -> i64 {
    crate::p50_record_field(value, index, fields)
        .and_then(|field| unsafe { integer(field) })
        .and_then(|field| i64::try_from(field).ok())
        .unwrap_or(-1)
}

#[export_name = "reml_official_text_record_bool_v1"]
pub extern "C" fn record_bool_v1(value: *mut c_void, index: usize, fields: usize) -> i32 {
    crate::p50_record_field(value, index, fields)
        .and_then(|field| unsafe { boolean(field) })
        .map(i32::from)
        .unwrap_or(-1)
}

#[export_name = "reml_official_text_record_is_null_v1"]
pub extern "C" fn record_is_null_v1(value: *mut c_void, index: usize, fields: usize) -> bool {
    crate::p50_record_field(value, index, fields).is_some_and(|field| field.is_null())
}

#[export_name = "reml_official_text_record_string_equals_v1"]
pub extern "C" fn record_string_equals_v1(
    value: *mut c_void,
    index: usize,
    fields: usize,
    expected: *const u8,
    expected_length: usize,
) -> bool {
    let Some(field) = crate::p50_record_field(value, index, fields) else {
        return false;
    };
    string_equals_v1(field, expected, expected_length)
}

#[export_name = "reml_official_text_string_equals_v1"]
pub extern "C" fn string_equals_v1(
    value: *mut c_void,
    expected: *const u8,
    expected_length: usize,
) -> bool {
    if expected.is_null() && expected_length != 0 {
        return false;
    }
    let expected = if expected_length == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(expected, expected_length) }
    };
    unsafe { string(value) }.is_some_and(|value| value.as_bytes() == expected)
}

#[export_name = "reml_official_text_live_result_count_v1"]
pub extern "C" fn live_result_count_v1() -> usize {
    LIVE_VALUES.lock().unwrap().values().sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn payload(result: *mut c_void) -> *mut c_void {
        unsafe { crate::reml_adt_payload(result) }
    }

    #[test]
    fn regex_compiles_finds_captures_and_replaces() {
        unsafe {
            let pattern = crate::runtime_box_string("(é+)");
            let options =
                crate::runtime_owned_record(vec![crate::reml_box_bool(0), crate::reml_box_i64(16)]);
            let compiled = regex_compile_v1(pattern, options);
            assert!(crate::reml_is_ctor_tag(compiled, crate::RESULT_TAG_OK));
            let regex = payload(compiled);
            let text = crate::runtime_box_string("xééy");
            let found = regex_find_v1(regex, text);
            let matched = payload(found);
            assert_eq!(
                crate::reml_unbox_i64(crate::p50_record_field(matched, 0, 3).unwrap()),
                1
            );
            assert_eq!(
                crate::reml_unbox_i64(crate::p50_record_field(matched, 1, 3).unwrap()),
                5
            );
            let captures = regex_captures_v1(regex, text);
            assert!(!payload(captures).is_null());
            let replacement = crate::reml_adt_new(0, crate::runtime_box_string("$0"));
            let limit = crate::reml_box_i64(1);
            let replaced = regex_replace_v1(regex, text, replacement, limit);
            assert_eq!(string(payload(replaced)).as_deref(), Some("x$0y"));
            for value in [replaced, captures, found, compiled] {
                assert!(value_release_v1(value));
            }
            for value in [pattern, options, text, replacement, limit] {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn template_rejects_limit_violations_and_unsupported_syntax() {
        unsafe {
            let source = crate::runtime_box_string("{% if x %}");
            let limits = crate::runtime_owned_record(vec![
                crate::reml_box_i64(64),
                crate::reml_box_i64(8),
                crate::reml_box_i64(4),
            ]);
            let result = template_compile_v1(source, limits);
            assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
            assert!(value_release_v1(result));
            crate::dec_ref(source);
            crate::dec_ref(limits);
        }
    }

    #[test]
    fn template_control_checks_limits_and_html_boundaries_of_both_branches() {
        let source = "雪{% if visible %}{% for value in rows %}{{ value }}{% endfor %}{% endif %}";
        assert!(template::Template::compile(source.into(), 4, 2).is_ok());
        let nodes = template::Template::compile(source.into(), 3, 2).unwrap_err();
        assert_eq!(nodes.code, "official.text.template.limit");
        assert_eq!(&source[nodes.template_span.unwrap()], "{{ value }}");
        let depth = template::Template::compile(source.into(), 4, 1).unwrap_err();
        assert_eq!(depth.code, "official.text.template.depth_limit");
        assert_eq!(
            &source[depth.template_span.unwrap()],
            "{% for value in rows %}"
        );

        for (source, marker) in [
            ("{% if visible %}<p>{{ value }}</p>{% else %}<script>{{ value }}</script>{% endif %}", "{{ value }}</script>"),
            ("{% if visible %}<style>{% endif %}{{ value }}", "{% endif %}"),
            ("<p title=\"{% if visible %}hi{% endif %}\">hi</p>", "{% if visible %}"),
            ("{% for value in rows %}<script>{% endfor %}", "{% endfor %}"),
        ] {
            let template = template::Template::compile(source.into(), 16, 4).unwrap();
            let error = template.check_html().unwrap_err();
            assert_eq!(error.template_span.unwrap().start, source.find(marker).unwrap(), "{source}");
        }
        let allowed = "{% if visible %}<p>{{ value }}</p>{% else %}<script>staticText()</script>{% endif %}<p>{{ value }}</p>";
        assert!(template::Template::compile(allowed.into(), 16, 4)
            .unwrap()
            .check_html()
            .is_ok());

        for (source, marker) in [
            ("雪{% else %}", "{% else %}"),
            ("{% if visible %}{% else %}{% else %}", "{% else %}"),
            ("{% for value in rows %}{% endif %}", "{% endif %}"),
            ("雪{% if visible %}{% else %}", "{% if visible %}"),
        ] {
            let error = template::Template::compile(source.into(), 16, 4).unwrap_err();
            assert_eq!(error.code, "official.text.template.parse");
            assert_eq!(
                error.template_span.unwrap(),
                source.rfind(marker).unwrap()..source.rfind(marker).unwrap() + marker.len()
            );
        }
    }

    #[test]
    fn template_control_executes_in_order_and_restores_shadowed_values() {
        unsafe {
            let wrap = |tag, payload| {
                let value = crate::reml_adt_new(tag, payload);
                crate::dec_ref(payload);
                value
            };
            let first = wrap(5, crate::runtime_box_string("<駅>"));
            let second = wrap(5, crate::runtime_box_string("&終"));
            let rows = wrap(6, crate::runtime_build_ptr_list_payload(&[first, second]));
            crate::dec_ref(first);
            crate::dec_ref(second);
            let outside = wrap(5, crate::runtime_box_string("outside"));
            let show = wrap(1, crate::reml_box_bool(1));
            let empty = wrap(6, crate::runtime_build_ptr_list_payload(&[]));
            let values = HashMap::from([
                ("item".to_owned(), outside),
                ("rows".to_owned(), rows),
                ("show".to_owned(), show),
                ("empty".to_owned(), empty),
            ]);
            let source = concat!(
                "{% if show %}{% for item in rows %}{{ item }}{% endfor %}",
                "{% else %}{{ missing }}{% endif %}",
                "{% for item in empty %}{{ missing }}{% endfor %}:{{ item }}"
            );
            let template = template::Template::compile(source.into(), 16, 4).unwrap();
            template.check_html().unwrap();
            let mut output = template::Output::new(true, 27);
            template.render(&values, &mut output, 0).unwrap();
            assert_eq!(output.text(), Some("&lt;駅&gt;&amp;終:outside"));
            let mut short = template::Output::new(true, 26);
            assert_eq!(
                template.render(&values, &mut short, 0).unwrap_err().code,
                "official.text.template.output_limit"
            );

            let wrong = "雪{% if rows %}…{% endif %}";
            let wrong = template::Template::compile(wrong.into(), 8, 2).unwrap();
            let mut scratch = template::Output::new(true, 27);
            let error = wrong.render(&values, &mut scratch, 0).unwrap_err();
            let carrier = failure_value(error);
            let diagnostic = template_to_diagnostic_v1(carrier);
            let decoded =
                crate::diagnostic_payload_abi::runtime_guard_diagnostic_from_public(diagnostic)
                    .expect("public diagnostic");
            assert_eq!(decoded.code, "template.control.type");
            assert_eq!(
                decoded.extensions["template.source_span"],
                serde_json::json!({
                    "start": 3, "end": 16,
                })
            );
            assert!(value_release_v1(diagnostic));
            crate::dec_ref(carrier);
            for value in values.into_values() {
                crate::dec_ref(value);
            }
        }
    }

    #[test]
    fn template_render_checks_lookup_escaping_and_output_limits() {
        unsafe {
            let source = crate::runtime_box_string("hello {{ name }}");
            let limits = crate::runtime_owned_record(vec![
                crate::reml_box_i64(64),
                crate::reml_box_i64(8),
                crate::reml_box_i64(4),
            ]);
            let compiled = template_compile_v1(source, limits);
            assert!(crate::reml_is_ctor_tag(compiled, crate::RESULT_TAG_OK));
            let template = payload(compiled);
            let key = crate::runtime_box_string("name");
            let raw = crate::runtime_box_string("<Reml>");
            let value = crate::reml_adt_new(5, raw);
            crate::dec_ref(raw);
            let map =
                crate::runtime_map_insert_owned_local(crate::Map_u002Eempty_map(), key, value);
            let options =
                crate::runtime_owned_record(vec![crate::reml_box_bool(1), crate::reml_box_i64(64)]);
            let rendered = template_render_v1(template, map, options);
            assert_eq!(
                string(payload(rendered)).as_deref(),
                Some("hello &lt;Reml&gt;")
            );

            let tiny =
                crate::runtime_owned_record(vec![crate::reml_box_bool(0), crate::reml_box_i64(4)]);
            let limited = template_render_v1(template, map, tiny);
            assert!(crate::reml_is_ctor_tag(limited, crate::RESULT_TAG_ERR));
            assert!(value_retain_v1(template));
            assert!(value_release_v1(template));
            for result in [limited, rendered, compiled] {
                assert!(value_release_v1(result));
            }
            for input in [source, limits, map, options, tiny] {
                crate::dec_ref(input);
            }
        }
    }

    #[test]
    fn template_sink_preserves_successful_chunks_and_stops_on_failure() {
        use std::cell::RefCell;

        thread_local! {
            static CHUNKS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        }

        extern "C" {
            fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
        }

        unsafe extern "C" fn record(
            _: *mut c_void,
            _: i64,
            arguments: *mut *mut c_void,
        ) -> *mut c_void {
            let chunk = unsafe { string(*arguments) }.expect("text chunk");
            if chunk == "&amp;" {
                let payload = unsafe {
                    failure_value(Failure::new("fixture.sink", "sink rejected ampersand"))
                };
                let result = unsafe { crate::reml_adt_new(crate::RESULT_TAG_ERR, payload) };
                unsafe { crate::dec_ref(payload) };
                return result;
            }
            CHUNKS.with_borrow_mut(|chunks| chunks.push(chunk));
            unsafe { crate::reml_adt_new(crate::RESULT_TAG_OK, std::ptr::null_mut()) }
        }

        unsafe {
            let prefix = "駅".repeat(3000);
            let source = crate::runtime_box_string(&format!("{prefix}{{{{ value }}}}DONE"));
            let limits = crate::runtime_owned_record(vec![
                crate::reml_box_i64(10000),
                crate::reml_box_i64(8),
                crate::reml_box_i64(4),
            ]);
            let compiled = template_compile_v1(source, limits);
            assert!(crate::reml_is_ctor_tag(compiled, crate::RESULT_TAG_OK));
            let template = payload(compiled);
            let raw = crate::runtime_box_string("雪&");
            let value = crate::reml_adt_new(5, raw);
            crate::dec_ref(raw);
            let map = crate::runtime_map_insert_owned_local(
                crate::Map_u002Eempty_map(),
                crate::runtime_box_string("value"),
                value,
            );
            let sink = reml_closure_new(std::ptr::null_mut(), record as *mut c_void);
            for (escape, limit, code, expected) in [
                (0, 9008, None, format!("{prefix}雪&DONE")),
                (
                    1,
                    9012,
                    Some("template.sink.failure"),
                    format!("{prefix}雪"),
                ),
                (
                    1,
                    9007,
                    Some("template.output.limit"),
                    format!("{prefix}雪"),
                ),
            ] {
                let options = crate::runtime_owned_record(vec![
                    crate::reml_box_bool(escape),
                    crate::reml_box_i64(limit),
                ]);
                let rendered = template_render_to_sink_v1(template, map, options, sink);
                let chunks = CHUNKS.with_borrow_mut(std::mem::take);
                assert!(chunks.len() >= 3);
                assert_eq!(chunks.concat(), expected);
                if let Some(code) = code {
                    assert!(crate::reml_is_ctor_tag(rendered, crate::RESULT_TAG_ERR));
                    let diagnostic = template_to_diagnostic_v1(payload(rendered));
                    let decoded =
                        crate::diagnostic_payload_abi::runtime_guard_diagnostic_from_public(
                            diagnostic,
                        )
                        .expect("public diagnostic");
                    assert_eq!(decoded.code, code);
                    assert!(value_release_v1(diagnostic));
                } else {
                    assert!(crate::reml_is_ctor_tag(rendered, crate::RESULT_TAG_OK));
                }
                assert!(value_release_v1(rendered));
                crate::dec_ref(options);
            }
            assert!(value_release_v1(compiled));
            for input in [source, limits, map, sink] {
                crate::dec_ref(input);
            }
        }
    }

    #[test]
    fn template_html_accepts_text_and_rejects_unhandled_contexts_at_the_interpolation() {
        for source in [
            "<!DOCTYPE html><!-- 静的なメモ --><p title='>'>{{ name }}</p>",
            "<script>const label = '静的';</ScRiPt><p>{{ name }}</p>",
            "<script>const result = 1 < 2;</script><p>{{ name }}</p>",
            "<p>1 < 2 | {{ name }}</p>",
            "<p>{{ name }}</p><style>.title { color: red }</style><p>{{ name }}</p>",
            "<textarea>静的</textarea><p>{{ name }}</p>",
        ] {
            let template = template::Template::compile(source.to_owned(), 16, 4).unwrap();
            assert!(template.check_html().is_ok(), "{source}");
        }
        for source in [
            "雪<a href=\"{{ name }}\">駅</a>",
            "<div title={{ name }}>駅</div>",
            "<script>const label = '{{ name }}';</script>",
            "<style>.title { color: {{ name }} }</style>",
            "<textarea>{{ name }}</textarea>",
            "<!-- {{ name }} -->",
            "<{{ name }}>駅",
            "<plaintext></plaintext><p>{{ name }}</p>",
            "<svg></svg><p>{{ name }}</p>",
            "<script><!-- <script> </script> {{ name }}</script>",
            "<select><style><script></style>{{ name }}</script>",
            "<!--> <script> --> {{ name }}</script>",
        ] {
            let template = template::Template::compile(source.to_owned(), 16, 4).unwrap();
            let error = template.check_html().unwrap_err();
            assert_eq!(
                error.code, "official.text.template.html_context",
                "{source}"
            );
            assert_eq!(&source[error.template_span.unwrap()], "{{ name }}");
        }
    }

    #[test]
    fn template_compile_points_to_filter_names_and_distinguishes_literal_pipes() {
        let source = "雪 | {{ name | upper }}";
        let error = template::Template::compile(source.to_owned(), 16, 4).unwrap_err();
        assert_eq!(error.code, "official.text.template.unknown_filter");
        let start = source.find("upper").unwrap();
        assert_eq!(error.template_span, Some(start..start + 5));

        unsafe {
            let carrier = failure_value(error);
            let diagnostic = template_to_diagnostic_v1(carrier);
            let decoded =
                crate::diagnostic_payload_abi::runtime_guard_diagnostic_from_public(diagnostic)
                    .expect("public diagnostic");
            assert_eq!(decoded.code, "template.filter.unknown");
            assert_eq!(
                decoded.extensions["template.source_span"],
                serde_json::json!({
                    "start": start, "end": start + 5,
                })
            );
            crate::dec_ref(carrier);
            assert!(value_release_v1(diagnostic));
        }

        let literal = template::Template::compile("雪 | 駅".to_owned(), 1, 4).unwrap();
        let mut rendered = template::Output::new(false, 16);
        unsafe { literal.render(&HashMap::new(), &mut rendered, 0) }.unwrap();
        assert_eq!(rendered.text(), Some("雪 | 駅"));
        let mismatched = template::Template::compile("}}{{ name".to_owned(), 8, 4).unwrap_err();
        assert_eq!(mismatched.template_span, Some(0..2));
    }

    #[test]
    fn template_filter_registry_keeps_callbacks_and_escapes_after_the_pipeline() {
        extern "C" {
            fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
        }

        unsafe extern "C" fn choose_argument(
            _env: *mut c_void,
            _argc: i64,
            argv: *mut *mut c_void,
        ) -> *mut c_void {
            let argument = crate::reml_runtime_list_head(*argv.add(1));
            let result = crate::reml_adt_new(crate::RESULT_TAG_OK, argument);
            crate::dec_ref(argument);
            result
        }

        unsafe extern "C" fn wrap_value(
            _env: *mut c_void,
            _argc: i64,
            argv: *mut *mut c_void,
        ) -> *mut c_void {
            let input = string(crate::reml_adt_payload(*argv)).unwrap();
            let text = crate::runtime_box_string(&format!("<{input}>"));
            let wrapped = crate::reml_adt_new(5, text);
            crate::dec_ref(text);
            let result = crate::reml_adt_new(crate::RESULT_TAG_OK, wrapped);
            crate::dec_ref(wrapped);
            result
        }

        unsafe {
            let empty = template_filters_empty_v1();
            let choose_name = crate::runtime_box_string("choose");
            let wrap_name = crate::runtime_box_string("wrap");
            let choose = reml_closure_new(std::ptr::null_mut(), choose_argument as *mut c_void);
            let wrap = reml_closure_new(std::ptr::null_mut(), wrap_value as *mut c_void);
            let chosen = template_filters_register_pure_v1(empty, choose_name, choose);
            assert!(crate::reml_is_ctor_tag(chosen, crate::RESULT_TAG_OK));
            let registry = template_filters_register_pure_v1(payload(chosen), wrap_name, wrap);
            assert!(crate::reml_is_ctor_tag(registry, crate::RESULT_TAG_OK));

            let duplicate = template_filters_register_pure_v1(payload(registry), wrap_name, wrap);
            assert!(crate::reml_is_ctor_tag(duplicate, crate::RESULT_TAG_ERR));
            let duplicate_diagnostic = template_to_diagnostic_v1(payload(duplicate));
            let decoded = crate::diagnostic_payload_abi::runtime_guard_diagnostic_from_public(
                duplicate_diagnostic,
            )
            .expect("public diagnostic");
            assert_eq!(decoded.code, "template.filter.duplicate");

            let source = crate::runtime_box_string("{{ input | choose(別名) | wrap }}");
            let limits = crate::runtime_owned_record(vec![
                crate::reml_box_i64(64),
                crate::reml_box_i64(5),
                crate::reml_box_i64(2),
            ]);
            let absent = template_compile_with_filters_v1(source, limits, payload(chosen));
            assert!(crate::reml_is_ctor_tag(absent, crate::RESULT_TAG_ERR));
            let compiled = template_compile_with_filters_v1(source, limits, payload(registry));
            assert!(crate::reml_is_ctor_tag(compiled, crate::RESULT_TAG_OK));
            for tracked in [
                duplicate_diagnostic,
                duplicate,
                absent,
                registry,
                chosen,
                empty,
            ] {
                assert!(value_release_v1(tracked));
            }
            for ptr in [choose_name, wrap_name, choose, wrap, source, limits] {
                crate::dec_ref(ptr);
            }

            let mut values = crate::Map_u002Eempty_map();
            for (name, text) in [("input", "wrong"), ("別名", "駅&")] {
                let raw = crate::runtime_box_string(text);
                let val = crate::reml_adt_new(5, raw);
                crate::dec_ref(raw);
                values = crate::runtime_map_insert_owned_local(
                    values,
                    crate::runtime_box_string(name),
                    val,
                );
            }
            for (escape, limit, expected) in [
                (1, 16, Some("&lt;駅&amp;&gt;")),
                (0, 6, Some("<駅&>")),
                (1, 15, None),
            ] {
                let options = crate::runtime_owned_record(vec![
                    crate::reml_box_bool(escape),
                    crate::reml_box_i64(limit),
                ]);
                let output = template_render_v1(payload(compiled), values, options);
                if let Some(text) = expected {
                    assert!(crate::reml_is_ctor_tag(output, crate::RESULT_TAG_OK));
                    assert_eq!(string(payload(output)).as_deref(), Some(text));
                } else {
                    assert!(crate::reml_is_ctor_tag(output, crate::RESULT_TAG_ERR));
                }
                assert!(value_release_v1(output));
                crate::dec_ref(options);
            }
            crate::dec_ref(values);
            assert!(value_release_v1(compiled));
        }
    }

    #[test]
    fn secure_template_filter_checks_registration_and_render_against_current_grants() {
        use crate::capability::{
            CapabilityDescriptor, CapabilityHandle, CapabilityProvider, CapabilityRegistry,
            IoCapability, IoCapabilityMetadata,
        };
        use crate::launch_capability_abi::{
            reml_capture_launch_capabilities_v1, reml_release_launch_capabilities_v1,
            with_native_launch_capabilities,
        };
        use crate::stage::StageId;
        use std::sync::atomic::{AtomicUsize, Ordering};

        extern "C" {
            fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
        }

        static CALLS: AtomicUsize = AtomicUsize::new(0);
        unsafe extern "C" fn identity(
            _env: *mut c_void,
            _argc: i64,
            args: *mut *mut c_void,
        ) -> *mut c_void {
            CALLS.fetch_add(1, Ordering::Relaxed);
            crate::reml_adt_new(crate::RESULT_TAG_OK, *args)
        }

        let _guard = crate::test_support::lock();
        let cap_id = "example.template-filter";
        let provider = CapabilityRegistry::registry();
        let descriptor =
            CapabilityDescriptor::new(cap_id, StageId::Stable, ["io"], CapabilityProvider::Core);
        provider
            .register(CapabilityHandle::Io(IoCapability::new(
                descriptor,
                IoCapabilityMetadata::default(),
            )))
            .unwrap();
        let launch = |grant| {
            with_native_launch_capabilities(grant, || reml_capture_launch_capabilities_v1())
        };
        let denied = launch(String::new());
        let beta = launch(format!("{cap_id}@beta"));
        let stable = launch(format!("{cap_id}@stable"));
        unsafe {
            let source_text = "雪{{ name | guarded }}";
            let source = crate::runtime_box_string(source_text);
            let empty = template_filters_empty_v1();
            let name = crate::runtime_box_string("guarded");
            let capability = crate::runtime_box_string(cap_id);
            let stage = crate::reml_adt_new(
                StageId::Stable.to_public_tag().unwrap() as i32,
                std::ptr::null_mut(),
            );
            let callback = reml_closure_new(std::ptr::null_mut(), identity as *mut c_void);
            let register = |launch| {
                template_filters_register_secure_v1(
                    empty, name, callback, capability, stage, launch,
                )
            };
            let diagnostic = |result, code| {
                assert!(crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR));
                let diag = template_to_diagnostic_v1(payload(result));
                let decoded =
                    crate::diagnostic_payload_abi::runtime_guard_diagnostic_from_public(diag)
                        .expect("public diagnostic");
                assert!(value_release_v1(diag));
                assert_eq!(decoded.code, code);
                assert!(value_release_v1(result));
                decoded
            };
            let denied_diagnostic = |result| diagnostic(result, "template.capability.missing");
            assert!(denied_diagnostic(register(denied))
                .message
                .contains("execution.capability.denied"));
            assert!(denied_diagnostic(register(beta))
                .message
                .contains("execution.capability.stage_insufficient"));
            let registry = register(stable);
            assert!(crate::reml_is_ctor_tag(registry, crate::RESULT_TAG_OK));

            let limits = crate::runtime_owned_record(vec![
                crate::reml_box_i64(64),
                crate::reml_box_i64(8),
                crate::reml_box_i64(2),
            ]);
            let start = source_text.find("guarded").unwrap();
            let span = serde_json::json!({ "start": start, "end": start + "guarded".len() });
            let pure_error = diagnostic(
                template_compile_with_filters_v1(source, limits, payload(registry)),
                "template.filter.requires_secure_template",
            );
            assert_eq!(pure_error.extensions["template.source_span"], span);
            let compiled = template_compile_with_capabilities_v1(source, limits, payload(registry));
            assert!(crate::reml_is_ctor_tag(compiled, crate::RESULT_TAG_OK));
            let template = payload(compiled);
            let options =
                crate::runtime_owned_record(vec![crate::reml_box_bool(0), crate::reml_box_i64(64)]);
            let values = template_values_fixture_v1(b"name".as_ptr(), 4, b"value".as_ptr(), 5);
            let render =
                |launch| template_render_with_capabilities_v1(template, values, options, launch);
            let failure = denied_diagnostic(render(denied));
            assert_eq!(failure.extensions["template.source_span"], span);
            assert!(failure.message.contains(cap_id));
            assert!(denied_diagnostic(render(beta))
                .message
                .contains("execution.capability.stage_insufficient"));
            diagnostic(
                template_render_v1(template, values, options),
                "template.owner.invalid",
            );
            assert_eq!(CALLS.load(Ordering::Relaxed), 0);
            let rendered = render(stable);
            assert_eq!(string(payload(rendered)).as_deref(), Some("雪value"));
            assert!(value_release_v1(rendered));
            provider.unregister(cap_id).unwrap();
            assert!(denied_diagnostic(render(stable))
                .message
                .contains("execution.capability.not_registered"));
            assert_eq!(CALLS.load(Ordering::Relaxed), 1);

            for tracked in [compiled, registry, empty] {
                assert!(value_release_v1(tracked));
            }
            for ptr in [
                source, name, capability, stage, callback, limits, options, values,
            ] {
                crate::dec_ref(ptr);
            }
        }
        for handle in [denied, beta, stable] {
            reml_release_launch_capabilities_v1(handle);
        }
    }

    #[test]
    fn template_bounded_output_counts_escaped_utf8_bytes() {
        let mut html = template::Output::new(true, 12);
        assert!(html.literal("<p>").is_ok());
        assert!(html.value("<駅>").is_err());
        assert!(html.text().unwrap().len() <= 12);

        let mut text = template::Output::new(false, 12);
        text.literal("<p>").unwrap();
        text.value("<駅>").unwrap();
        text.literal("</p>").unwrap();
        assert_eq!(text.text(), Some("<p><駅></p>"));
        assert_eq!(text.text().unwrap().len(), 12);
    }

    #[test]
    fn relocated_defaults_and_diagnostics_return_package_carriers() {
        unsafe {
            let options = regex_options_default_v1();
            assert!(!options.is_null());
            assert!(!boolean(crate::p50_record_field(options, 0, 2).unwrap()).unwrap());
            assert_eq!(
                integer(crate::p50_record_field(options, 1, 2).unwrap()),
                Some(4096)
            );

            let mode = regex_run_mode_default_v1();
            assert!(crate::p50_record_field(mode, 0, 3).unwrap().is_null());
            assert!(crate::p50_record_field(mode, 1, 3).unwrap().is_null());
            assert!(!boolean(crate::p50_record_field(mode, 2, 3).unwrap()).unwrap());

            let error = failure_value(Failure::new("official.text.regex.syntax", "unclosed group"));
            let diagnostic = regex_to_diagnostic_v1(error);
            assert_eq!(
                string(crate::p50_record_field(diagnostic, 2, 23).unwrap()).as_deref(),
                Some("unclosed group")
            );
            assert_eq!(
                string(crate::p50_record_field(diagnostic, 7, 23).unwrap()).as_deref(),
                Some("regex.syntax")
            );
            assert!(value_release_v1(options));
            assert!(value_release_v1(mode));
            assert!(value_release_v1(diagnostic));
            crate::dec_ref(error);
        }
    }
}
