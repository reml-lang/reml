//! 公式doctestの固定ソースを評価器へ渡し、ケースごとの試行を報告する。

use std::collections::HashSet;
use std::convert::Infallible;
use std::ffi::c_void;
use std::ptr::null_mut;

use reml_contracts::testing::value_runner::{
    valid_explicit_id, valid_name, AttemptOutcome, CaseExecution, CaseStatus, RunPolicy,
};

use super::case_reports::{
    call, case_attempt, case_report, case_result, counterexample_value, failure_code, list_items,
    read_policy, CaseRun, OwnedValue,
};
use super::{
    catch_unwind, failure_value, record_usize, string, AssertUnwindSafe, Failure, FailureCode,
    MAX_CASES, MAX_OUTPUT_BYTES,
};
use crate::P50DeadlineGate;

#[cfg(test)]
mod tests;

#[export_name = "reml_official_testing_doctest_run_cases_v1"]
pub extern "C" fn doctest_run_cases_v1(
    tests: *mut c_void,
    options: *mut c_void,
    policy: *mut c_void,
    evaluate: *mut c_void,
) -> *mut c_void {
    let seed = unsafe { record_usize(options, 0, 4) };
    let result = catch_unwind(AssertUnwindSafe(|| unsafe {
        run(tests, options, policy, evaluate, seed)
    }))
    .unwrap_or_else(|_| {
        Err(Failure::new(
            FailureCode::CallbackFailure,
            "doctest runner panicked",
        ))
    });
    unsafe { case_report(seed.unwrap_or(0), result) }
}

struct DocCase {
    value: *mut c_void,
    source: *mut c_void,
    id: String,
    name: String,
    skip: Option<String>,
}

impl DocCase {
    unsafe fn read(value: *mut c_void, prefix: &str) -> Result<Self, Failure> {
        let invalid = || Failure::new(FailureCode::InvalidInput, "doctest record is invalid");
        let path = crate::p50_record_field(value, 0, 4)
            .and_then(|field| unsafe { string(field) })
            .filter(|path| valid_name(path))
            .ok_or_else(invalid)?;
        let name = crate::p50_record_field(value, 1, 4)
            .and_then(|field| unsafe { string(field) })
            .filter(|name| valid_name(name))
            .ok_or_else(invalid)?;
        let line = unsafe { record_usize(value, 3, 4) }
            .filter(|line| *line > 0)
            .ok_or_else(invalid)?;
        let id = format!("{prefix}#doc:{path}:{line}");
        if !valid_explicit_id(&id) {
            return Err(Failure::new(
                FailureCode::InvalidInput,
                "doctest case ID is invalid",
            ));
        }
        let source = crate::p50_record_field(value, 2, 4).ok_or_else(invalid)?;
        let skip = unsafe { with_text(source, skip_reason) }.ok_or_else(invalid)??;
        Ok(Self {
            value,
            source,
            id,
            name,
            skip,
        })
    }

    unsafe fn evaluation_input(&self, source: &str) -> OwnedValue {
        let field = |index| {
            crate::p50_record_field(self.value, index, 4).expect("検証済みのdoctestレコード")
        };
        // 評価器に渡す文字列と、再試行・添付で使う固定ソースを別の所有値にする。
        OwnedValue(unsafe {
            crate::runtime_owned_record(vec![
                OwnedValue::retain(field(0)).into_raw(),
                crate::runtime_box_string(&self.name),
                crate::runtime_box_string(source),
                OwnedValue::retain(field(3)).into_raw(),
            ])
        })
    }
}

fn skip_reason(source: &str) -> Result<Option<String>, Failure> {
    let mut reason = None;
    for line in source.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if !line.starts_with("//") {
            break;
        }
        let Some(marker) = line.strip_prefix("// doctest:skip") else {
            continue;
        };
        if !marker.is_empty() && !marker.starts_with(char::is_whitespace) {
            continue;
        }
        let marker = marker.trim();
        if reason.is_some() || !valid_name(marker) {
            return Err(Failure::new(
                FailureCode::InvalidInput,
                "doctest skip requires exactly one nonempty reason",
            ));
        }
        reason = Some(marker.to_owned());
    }
    Ok(reason)
}

unsafe fn with_text<T>(value: *mut c_void, read: impl FnOnce(&str) -> T) -> Option<T> {
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_STRING {
        return None;
    }
    let raw = unsafe { crate::reml_unbox_string(value) };
    let length = usize::try_from(raw.length).ok()?;
    if length == 0 {
        return Some(read(""));
    }
    if raw.data.is_null() {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(raw.data, length) };
    std::str::from_utf8(bytes).ok().map(read)
}

struct Runner {
    evaluate: *mut c_void,
    deadline: *mut c_void,
    policy: RunPolicy,
    remaining: usize,
    output_remaining: usize,
    seed: usize,
}

unsafe fn run(
    tests: *mut c_void,
    options: *mut c_void,
    policy: *mut c_void,
    evaluate: *mut c_void,
    seed: Option<usize>,
) -> CaseRun {
    let invalid = || Failure::new(FailureCode::InvalidInput, "doctest options are invalid");
    let seed = seed.ok_or_else(invalid)?;
    let limit = unsafe { record_usize(options, 1, 4) }
        .filter(|limit| *limit <= MAX_CASES)
        .ok_or_else(invalid)?;
    let output_remaining = unsafe { record_usize(options, 2, 4) }
        .filter(|limit| (1..=MAX_OUTPUT_BYTES).contains(limit))
        .ok_or_else(invalid)?;
    let deadline = crate::p50_record_field(options, 3, 4).ok_or_else(invalid)?;
    if deadline.is_null() || matches!(crate::p50_deadline_gate(deadline), P50DeadlineGate::Invalid)
    {
        return Err(invalid());
    }
    if evaluate.is_null() {
        return Err(Failure::new(
            FailureCode::InvalidInput,
            "doctest evaluator is missing",
        ));
    }
    let (prefix, policy, policy_limit) =
        unsafe { read_policy(policy, "doctest case policy is invalid") }?;
    let mut items = unsafe { list_items(tests) }
        .ok_or_else(|| Failure::new(FailureCode::InvalidInput, "doctest list is invalid"))?;
    let cases = items
        .by_ref()
        .take(MAX_CASES)
        .map(|item| unsafe { DocCase::read(item, &prefix) })
        .collect::<Result<Vec<_>, _>>()?;
    if items.next().is_some() {
        return Err(Failure::new(
            FailureCode::InvalidLimit,
            "too many doctest cases",
        ));
    }
    let mut ids = HashSet::with_capacity(cases.len());
    for case in &cases {
        if !ids.insert(case.id.as_str()) {
            return Err(Failure::new(
                FailureCode::InvalidInput,
                format!("duplicate doctest case ID '{}'", case.id),
            ));
        }
    }
    let mut runner = Runner {
        evaluate,
        deadline,
        policy,
        remaining: limit.min(policy_limit),
        output_remaining,
        seed,
    };
    Ok((
        cases
            .iter()
            .map(|case| unsafe { runner.run_case(case) })
            .collect(),
        None,
    ))
}

struct FailedAttempt {
    failure: OwnedValue,
    evidence: OwnedValue,
}

impl Runner {
    unsafe fn run_case(&mut self, case: &DocCase) -> OwnedValue {
        let (status, reason, attempts) = if !self.policy.selects(&case.id) {
            (CaseStatus::Excluded, Some("selection"), Vec::new())
        } else if let Some(reason) = case.skip.as_deref() {
            (CaseStatus::Skipped, Some(reason), Vec::new())
        } else if !matches!(
            crate::p50_deadline_gate(self.deadline),
            P50DeadlineGate::Open
        ) {
            (CaseStatus::NotRun, Some("deadline"), Vec::new())
        } else if let Err(omission) = self.policy.admit(&case.id, &mut self.remaining) {
            (omission.status(), Some(omission.reason()), Vec::new())
        } else {
            let evaluate = self.evaluate;
            let deadline = self.deadline;
            let budget = &mut self.output_remaining;
            let source =
                unsafe { with_text(case.source, str::to_owned) }.expect("検証済みのdoctestソース");
            let execution = self
                .policy
                .try_case(|| {
                    if !matches!(crate::p50_deadline_gate(deadline), P50DeadlineGate::Open) {
                        return Ok::<_, Infallible>(None);
                    }
                    let input = unsafe { case.evaluation_input(&source) };
                    let evaluated = unsafe { evaluate_case(evaluate, input.0, deadline, budget) };
                    drop(input);
                    let outcome = match evaluated {
                        Ok(()) => AttemptOutcome::<_, Infallible>::Passed,
                        Err(failure) => AttemptOutcome::Failed(FailedAttempt {
                            failure,
                            evidence: unsafe { source_evidence(&source, budget) },
                        }),
                    };
                    Ok(Some(outcome))
                })
                .unwrap_or_else(|never| match never {});
            match execution {
                CaseExecution::Omitted(omission) => {
                    (omission.status(), Some(omission.reason()), Vec::new())
                }
                CaseExecution::Tried {
                    attempts,
                    retry_expired,
                } => {
                    let status = attempts.last().expect("実行済みのdoctest").status();
                    let attempts = attempts
                        .into_iter()
                        .enumerate()
                        .map(|(index, attempt)| unsafe {
                            match attempt {
                                AttemptOutcome::Passed => {
                                    case_attempt(index + 1, self.seed, None, null_mut())
                                }
                                AttemptOutcome::Failed(attempt) => case_attempt(
                                    index + 1,
                                    self.seed,
                                    Some(attempt.failure),
                                    attempt.evidence.into_raw(),
                                ),
                                AttemptOutcome::Skipped(never) => match never {},
                            }
                        })
                        .collect();
                    (status, retry_expired.then_some("deadline"), attempts)
                }
            }
        };
        unsafe { case_result(&case.id, &case.name, status, reason, attempts) }
    }
}

unsafe fn evaluate_case(
    evaluate: *mut c_void,
    input: *mut c_void,
    deadline: *mut c_void,
    budget: &mut usize,
) -> Result<(), OwnedValue> {
    let failure = |code, message| OwnedValue(unsafe { failure_value(Failure::new(code, message)) });
    let malformed = || {
        failure(
            FailureCode::CallbackFailure,
            "doctest evaluator returned an invalid result",
        )
    };
    let result = unsafe { call(evaluate, input) }
        .ok_or_else(|| failure(FailureCode::CallbackFailure, "doctest evaluator panicked"))?;
    if unsafe { crate::reml_is_ctor_tag(result.0, crate::RESULT_TAG_OK) } {
        let output = unsafe { crate::reml_adt_payload(result.0) };
        let bytes = unsafe { with_text(output, str::len) }.ok_or_else(malformed)?;
        if !matches!(crate::p50_deadline_gate(deadline), P50DeadlineGate::Open) {
            return Err(failure(
                FailureCode::DeadlineExceeded,
                "doctest evaluation exceeded its deadline",
            ));
        }
        let Some(remaining) = budget.checked_sub(bytes) else {
            return Err(failure(
                FailureCode::OutputLimit,
                "doctest output limit exceeded",
            ));
        };
        *budget = remaining;
        return Ok(());
    }
    if unsafe { crate::reml_is_ctor_tag(result.0, crate::RESULT_TAG_ERR) } {
        let payload = unsafe { crate::reml_adt_payload(result.0) };
        if failure_code(payload).is_some() {
            return Err(unsafe { OwnedValue::retain(payload) });
        }
    }
    Err(malformed())
}

unsafe fn source_evidence(source: &str, budget: &mut usize) -> OwnedValue {
    let (original, error) = if let Some(remaining) = budget.checked_sub(source.len()) {
        *budget = remaining;
        (Some(source), None)
    } else {
        (None, Some(FailureCode::OutputLimit.as_str()))
    };
    OwnedValue(unsafe { counterexample_value(original, None, 0, error) })
}
