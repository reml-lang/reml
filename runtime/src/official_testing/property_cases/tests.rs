use super::*;
use crate::official_testing::{case_reports::box_count, string};
use std::sync::atomic::{AtomicUsize, Ordering};

static RETRY_CALLS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" {
    fn reml_closure_new(environment: *mut c_void, code: *mut c_void) -> *mut c_void;
}

unsafe extern "C" fn fail_then_pass(_: *mut c_void, _: i64, args: *mut *mut c_void) -> *mut c_void {
    let input = unsafe { crate::reml_unbox_i64(*args) };
    if input == 18 && RETRY_CALLS.fetch_add(1, Ordering::SeqCst) != 0 {
        return unsafe { crate::reml_adt_new(crate::RESULT_TAG_OK, null_mut()) };
    }
    unsafe {
        super::super::result_value(Err(Failure::new(
            FailureCode::CallbackFailure,
            "fixed first failure",
        )))
    }
}

unsafe extern "C" fn empty_shrink(_: *mut c_void, _: i64, _: *mut *mut c_void) -> *mut c_void {
    null_mut()
}

fn field(value: *mut c_void, index: usize, length: usize) -> *mut c_void {
    crate::p50_record_field(value, index, length).expect("record field")
}

#[test]
fn selection_and_retry_preserve_the_failed_attempt_after_success() {
    RETRY_CALLS.store(0, Ordering::SeqCst);
    unsafe {
        let values = [11, 18, 29];
        let generator = super::super::generator_fixture_v1(values.as_ptr(), values.len());
        let name = OwnedValue(crate::runtime_box_string("duplicate display name"));
        let check = OwnedValue(reml_closure_new(null_mut(), fail_then_pass as *mut c_void));
        let shrink = OwnedValue(reml_closure_new(null_mut(), empty_shrink as *mut c_void));
        let property = property_with_shrink_v1(name.0, generator, check.0, shrink.0);
        let options = OwnedValue(super::super::property_options_fixture_v1(73, 3, 0, 64));
        let policy = OwnedValue(crate::runtime_owned_record(vec![
            crate::runtime_box_string("project::property"),
            crate::runtime_owned_list(vec![crate::runtime_box_string("project::property#case-1")]),
            box_count(3),
            box_count(1),
        ]));
        let report = property_run_cases_v1(property, options.0, policy.0);
        assert!(super::super::value_release_v1(property));
        let cases = crate::runtime_collect_ptr_list(field(report, 1, 3));
        assert_eq!(cases.len(), 3);
        assert!(field(report, 2, 3).is_null());
        for excluded in [cases[0], cases[2]] {
            assert!(crate::reml_is_ctor_tag(
                field(excluded, 2, 5),
                CaseStatus::Excluded as i32
            ));
            assert!(crate::runtime_collect_ptr_list(field(excluded, 4, 5)).is_empty());
        }
        assert!(crate::reml_is_ctor_tag(
            field(cases[1], 2, 5),
            CaseStatus::Passed as i32
        ));
        let attempts = crate::runtime_collect_ptr_list(field(cases[1], 4, 5));
        assert_eq!(attempts.len(), 2);
        assert!(crate::reml_is_ctor_tag(
            field(attempts[0], 1, 5),
            CaseStatus::Failed as i32
        ));
        let failure = field(attempts[0], 3, 5);
        assert_eq!(
            string(field(failure, 1, 3)).as_deref(),
            Some("fixed first failure")
        );
        let evidence = field(attempts[0], 4, 5);
        assert_eq!(string(field(evidence, 0, 4)).as_deref(), Some("18"));
        assert!(field(attempts[1], 3, 5).is_null());
        assert_eq!(RETRY_CALLS.load(Ordering::SeqCst), 2);
        assert!(super::super::value_release_v1(report));
    }
}

#[test]
fn counterexample_serialization_counts_utf8_and_escaping() {
    unsafe {
        let input = OwnedValue(crate::runtime_box_string("é\n"));
        let mut budget = EvidenceBudget {
            per_value: 5,
            remaining: 12,
        };
        let mut error = None;
        assert_eq!(budget.render(input.0, &mut error), None);
        assert!(matches!(error, Some(FailureCode::OutputLimit)));
        assert_eq!(budget.remaining, 12);
        budget.per_value = 6;
        assert_eq!(
            budget.render(input.0, &mut None).as_deref(),
            Some("\"é\\n\"")
        );
        assert_eq!(budget.remaining, 6);
    }
}
