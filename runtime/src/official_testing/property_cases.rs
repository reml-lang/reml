//! 公式プロパティテストのケース選択、試行、反例の記録。

use std::collections::VecDeque;
use std::convert::Infallible;
use std::ffi::c_void;
use std::ptr::null_mut;

use reml_contracts::testing::value_runner::{AttemptOutcome, CaseExecution, CaseStatus};

use super::case_reports::{
    call, case_attempt, case_report, case_result, counterexample_value, failure_code, list_items,
    read_policy, CaseRun, OwnedValue,
};
use super::{
    catch_unwind, failure_value, named, owner, owner_ref, pull_generator_value, record_usize,
    render_snapshot, track, AssertUnwindSafe, Failure, FailureCode, RawValue, TestingOwner,
    MAX_CASES, MAX_OUTPUT_BYTES, MAX_SHRINKS, MAX_SIZE,
};

#[cfg(test)]
mod tests;

#[export_name = "reml_official_testing_property_with_shrink_v1"]
pub extern "C" fn property_with_shrink_v1(
    name: *mut c_void,
    generator: *mut c_void,
    check: *mut c_void,
    shrink: *mut c_void,
) -> *mut c_void {
    let generator = OwnedValue(generator);
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let name = named(name)?;
            if generator.0.is_null() || check.is_null() || shrink.is_null() {
                return None;
            }
            let check = OwnedValue::retain(check);
            let shrink = OwnedValue::retain(shrink);
            Some(owner(TestingOwner::Property {
                name,
                generator: RawValue(generator.into_raw()),
                check: RawValue(check.into_raw()),
                shrink: Some(RawValue(shrink.into_raw())),
            }))
        }))
        .ok()
        .flatten()
        .unwrap_or(null_mut()),
    )
}

#[export_name = "reml_official_testing_property_run_cases_v1"]
pub extern "C" fn property_run_cases_v1(
    test: *mut c_void,
    options: *mut c_void,
    policy: *mut c_void,
) -> *mut c_void {
    let seed = unsafe { record_usize(options, 0, 4) }.unwrap_or(0);
    let result = catch_unwind(AssertUnwindSafe(|| unsafe {
        run(test, options, policy, seed)
    }))
    .unwrap_or_else(|_| {
        Err(Failure::new(
            FailureCode::CallbackFailure,
            "property run panicked",
        ))
    });
    unsafe { case_report(seed, result) }
}

unsafe fn run(
    test: *mut c_void,
    options: *mut c_void,
    policy: *mut c_void,
    seed: usize,
) -> CaseRun {
    let cases = unsafe { record_usize(options, 1, 4) }.unwrap_or(0);
    let max_shrinks = unsafe { record_usize(options, 2, 4) }.unwrap_or(MAX_SHRINKS + 1);
    let size_limit = unsafe { record_usize(options, 3, 4) }.unwrap_or(0);
    if unsafe { record_usize(options, 0, 4) }.is_none()
        || !(1..=MAX_CASES).contains(&cases)
        || max_shrinks > MAX_SHRINKS
        || !(1..=MAX_SIZE).contains(&size_limit)
    {
        return Err(Failure::new(
            FailureCode::InvalidLimit,
            "property options are invalid",
        ));
    }
    let Some(TestingOwner::Property {
        name,
        generator,
        check,
        shrink,
    }) = (unsafe { owner_ref(test) })
    else {
        return Err(Failure::new(
            FailureCode::InvalidInput,
            "property owner is invalid",
        ));
    };
    if max_shrinks > 0 && shrink.is_none() {
        return Err(Failure::new(
            FailureCode::InvalidInput,
            "property shrink callback is missing",
        ));
    }
    let (prefix, policy, mut remaining) =
        unsafe { read_policy(policy, "property case policy is invalid") }?;
    let mut results = Vec::with_capacity(cases);
    let mut next_index = 0;
    let mut stop_reason = None;
    let mut error = None;
    let mut evidence = EvidenceBudget {
        per_value: size_limit,
        remaining: MAX_OUTPUT_BYTES,
    };

    for index in 0..cases {
        let id = format!("{prefix}#case-{index}");
        let admission = policy.admit(&id, &mut remaining);
        let (status, reason, attempts) = if let Err(omission) = admission {
            (omission.status(), Some(omission.reason()), Vec::new())
        } else if let Some(reason) = stop_reason {
            (CaseStatus::NotRun, Some(reason), Vec::new())
        } else if let Some(input) = unsafe { pull_at(generator.0, &mut next_index, index) } {
            let execution = policy
                .try_case(|| {
                    let attempt = unsafe { check_input(check.0, input.0) }
                        .map_or_else(AttemptOutcome::Failed, |()| {
                            AttemptOutcome::<_, Infallible>::Passed
                        });
                    Ok::<_, Infallible>(Some(attempt))
                })
                .unwrap_or_else(|never| match never {});
            let CaseExecution::Tried { attempts, .. } = execution else {
                unreachable!("case callback always starts an attempt")
            };
            let status = attempts.last().expect("a case has an attempt").status();
            let terminal_failure = status == CaseStatus::Failed;
            if terminal_failure {
                stop_reason = Some("earlier_case_failed");
            }
            let total = attempts.len();
            let attempts = attempts
                .into_iter()
                .enumerate()
                .map(|(attempt, outcome)| unsafe {
                    let failure = match outcome {
                        AttemptOutcome::Passed => None,
                        AttemptOutcome::Failed(failure) => Some(failure),
                        AttemptOutcome::Skipped(never) => match never {},
                    };
                    let counterexample = failure.as_ref().map_or(null_mut(), |failure| {
                        let shrink_limit = if attempt + 1 == total { max_shrinks } else { 0 };
                        counterexample(
                            &input,
                            check.0,
                            *shrink,
                            failure.0,
                            &mut evidence,
                            shrink_limit,
                        )
                    });
                    case_attempt(attempt + 1, seed, failure, counterexample)
                })
                .collect();
            (status, None, attempts)
        } else {
            let reason = "generator_exhausted";
            stop_reason = Some(reason);
            error = Some(Failure::new(
                FailureCode::GeneratorExhausted,
                "generator ended before a selected case",
            ));
            (CaseStatus::NotRun, Some(reason), Vec::new())
        };
        results.push(unsafe { case_result(&id, name, status, reason, attempts) });
    }
    Ok((results, error))
}

unsafe fn pull_at(generator: *mut c_void, next: &mut usize, index: usize) -> Option<OwnedValue> {
    while *next < index {
        drop(OwnedValue(unsafe { pull_generator_value(generator) }?));
        *next += 1;
    }
    let value = OwnedValue(unsafe { pull_generator_value(generator) }?);
    *next += 1;
    Some(value)
}

unsafe fn check_input(check: *mut c_void, input: *mut c_void) -> Result<(), OwnedValue> {
    let failure = |message| {
        OwnedValue(unsafe { failure_value(Failure::new(FailureCode::CallbackFailure, message)) })
    };
    let result =
        unsafe { call(check, input) }.ok_or_else(|| failure("property callback panicked"))?;
    if unsafe { crate::reml_is_ctor_tag(result.0, crate::RESULT_TAG_OK) } {
        return Ok(());
    }
    if unsafe { crate::reml_is_ctor_tag(result.0, crate::RESULT_TAG_ERR) } {
        let payload = unsafe { crate::reml_adt_payload(result.0) };
        if failure_code(payload).is_some() {
            return Err(unsafe { OwnedValue::retain(payload) });
        }
    }
    Err(failure("property callback returned an invalid result"))
}

unsafe fn counterexample(
    original: &OwnedValue,
    check: *mut c_void,
    shrink: Option<RawValue>,
    failure: *mut c_void,
    budget: &mut EvidenceBudget,
    shrink_limit: usize,
) -> *mut c_void {
    let (best, attempts, shrink_error) =
        shrink
            .filter(|_| shrink_limit > 0)
            .map_or((None, 0, None), |shrink| unsafe {
                shrink_input(
                    original.0,
                    shrink.0,
                    check,
                    failure_code(failure).as_deref(),
                    shrink_limit,
                )
            });
    let mut evidence_error = None;
    let original = unsafe { budget.render(original.0, &mut evidence_error) };
    let shrunk = best.and_then(|value| unsafe { budget.render(value.0, &mut evidence_error) });
    let error = evidence_error.or(shrink_error).map(FailureCode::as_str);
    unsafe { counterexample_value(original.as_deref(), shrunk.as_deref(), attempts, error) }
}

struct EvidenceBudget {
    per_value: usize,
    remaining: usize,
}

impl EvidenceBudget {
    unsafe fn render(
        &mut self,
        value: *mut c_void,
        error: &mut Option<FailureCode>,
    ) -> Option<String> {
        match unsafe { render_snapshot(value, self.per_value.min(self.remaining)) } {
            Ok(text) => {
                self.remaining -= text.len();
                Some(text)
            }
            Err(failure) => {
                error.get_or_insert(failure.code);
                None
            }
        }
    }
}

unsafe fn shrink_input(
    original: *mut c_void,
    shrink: *mut c_void,
    check: *mut c_void,
    expected_code: Option<&str>,
    limit: usize,
) -> (Option<OwnedValue>, usize, Option<FailureCode>) {
    let mut best = None;
    let mut queue = VecDeque::new();
    let mut pending = Some(original);
    let mut tried = 0;
    while tried < limit {
        let capacity = limit - tried - queue.len();
        if let Some(parent) = pending.take().filter(|_| capacity > 0) {
            let Some(candidates) = (unsafe { call(shrink, parent) }) else {
                return (best, tried, Some(FailureCode::CallbackFailure));
            };
            let Some(items) = (unsafe { list_items(candidates.0) }) else {
                return (best, tried, Some(FailureCode::CallbackFailure));
            };
            queue.extend(
                items
                    .take(capacity)
                    .map(|item| unsafe { OwnedValue::retain(item) }),
            );
        }
        let Some(candidate) = queue.pop_front() else {
            break;
        };
        tried += 1;
        if let Err(failure) = unsafe { check_input(check, candidate.0) } {
            if failure_code(failure.0).as_deref() == expected_code {
                pending = Some(candidate.0);
                best = Some(candidate);
            }
        }
    }
    (best, tried, None)
}
