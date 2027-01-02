//! Compiled templates and callback invocation.

use super::filter::{FilterCall, FilterRegistry};
use super::{string, Failure};
use std::ffi::c_void;
use std::ops::Range;
use std::sync::Arc;

#[derive(Debug)]
pub(super) struct Program {
    pub(super) source: String,
    pub(super) instructions: Vec<Instruction>,
    pub(super) max_depth: usize,
    pub(super) filters: Arc<FilterRegistry>,
    pub(super) html_conflict: Option<(Range<usize>, &'static str)>,
}

#[derive(Debug)]
pub(super) struct Instruction {
    pub(super) span: Range<usize>,
    pub(super) operation: Operation,
}

#[derive(Debug)]
pub(super) enum Operation {
    Literal,
    Value {
        name: Range<usize>,
        filters: Vec<FilterCall>,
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

impl Program {
    pub(super) fn check_html(&self) -> Result<(), Failure> {
        if let Some((span, context)) = &self.html_conflict {
            return Err(Failure::at(
                "std.text.template.html_context",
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
pub(super) struct OwnedValue(pub(super) *mut c_void);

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

pub(super) unsafe fn invoke_callback(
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
