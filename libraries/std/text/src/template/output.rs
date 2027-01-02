//! Bounded output to a string or to a caller's function.

use super::program::{invoke_callback, OwnedValue};
use super::{error_field, string, Failure};
use std::ffi::c_void;

pub(super) struct Sink(*mut c_void);

impl Sink {
    pub(super) unsafe fn new(callback: *mut c_void) -> Result<Self, Failure> {
        if callback.is_null()
            || unsafe { crate::reml_get_type_tag(callback) } != crate::REML_TAG_CLOSURE
        {
            return Err(Failure::new(
                "std.text.template.sink_invalid",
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
                    "std.text.template.sink_panic",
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
            "std.text.template.sink_failed",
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
                "std.text.template.output_limit",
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
