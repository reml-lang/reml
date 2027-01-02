//! `std.text.template`: template compilation, filter registration, and bounded rendering.

use std::collections::HashMap;
use std::ffi::c_void;
use std::ops::Range;
use std::sync::Arc;

mod filter;
mod html;
mod output;
mod program;
mod render;
mod syntax;

use filter::FilterRegistry;
use output::{Output, Sink};
use program::Program;

const OWNER_MAGIC: u64 = 0x4f54_4558_545f_5631;

#[derive(Debug)]
enum Compiled {
    Template(Program),
    FilterRegistry(Arc<FilterRegistry>),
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
    result
}

fn diagnostic_code(code: &str) -> &'static str {
    match code {
        "std.text.template.parse" => "template.parse",
        "std.text.template.missing_value" => "template.value.missing",
        "std.text.template.control_type" => "template.control.type",
        "std.text.template.output_limit" => "template.output.limit",
        "std.text.template.html_context" => "template.html.unsupported_context",
        "std.text.template.unknown_filter" => "template.filter.unknown",
        "std.text.template.filter_invalid" => "template.filter.invalid",
        "std.text.template.filter_duplicate" => "template.filter.duplicate",
        "std.text.template.filter_failed" => "template.filter.failure",
        "std.text.template.filter_panic" => "template.filter.panic",
        "std.text.template.sink_failed" => "template.sink.failure",
        "std.text.template.sink_invalid" => "template.sink.invalid",
        "std.text.template.sink_panic" => "template.sink.panic",
        "std.text.template.invalid_owner" => "template.owner.invalid",
        _ => "template.render.failure",
    }
}

unsafe fn diagnostic_from_error(error: *mut c_void) -> *mut c_void {
    let code = error_field(error, 0)
        .and_then(|value| unsafe { string(value) })
        .unwrap_or_else(|| "std.text.template.invalid_error".into());
    let message = error_field(error, 1)
        .and_then(|value| unsafe { string(value) })
        .unwrap_or_else(|| "TemplateError is invalid".into());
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
        code: diagnostic_code(&code),
        domain: "template",
        severity: crate::prelude::ensure::DiagnosticSeverity::Error,
        message,
        notes: Vec::new(),
        extensions,
        audit_metadata: serde_json::Map::new(),
    };
    unsafe { crate::runtime_build_guard_diagnostic_payload(&diagnostic) }
}

fn error_field(error: *mut c_void, index: usize) -> Option<*mut c_void> {
    crate::p50_record_field(error, index, 4).or_else(|| crate::p50_record_field(error, index, 2))
}

#[export_name = "reml_std_text_template_to_diagnostic_v1"]
pub extern "C" fn template_to_diagnostic_v1(error: *mut c_void) -> *mut c_void {
    unsafe { diagnostic_from_error(error) }
}

#[export_name = "reml_std_text_template_compile_v1"]
pub extern "C" fn template_compile_v1(source: *mut c_void, limits: *mut c_void) -> *mut c_void {
    compile_template(source, limits, None)
}

#[export_name = "reml_std_text_template_filters_empty_v1"]
pub extern "C" fn template_filters_empty_v1() -> *mut c_void {
    owner(Compiled::FilterRegistry(Arc::default()))
}

#[export_name = "reml_std_text_template_filters_register_pure_v1"]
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
                    "std.text.template.filter_invalid",
                    "フィルター名には Str が必要です。",
                )
            })?;
            let next = registry.with_filter(name, callback)?;
            Ok(owner(Compiled::FilterRegistry(Arc::new(next))))
        })())
    }
}

#[export_name = "reml_std_text_template_compile_with_filters_v1"]
pub extern "C" fn template_compile_with_filters_v1(
    source: *mut c_void,
    limits: *mut c_void,
    registry: *mut c_void,
) -> *mut c_void {
    compile_template(source, limits, Some(registry))
}

unsafe fn filter_registry(value: *mut c_void) -> Result<&'static Arc<FilterRegistry>, Failure> {
    match unsafe { owner_ref(value) }.map(|owner| &owner.compiled) {
        Some(Compiled::FilterRegistry(registry)) => Ok(registry),
        _ => Err(Failure::new(
            "std.text.template.filter_invalid",
            "フィルターの登録表が不正です。",
        )),
    }
}

fn compile_template(
    source: *mut c_void,
    limits: *mut c_void,
    registry: Option<*mut c_void>,
) -> *mut c_void {
    unsafe {
        result_value((|| {
            let source = string(source).ok_or_else(|| {
                Failure::new("std.text.template.invalid_input", "source must be Str")
            })?;
            let max_source = integer(crate::p50_record_field(limits, 0, 3).ok_or_else(|| {
                Failure::new(
                    "std.text.template.invalid_limits",
                    "TemplateLimits is invalid",
                )
            })?)
            .unwrap_or(0);
            let max_nodes = integer(crate::p50_record_field(limits, 1, 3).ok_or_else(|| {
                Failure::new(
                    "std.text.template.invalid_limits",
                    "TemplateLimits is invalid",
                )
            })?)
            .unwrap_or(0);
            let max_depth = integer(crate::p50_record_field(limits, 2, 3).ok_or_else(|| {
                Failure::new(
                    "std.text.template.invalid_limits",
                    "TemplateLimits is invalid",
                )
            })?)
            .unwrap_or(0);
            if max_source == 0 || max_nodes == 0 || max_depth == 0 || source.len() > max_source {
                return Err(Failure::new(
                    "std.text.template.limit",
                    "template limits are zero or exceeded",
                ));
            }
            let template = match registry {
                Some(value) => Program::compile_with_filters(
                    source,
                    max_nodes,
                    max_depth,
                    Arc::clone(filter_registry(value)?),
                )?,
                None => Program::compile(source, max_nodes, max_depth)?,
            };
            Ok(owner(Compiled::Template(template)))
        })())
    }
}

unsafe fn render_template_value(
    value: *mut c_void,
    depth: usize,
    max_depth: usize,
    output: &mut Output,
) -> Result<(), Failure> {
    if depth > max_depth {
        return Err(Failure::new(
            "std.text.template.depth_limit",
            "TemplateValue exceeds max_depth",
        ));
    }
    if crate::reml_is_ctor_tag(value, 0) {
        return output.literal("null");
    }
    let payload = crate::reml_adt_payload(value);
    if crate::reml_is_ctor_tag(value, 1) {
        let value = boolean(payload).ok_or_else(|| {
            Failure::new("std.text.template.invalid_value", "Bool payload is invalid")
        })?;
        return output.literal(if value { "true" } else { "false" });
    }
    let unsigned = crate::reml_is_ctor_tag(value, 3);
    if unsigned || crate::reml_is_ctor_tag(value, 2) {
        if payload.is_null() || crate::reml_get_type_tag(payload) != crate::REML_TAG_INT {
            return Err(Failure::new(
                "std.text.template.invalid_value",
                "integer payload is invalid",
            ));
        }
        let value = crate::reml_unbox_i64(payload);
        // `UInt` shares the 64-bit integer box with `Int`.
        return output.literal(&if unsigned {
            (value as u64).to_string()
        } else {
            value.to_string()
        });
    }
    if crate::reml_is_ctor_tag(value, 4)
        && crate::reml_get_type_tag(payload) == crate::REML_TAG_FLOAT
    {
        return output.literal(&crate::reml_unbox_float(payload).to_string());
    }
    if crate::reml_is_ctor_tag(value, 5) {
        let value = string(payload).ok_or_else(|| {
            Failure::new("std.text.template.invalid_value", "Str payload is invalid")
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
                "std.text.template.invalid_value",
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
        "std.text.template.invalid_value",
        "unknown TemplateValue constructor",
    ))
}

#[export_name = "reml_std_text_template_render_v1"]
pub extern "C" fn template_render_v1(
    template: *mut c_void,
    values: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    render_template(template, values, options, None)
}

#[export_name = "reml_std_text_template_render_to_sink_v1"]
pub extern "C" fn template_render_to_sink_v1(
    template: *mut c_void,
    values: *mut c_void,
    options: *mut c_void,
    sink: *mut c_void,
) -> *mut c_void {
    render_template(template, values, options, Some(sink))
}

fn render_template(
    template: *mut c_void,
    values: *mut c_void,
    options: *mut c_void,
    sink: Option<*mut c_void>,
) -> *mut c_void {
    unsafe {
        result_value((|| {
            let owner = owner_ref(template).ok_or_else(|| {
                Failure::new(
                    "std.text.template.invalid_owner",
                    "Template owner is invalid",
                )
            })?;
            let Compiled::Template(template) = &owner.compiled else {
                return Err(Failure::new(
                    "std.text.template.invalid_owner",
                    "Template owner is invalid",
                ));
            };
            let escape = boolean(crate::p50_record_field(options, 0, 2).ok_or_else(|| {
                Failure::new(
                    "std.text.template.invalid_options",
                    "RenderOptions is invalid",
                )
            })?)
            .unwrap_or(false);
            let max_output = integer(crate::p50_record_field(options, 1, 2).ok_or_else(|| {
                Failure::new(
                    "std.text.template.invalid_options",
                    "RenderOptions is invalid",
                )
            })?)
            .unwrap_or(0);
            if max_output == 0 {
                return Err(Failure::new(
                    "std.text.template.output_limit",
                    "max_output_bytes must be nonzero",
                ));
            }
            if escape {
                template.check_html()?;
            }
            let entries = crate::runtime_map_entries(values).ok_or_else(|| {
                Failure::new("std.text.template.invalid_values", "values must be Map")
            })?;
            let mut lookup = HashMap::new();
            for (key, value) in entries {
                if let Some(key) = string(key) {
                    lookup.insert(key, value);
                }
            }
            let mut out = match sink {
                Some(sink) => Output::with_sink(escape, max_output, Sink::new(sink)?),
                None => Output::new(escape, max_output),
            };
            template.render(&lookup, &mut out)?;
            Ok(out
                .text()
                .map_or(std::ptr::null_mut(), |text| crate::runtime_box_string(text)))
        })())
    }
}

#[cfg(test)]
mod tests;
