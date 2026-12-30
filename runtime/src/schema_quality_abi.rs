//! Quality rule validation, callback result ownership, and report aggregation.
use super::data_value_abi::runtime_data_error_value;
use super::{
    dec_ref, inc_ref, net_string_from_value, reml_adt_new, reml_adt_payload, reml_box_i64,
    reml_get_type_tag, reml_is_ctor_tag, reml_record_from, reml_result_err_payload,
    reml_result_ok_payload, runtime_collect_ptr_list, runtime_iter_values_from_input,
    runtime_owned_list, runtime_owned_record, RemlAdt, RemlRecord, REML_TAG_ADT, REML_TAG_ARRAY,
    REML_TAG_CLOSURE, REML_TAG_LIST, REML_TAG_RECORD, RESULT_TAG_ERR, RESULT_TAG_OK,
};
use std::ffi::c_void;

unsafe fn runtime_quality_report_failure(
    data: *mut c_void,
    findings: Vec<*mut c_void>,
    outcome: *mut c_void,
) -> *mut c_void {
    if !outcome.is_null() {
        unsafe { dec_ref(outcome) };
    }
    for finding in findings {
        if !finding.is_null() {
            unsafe { dec_ref(finding) };
        }
    }
    unsafe { dec_ref(data) };
    std::ptr::null_mut()
}

struct DecodedQualityRule {
    name: *mut c_void,
    validator: *mut c_void,
    severity: *mut c_void,
    severity_tag: i32,
}

#[derive(Default)]
struct QualityReportState {
    checked: i64,
    violations: i64,
    severity_max: i32,
    findings: Vec<*mut c_void>,
}

unsafe fn quality_rule_record(rule: *mut c_void) -> Option<*const RemlRecord> {
    if rule.is_null() || unsafe { reml_get_type_tag(rule) } != REML_TAG_RECORD {
        return None;
    }
    let record = unsafe { &*(rule as *const RemlRecord) };
    if record.field_count != 4 || record.values.is_null() {
        return None;
    }
    Some(record as *const RemlRecord)
}

unsafe fn decode_quality_rule(rule: *mut c_void) -> Option<DecodedQualityRule> {
    let pointer = (unsafe { quality_rule_record(rule) })?;
    let record = unsafe { &*pointer };
    let name = unsafe { *record.values };
    let description = unsafe { *record.values.add(1) };
    let validator = unsafe { *record.values.add(2) };
    let severity = unsafe { *record.values.add(3) };
    if unsafe { net_string_from_value(name) }.is_none()
        || unsafe { net_string_from_value(description) }.is_none()
        || validator.is_null()
        || unsafe { reml_get_type_tag(validator) } != REML_TAG_CLOSURE
        || severity.is_null()
        || unsafe { reml_get_type_tag(severity) } != REML_TAG_ADT
    {
        return None;
    }
    let severity_tag = unsafe { (*(severity as *const RemlAdt)).tag };
    if !(0..=3).contains(&severity_tag) {
        return None;
    }
    Some(DecodedQualityRule {
        name,
        validator,
        severity,
        severity_tag,
    })
}

unsafe fn quality_violation(outcome: *mut c_void) -> Option<*mut c_void> {
    let violation = unsafe { reml_adt_payload(outcome) };
    if violation.is_null() || unsafe { reml_get_type_tag(violation) } != REML_TAG_RECORD {
        return None;
    }
    let record = unsafe { &*(violation as *const RemlRecord) };
    if record.field_count != 1 || record.values.is_null() {
        return None;
    }
    if unsafe { *record.values }.is_null() {
        return None;
    }
    Some(violation)
}

unsafe fn evaluate_quality_rule(
    item: *mut c_void,
    rule: &DecodedQualityRule,
    report: &mut QualityReportState,
) -> Result<(), *mut c_void> {
    report.checked += 1;
    let mut args = [item];
    let outcome = unsafe { crate::callback::call(rule.validator, &mut args) };
    if outcome.is_null() || unsafe { reml_get_type_tag(outcome) } != REML_TAG_ADT {
        return Err(outcome);
    }
    if unsafe { reml_is_ctor_tag(outcome, RESULT_TAG_OK) } {
        unsafe { dec_ref(outcome) };
        return Ok(());
    }
    if !unsafe { reml_is_ctor_tag(outcome, RESULT_TAG_ERR) } {
        return Err(outcome);
    }
    let Some(violation) = (unsafe { quality_violation(outcome) }) else {
        return Err(outcome);
    };
    // Retain the borrowed fields so the diagnostic graph survives releasing the outcome.
    let mut fields = [rule.name, rule.severity, violation];
    let finding = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    report.findings.push(finding);
    report.violations += 1;
    report.severity_max = report.severity_max.max(rule.severity_tag);
    unsafe { dec_ref(outcome) };
    Ok(())
}

unsafe fn box_quality_report(report: QualityReportState) -> *mut c_void {
    let findings = unsafe { runtime_owned_list(report.findings) };
    unsafe {
        runtime_owned_record(vec![
            reml_box_i64(report.checked),
            reml_box_i64(report.violations),
            reml_adt_new(report.severity_max, std::ptr::null_mut()),
            findings,
        ])
    }
}

/// Canonical type-erased generic ABI for `validate_data_quality<T>`.
///
/// Consumes the owned `data` exactly once and validates the public `DataQualityRule` layout
/// `[name, description, validator, severity]` before calling each validator once per item,
/// in data order and then rule order. Validator errors are collected in an opaque
/// `QualityReport` that preserves the full `QualityViolation` values.
#[export_name = "reml_std_encode_schema_validate_data_quality_v1"]
pub extern "C" fn reml_std_encode_schema_validate_data_quality_v1(
    data: *mut c_void,
    rules: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        let Some(items) = (unsafe { runtime_iter_values_from_input(data) }) else {
            unsafe { dec_ref(data) };
            return std::ptr::null_mut();
        };
        if !rules.is_null()
            && !matches!(
                unsafe { reml_get_type_tag(rules) },
                REML_TAG_LIST | REML_TAG_ARRAY
            )
        {
            unsafe { dec_ref(data) };
            return std::ptr::null_mut();
        }
        let rule_values = unsafe { runtime_collect_ptr_list(rules) };
        let mut decoded_rules = Vec::with_capacity(rule_values.len());
        for rule in rule_values {
            let Some(rule) = (unsafe { decode_quality_rule(rule) }) else {
                return unsafe {
                    runtime_quality_report_failure(data, Vec::new(), std::ptr::null_mut())
                };
            };
            decoded_rules.push(rule);
        }
        let mut report = QualityReportState::default();
        for item in items {
            for rule in &decoded_rules {
                if let Err(outcome) = unsafe { evaluate_quality_rule(item, rule, &mut report) } {
                    return unsafe {
                        runtime_quality_report_failure(data, report.findings, outcome)
                    };
                }
            }
        }
        unsafe { dec_ref(data) };
        unsafe { box_quality_report(report) }
    })
}

unsafe fn auto_fix_validator(rule: *mut c_void) -> Option<*mut c_void> {
    let pointer = (unsafe { quality_rule_record(rule) })?;
    let record = unsafe { &*pointer };
    let validator = unsafe { *record.values.add(2) };
    if validator.is_null() || unsafe { reml_get_type_tag(validator) } != REML_TAG_CLOSURE {
        return None;
    }
    Some(validator)
}

unsafe fn evaluate_auto_fix(data: *mut c_void, validator: *mut c_void) -> Result<(), *mut c_void> {
    let mut args = [data];
    let outcome = unsafe { crate::callback::call(validator, &mut args) };
    if outcome.is_null() || unsafe { reml_get_type_tag(outcome) } != REML_TAG_ADT {
        if !outcome.is_null() {
            unsafe { dec_ref(outcome) };
        }
        return Err(std::ptr::null_mut());
    }
    if unsafe { reml_is_ctor_tag(outcome, RESULT_TAG_ERR) } {
        let error = runtime_data_error_value(unsafe { reml_adt_payload(outcome) });
        unsafe { dec_ref(outcome) };
        return Err(unsafe { reml_result_err_payload(error) });
    }
    if !unsafe { reml_is_ctor_tag(outcome, RESULT_TAG_OK) } {
        unsafe { dec_ref(outcome) };
        return Err(std::ptr::null_mut());
    }
    unsafe { dec_ref(outcome) };
    Ok(())
}

#[export_name = "reml_std_encode_schema_auto_fix_quality_issues_v1"]
pub extern "C" fn reml_std_encode_schema_auto_fix_quality_issues_v1(
    data: *mut c_void,
    rules: *mut c_void,
) -> *mut c_void {
    crate::callback::propagating(|| {
        if data.is_null()
            || (!rules.is_null()
                && !matches!(
                    unsafe { reml_get_type_tag(rules) },
                    REML_TAG_LIST | REML_TAG_ARRAY
                ))
        {
            return std::ptr::null_mut();
        }
        for rule in unsafe { runtime_collect_ptr_list(rules) } {
            let Some(validator) = (unsafe { auto_fix_validator(rule) }) else {
                return std::ptr::null_mut();
            };
            if let Err(result) = unsafe { evaluate_auto_fix(data, validator) } {
                return result;
            }
        }
        unsafe { inc_ref(data) };
        unsafe { reml_result_ok_payload(data) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{reml_foreign_owner_new, runtime_box_iter_values_owned, runtime_box_string};
    use std::sync::Mutex;

    unsafe extern "C" {
        fn reml_closure_new(env: *mut c_void, code: *mut c_void) -> *mut c_void;
    }

    static RELEASE_ORDER: Mutex<Vec<u8>> = Mutex::new(Vec::new());

    unsafe extern "C" fn release_marker(payload: *mut c_void) {
        let marker = unsafe { Box::from_raw(payload.cast::<u8>()) };
        RELEASE_ORDER.lock().unwrap().push(*marker);
    }

    fn marker(id: u8) -> *mut c_void {
        unsafe {
            reml_foreign_owner_new(
                Box::into_raw(Box::new(id)).cast(),
                release_marker as *mut c_void,
            )
        }
    }

    unsafe extern "C" fn accept(_: *mut c_void, _: i64, _: *mut *mut c_void) -> *mut c_void {
        unsafe { reml_result_ok_payload(std::ptr::null_mut()) }
    }

    unsafe extern "C" fn finding(_: *mut c_void, _: i64, _: *mut *mut c_void) -> *mut c_void {
        let violation = unsafe { runtime_owned_record(vec![marker(2)]) };
        unsafe { reml_result_err_payload(violation) }
    }

    unsafe extern "C" fn invalid(_: *mut c_void, _: i64, _: *mut *mut c_void) -> *mut c_void {
        marker(1)
    }

    fn rule(
        callback: unsafe extern "C" fn(*mut c_void, i64, *mut *mut c_void) -> *mut c_void,
    ) -> *mut c_void {
        unsafe {
            runtime_owned_record(vec![
                runtime_box_string("rule"),
                runtime_box_string("description"),
                reml_closure_new(std::ptr::null_mut(), callback as *mut c_void),
                reml_adt_new(1, std::ptr::null_mut()),
            ])
        }
    }

    #[test]
    fn quality_releases_outcome_prior_findings_and_data_in_order_on_callback_failure() {
        RELEASE_ORDER.lock().unwrap().clear();
        let data = runtime_box_iter_values_owned(vec![marker(3)]);
        let rules = unsafe { runtime_owned_list(vec![rule(finding), rule(invalid)]) };
        let result = reml_std_encode_schema_validate_data_quality_v1(data, rules);
        assert!(result.is_null());
        assert_eq!(*RELEASE_ORDER.lock().unwrap(), [1, 2, 3]);
        unsafe { dec_ref(rules) };
    }

    #[test]
    fn quality_auto_fix_checks_only_the_validator_and_returns_borrowed_data() {
        let data = unsafe { reml_box_i64(7) };
        let weak_rule = unsafe {
            runtime_owned_record(vec![
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                reml_closure_new(std::ptr::null_mut(), accept as *mut c_void),
                std::ptr::null_mut(),
            ])
        };
        let rules = unsafe { runtime_owned_list(vec![weak_rule]) };
        let result = reml_std_encode_schema_auto_fix_quality_issues_v1(data, rules);
        assert!(unsafe { reml_is_ctor_tag(result, RESULT_TAG_OK) });
        assert_eq!(unsafe { reml_adt_payload(result) }, data);
        unsafe { dec_ref(result) };
        assert_eq!(unsafe { crate::reml_unbox_i64(data) }, 7);
        unsafe {
            dec_ref(data);
            dec_ref(rules);
        }
    }
}
