use super::*;
use crate::official_testing::{case_reports::box_count, result_value, value_release_v1};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

static CALLS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" {
    fn reml_closure_new(environment: *mut c_void, code: *mut c_void) -> *mut c_void;
}

fn record(value: *mut c_void, index: usize, fields: usize) -> *mut c_void {
    crate::p50_record_field(value, index, fields).expect("レコードフィールド")
}

unsafe fn text(value: *mut c_void, index: usize, fields: usize) -> Option<String> {
    unsafe { string(record(value, index, fields)) }
}

unsafe fn items(value: *mut c_void, index: usize, fields: usize) -> Vec<*mut c_void> {
    unsafe { crate::runtime_collect_ptr_list(record(value, index, fields)) }
}

unsafe fn sample(line: usize, source: &str) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::runtime_box_string("doc.md"),
            crate::runtime_box_string("同じ表示名"),
            crate::runtime_box_string(source),
            box_count(line),
        ])
    }
}

unsafe fn options(deadline: Duration, output_limit: usize) -> OwnedValue {
    OwnedValue(unsafe {
        crate::runtime_owned_record(vec![
            box_count(73),
            box_count(8),
            box_count(output_limit),
            crate::p50_deadline_owner(deadline),
        ])
    })
}

unsafe fn policy(limit: usize, retries: usize) -> OwnedValue {
    OwnedValue(unsafe {
        crate::runtime_owned_record(vec![
            crate::runtime_box_string("project"),
            null_mut(),
            box_count(limit),
            box_count(retries),
        ])
    })
}

unsafe extern "C" fn fail_then_pass(_: *mut c_void, _: i64, args: *mut *mut c_void) -> *mut c_void {
    let input = unsafe { *args };
    let source = unsafe { text(input, 2, 4) };
    if source.as_deref() == Some("assertion") && CALLS.fetch_add(1, Ordering::SeqCst) == 0 {
        return unsafe {
            result_value(Err(Failure::new(
                FailureCode::CallbackFailure,
                "初回の診断",
            )))
        };
    }
    unsafe { result_value(Ok(crate::runtime_box_string("✓"))) }
}

#[test]
fn skip_and_case_limit_do_not_start_attempts_and_retry_keeps_snapshot() {
    CALLS.store(0, Ordering::SeqCst);
    unsafe {
        let evaluator = OwnedValue(reml_closure_new(null_mut(), fail_then_pass as *mut c_void));
        let tests = OwnedValue(crate::runtime_owned_list(vec![
            sample(3, "// doctest:skip 外部依存を保留\nsyntax error"),
            sample(8, "assertion"),
            sample(13, "not started"),
        ]));
        let options = options(Duration::from_secs(10), 64);
        let policy = policy(1, 1);
        let report = doctest_run_cases_v1(tests.0, options.0, policy.0, evaluator.0);
        drop(tests);
        let cases = items(report, 1, 3);
        assert_eq!(cases.len(), 3);
        assert_eq!(
            text(cases[0], 0, 5).as_deref(),
            Some("project#doc:doc.md:3")
        );
        assert!(crate::reml_is_ctor_tag(
            record(cases[0], 2, 5),
            CaseStatus::Skipped as i32
        ));
        assert_eq!(text(cases[0], 3, 5).as_deref(), Some("外部依存を保留"));
        assert!(items(cases[0], 4, 5).is_empty());
        assert!(crate::reml_is_ctor_tag(
            record(cases[1], 2, 5),
            CaseStatus::Passed as i32
        ));
        let attempts = items(cases[1], 4, 5);
        assert_eq!(attempts.len(), 2);
        assert_eq!(
            text(record(attempts[0], 3, 5), 1, 3).as_deref(),
            Some("初回の診断")
        );
        assert_eq!(
            text(record(attempts[0], 4, 5), 0, 4).as_deref(),
            Some("assertion")
        );
        assert!(record(attempts[1], 3, 5).is_null());
        assert!(crate::reml_is_ctor_tag(
            record(cases[2], 2, 5),
            CaseStatus::NotRun as i32
        ));
        assert_eq!(text(cases[2], 3, 5).as_deref(), Some("case_limit"));
        assert!(items(cases[2], 4, 5).is_empty());
        assert_eq!(CALLS.load(Ordering::SeqCst), 2);
        assert!(value_release_v1(report));
    }
}

#[test]
fn deadline_and_utf8_budget_have_distinct_results() {
    unsafe {
        let evaluator = OwnedValue(reml_closure_new(null_mut(), fail_then_pass as *mut c_void));
        let tests = OwnedValue(crate::runtime_owned_list(vec![sample(1, "frozen source")]));
        let policy = policy(1, 0);
        let expired = options(Duration::ZERO, 64);
        let report = doctest_run_cases_v1(tests.0, expired.0, policy.0, evaluator.0);
        let case = items(report, 1, 3)[0];
        assert!(crate::reml_is_ctor_tag(
            record(case, 2, 5),
            CaseStatus::NotRun as i32
        ));
        assert_eq!(text(case, 3, 5).as_deref(), Some("deadline"));
        assert!(items(case, 4, 5).is_empty());
        assert!(value_release_v1(report));

        let tiny = options(Duration::from_secs(10), 2);
        let report = doctest_run_cases_v1(tests.0, tiny.0, policy.0, evaluator.0);
        let case = items(report, 1, 3)[0];
        assert!(crate::reml_is_ctor_tag(
            record(case, 2, 5),
            CaseStatus::Failed as i32
        ));
        let attempt = items(case, 4, 5)[0];
        assert_eq!(
            failure_code(record(attempt, 3, 5)).as_deref(),
            Some("official.testing.output_limit")
        );
        let evidence = record(attempt, 4, 5);
        assert!(record(evidence, 0, 4).is_null());
        assert_eq!(
            text(evidence, 3, 4).as_deref(),
            Some("official.testing.output_limit")
        );
        assert!(value_release_v1(report));
    }
}

#[test]
fn malformed_skip_is_rejected_before_running_the_cases() {
    assert!(skip_reason("// doctest:skip").is_err());
    assert!(skip_reason("// doctest:skip first\n// doctest:skip second").is_err());
    assert_eq!(skip_reason("// doctest:skipped").unwrap(), None);
    assert_eq!(
        skip_reason("let value = 1\n// doctest:skip late").unwrap(),
        None
    );
}
