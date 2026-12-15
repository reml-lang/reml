//! Compiled templates and bounded output for the official text provider.

mod filter;
mod html;
mod render;
mod syntax;

use super::{error_field, string, Failure};
use std::ffi::c_void;
use std::ops::Range;
use std::sync::Arc;

pub(super) use filter::{FilterCapability, FilterRegistry};

#[derive(Debug)]
pub(super) struct Template {
    source: String,
    instructions: Vec<Instruction>,
    max_depth: usize,
    filters: Arc<FilterRegistry>,
    html_conflict: Option<(Range<usize>, &'static str)>,
}

#[derive(Debug)]
struct Instruction {
    span: Range<usize>,
    operation: Operation,
}

#[derive(Debug)]
enum Operation {
    Literal,
    Value {
        name: Range<usize>,
        filters: Vec<filter::FilterCall>,
    },
    If {
        name: Box<str>,
        skip: usize,
    },
    For {
        binding: Box<str>,
        name: Box<str>,
        skip: usize,
    },
    Jump(usize),
    Next(usize),
}

impl Template {
    pub(super) fn check_pure_filters(&self) -> Result<(), Failure> {
        for instruction in &self.instructions {
            let Operation::Value { filters, .. } = &instruction.operation else {
                continue;
            };
            if let Some(call) = filters
                .iter()
                .find(|call| self.filters.requires_capability(call))
            {
                let name = &self.source[call.name.clone()];
                return Err(Failure::at(
                    "official.text.template.requires_secure_template",
                    format!("フィルター `{name}` を使うテンプレートは compile_with_capabilities でコンパイルしてください。"),
                    call.name.clone(),
                ));
            }
        }
        Ok(())
    }

    pub(super) fn check_html(&self) -> Result<(), Failure> {
        if let Some((span, context)) = &self.html_conflict {
            return Err(Failure::at(
                "official.text.template.html_context",
                format!("HTMLの{context}にテンプレートの構文を置けません。"),
                span.clone(),
            ));
        }
        Ok(())
    }
}

extern "C" {
    fn reml_callback_call_with_panic_reason_v1(
        closure: *mut c_void,
        argc: i64,
        argv: *mut *mut c_void,
        result: *mut *mut c_void,
        reason: *mut *mut c_void,
    ) -> bool;
}

/// Owns a runtime value across callback invocation and result decoding.
#[derive(Debug)]
struct OwnedValue(*mut c_void);

impl OwnedValue {
    pub(super) fn as_ptr(&self) -> *mut c_void {
        self.0
    }
}

impl Clone for OwnedValue {
    fn clone(&self) -> Self {
        unsafe { crate::inc_ref(self.0) };
        Self(self.0)
    }
}

impl Drop for OwnedValue {
    fn drop(&mut self) {
        unsafe { crate::dec_ref(self.0) };
    }
}

unsafe fn invoke_callback(
    closure: *mut c_void,
    arguments: &mut [*mut c_void],
) -> Result<OwnedValue, String> {
    let mut result = OwnedValue(std::ptr::null_mut());
    let mut reason = OwnedValue(std::ptr::null_mut());
    let returned = unsafe {
        reml_callback_call_with_panic_reason_v1(
            closure,
            arguments.len() as i64,
            arguments.as_mut_ptr(),
            &mut result.0,
            &mut reason.0,
        )
    };
    if returned {
        Ok(result)
    } else {
        Err(unsafe { string(reason.as_ptr()) }.unwrap_or_default())
    }
}

pub(super) struct Sink(*mut c_void);

impl Sink {
    pub(super) unsafe fn new(callback: *mut c_void) -> Result<Self, Failure> {
        if callback.is_null()
            || unsafe { crate::reml_get_type_tag(callback) } != crate::REML_TAG_CLOSURE
        {
            return Err(Failure::new(
                "official.text.template.sink_invalid",
                "出力先には関数値を指定してください。",
            ));
        }
        Ok(Self(callback))
    }

    fn write(&self, chunk: &str) -> Result<(), Failure> {
        let chunk = OwnedValue(unsafe { crate::runtime_box_string(chunk) });
        let result =
            unsafe { invoke_callback(self.0, &mut [chunk.as_ptr()]) }.map_err(|reason| {
                Failure::new(
                    "official.text.template.sink_panic",
                    format!("テンプレートの出力先が panic を起こしました。 {reason}"),
                )
            })?;
        if unsafe { crate::reml_is_ctor_tag(result.as_ptr(), crate::RESULT_TAG_OK) } {
            return Ok(());
        }
        let detail = unsafe {
            if crate::reml_is_ctor_tag(result.as_ptr(), crate::RESULT_TAG_ERR) {
                let error = crate::reml_adt_payload(result.as_ptr());
                error_field(error, 1).and_then(|message| string(message))
            } else {
                None
            }
        };
        Err(Failure::new(
            "official.text.template.sink_failed",
            format!(
                "テンプレートの出力先で書き込みに失敗しました。 {}",
                detail.as_deref().unwrap_or("出力先の戻り値が不正です。")
            ),
        ))
    }
}

enum Destination {
    Buffer(String),
    Sink(Sink),
}

const MAX_SINK_CHUNK_BYTES: usize = 8192;

pub(super) struct Output {
    destination: Destination,
    written: usize,
    escape: bool,
    limit: usize,
}

impl Output {
    pub(super) fn new(escape: bool, limit: usize) -> Self {
        Self {
            destination: Destination::Buffer(String::new()),
            written: 0,
            escape,
            limit,
        }
    }

    pub(super) fn with_sink(escape: bool, limit: usize, sink: Sink) -> Self {
        Self {
            destination: Destination::Sink(sink),
            written: 0,
            escape,
            limit,
        }
    }

    pub(super) fn text(&self) -> Option<&str> {
        match &self.destination {
            Destination::Buffer(text) => Some(text),
            Destination::Sink(_) => None,
        }
    }

    pub(super) fn literal(&mut self, chunk: &str) -> Result<(), Failure> {
        if chunk.len() > self.limit - self.written {
            return Err(Failure::new(
                "official.text.template.output_limit",
                "render output exceeds max_output_bytes",
            ));
        }
        match &mut self.destination {
            Destination::Sink(sink) => {
                let mut remaining = chunk;
                while !remaining.is_empty() {
                    let mut end = remaining.len().min(MAX_SINK_CHUNK_BYTES);
                    while !remaining.is_char_boundary(end) {
                        end -= 1;
                    }
                    let (piece, rest) = remaining.split_at(end);
                    sink.write(piece)?;
                    remaining = rest;
                }
            }
            Destination::Buffer(text) => text.push_str(chunk),
        }
        self.written += chunk.len();
        Ok(())
    }

    pub(super) fn value(&mut self, text: &str) -> Result<(), Failure> {
        if !self.escape {
            return self.literal(text);
        }
        let mut start = 0;
        for (offset, ch) in text.char_indices() {
            let escaped = match ch {
                '&' => "&amp;",
                '<' => "&lt;",
                '>' => "&gt;",
                '"' => "&quot;",
                '\'' => "&#39;",
                _ => continue,
            };
            self.literal(&text[start..offset])?;
            self.literal(escaped)?;
            start = offset + ch.len_utf8();
        }
        self.literal(&text[start..])
    }
}
