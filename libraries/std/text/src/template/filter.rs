//! Registered filters and their application during rendering.

use super::program::{invoke_callback, OwnedValue};
use super::syntax::identifier;
use super::{error_field, string, Failure};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::ops::Range;

#[derive(Clone, Debug, Default)]
pub(super) struct FilterRegistry {
    names: BTreeMap<String, usize>,
    filters: Vec<Filter>,
}

#[derive(Clone, Debug)]
struct Filter {
    callback: OwnedValue,
}

#[derive(Debug)]
pub(super) struct FilterCall {
    pub(super) index: usize,
    pub(super) name: Range<usize>,
    pub(super) arguments: Vec<Range<usize>>,
}

impl FilterRegistry {
    /// The caller enforces the callback's effect contract.
    pub(super) unsafe fn with_filter(
        &self,
        name: String,
        callback: *mut c_void,
    ) -> Result<Self, Failure> {
        if !identifier(&name) {
            return Err(Failure::new(
                "std.text.template.filter_invalid",
                "フィルター名には識別子を指定してください。",
            ));
        }
        if self.names.contains_key(&name) {
            return Err(Failure::new(
                "std.text.template.filter_duplicate",
                format!("フィルター `{name}` は登録済みです。"),
            ));
        }
        if callback.is_null()
            || unsafe { crate::reml_get_type_tag(callback) } != crate::REML_TAG_CLOSURE
        {
            return Err(Failure::new(
                "std.text.template.filter_invalid",
                format!("フィルター `{name}` の関数値が不正です。"),
            ));
        }
        let mut next = self.clone();
        next.names.insert(name, next.filters.len());
        unsafe { crate::inc_ref(callback) };
        next.filters.push(Filter {
            callback: OwnedValue(callback),
        });
        Ok(next)
    }

    pub(super) fn resolve(&self, name: &str, span: Range<usize>) -> Result<usize, Failure> {
        self.names.get(name).copied().ok_or_else(|| {
            let mut message = format!("フィルター `{name}` は登録されていません。");
            if !self.names.is_empty() {
                let available = self
                    .names
                    .keys()
                    .take(8)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("、");
                message.push_str(&format!(" 登録済みの候補: {available}。"));
            }
            Failure::at("std.text.template.unknown_filter", message, span)
        })
    }

    /// The input and argument values must remain live until the function returns.
    pub(super) unsafe fn apply(
        &self,
        call: &FilterCall,
        source: &str,
        value: *mut c_void,
        arguments: &[*mut c_void],
    ) -> Result<OwnedValue, Failure> {
        let name = &source[call.name.clone()];
        let filter = &self.filters[call.index];
        let list = OwnedValue(unsafe { crate::runtime_build_ptr_list_payload(arguments) });
        let result =
            unsafe { invoke_callback(filter.callback.as_ptr(), &mut [value, list.as_ptr()]) }
                .map_err(|reason| {
                    Failure::at(
                        "std.text.template.filter_panic",
                        format!("フィルター `{name}` が panic を起こしました。 {reason}"),
                        call.name.clone(),
                    )
                })?;
        if unsafe { crate::reml_is_ctor_tag(result.as_ptr(), crate::RESULT_TAG_OK) } {
            let next = unsafe { crate::reml_adt_payload(result.as_ptr()) };
            if !next.is_null() {
                unsafe { crate::inc_ref(next) };
                return Ok(OwnedValue(next));
            }
        }
        let detail = if unsafe { crate::reml_is_ctor_tag(result.as_ptr(), crate::RESULT_TAG_ERR) } {
            let error = unsafe { crate::reml_adt_payload(result.as_ptr()) };
            error_field(error, 1).and_then(|field| unsafe { string(field) })
        } else {
            None
        };
        Err(Failure::at(
            "std.text.template.filter_failed",
            format!(
                "フィルター `{name}` の適用に失敗しました。 {}",
                detail
                    .as_deref()
                    .unwrap_or("フィルターの戻り値が不正です。"),
            ),
            call.name.clone(),
        ))
    }
}
