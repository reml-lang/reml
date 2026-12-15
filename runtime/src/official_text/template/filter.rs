use super::super::{error_field, string};
use super::{invoke_callback, syntax::identifier, Failure, OwnedValue};
use crate::runtime::api::check_capability_for_launch;
use crate::stage::StageId;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::ops::Range;

#[derive(Clone, Debug, Default)]
pub(in crate::official_text) struct FilterRegistry {
    names: BTreeMap<String, usize>,
    filters: Vec<Filter>,
}

#[derive(Clone, Debug)]
struct Filter {
    callback: OwnedValue,
    capability: Option<FilterCapability>,
}

#[derive(Clone, Debug)]
pub(in crate::official_text) struct FilterCapability {
    pub(in crate::official_text) id: String,
    pub(in crate::official_text) stage: StageId,
}

impl FilterCapability {
    fn check(&self, launch: u64, name: &str, span: Option<Range<usize>>) -> Result<(), Failure> {
        check_capability_for_launch(launch, &self.id, self.stage, "native")
            .map(|_| ())
            .map_err(|failure| {
                let code = "official.text.template.filter_capability_missing";
                let message = format!(
                    "フィルター `{name}` に必要な権限 `{}` を確認できません。 ({})",
                    self.id,
                    failure.kind.diagnostic_code(),
                );
                match span {
                    Some(span) => Failure::at(code, message, span),
                    None => Failure::new(code, message),
                }
            })
    }
}

#[derive(Debug)]
pub(super) struct FilterCall {
    pub(super) index: usize,
    pub(super) name: Range<usize>,
    pub(super) arguments: Vec<Range<usize>>,
}

impl FilterRegistry {
    /// The caller enforces the callback's effect contract. A secure filter also
    /// needs the grant from the current launch, both here and at invocation.
    pub(in crate::official_text) unsafe fn with_filter(
        &self,
        name: String,
        callback: *mut c_void,
        capability: Option<FilterCapability>,
        launch: u64,
    ) -> Result<Self, Failure> {
        if !identifier(&name) {
            return Err(Failure::new(
                "official.text.template.filter_invalid",
                "フィルター名には識別子を指定してください。",
            ));
        }
        if self.names.contains_key(&name) {
            return Err(Failure::new(
                "official.text.template.filter_duplicate",
                format!("フィルター `{name}` は登録済みです。"),
            ));
        }
        if callback.is_null()
            || unsafe { crate::reml_get_type_tag(callback) } != crate::REML_TAG_CLOSURE
        {
            return Err(Failure::new(
                "official.text.template.filter_invalid",
                format!("フィルター `{name}` の関数値が不正です。"),
            ));
        }
        if let Some(required) = &capability {
            required.check(launch, &name, None)?;
        }
        let mut next = self.clone();
        next.names.insert(name, next.filters.len());
        unsafe { crate::inc_ref(callback) };
        next.filters.push(Filter {
            callback: OwnedValue(callback),
            capability,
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
            Failure::at("official.text.template.unknown_filter", message, span)
        })
    }

    pub(super) fn requires_capability(&self, call: &FilterCall) -> bool {
        self.filters[call.index].capability.is_some()
    }

    /// The input and argument values must remain live until the function returns.
    pub(super) unsafe fn apply(
        &self,
        call: &FilterCall,
        source: &str,
        value: *mut c_void,
        arguments: &[*mut c_void],
        launch: u64,
    ) -> Result<OwnedValue, Failure> {
        let name = &source[call.name.clone()];
        let filter = &self.filters[call.index];
        if let Some(required) = &filter.capability {
            required.check(launch, name, Some(call.name.clone()))?;
        }
        let list = OwnedValue(unsafe { crate::runtime_build_ptr_list_payload(arguments) });
        let result =
            unsafe { invoke_callback(filter.callback.as_ptr(), &mut [value, list.as_ptr()]) }
                .map_err(|reason| {
                    Failure::at(
                        "official.text.template.filter_panic",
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
            "official.text.template.filter_failed",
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
