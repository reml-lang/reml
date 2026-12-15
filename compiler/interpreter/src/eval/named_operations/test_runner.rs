//! 標準の値ランナーと TestReport の表示。
use super::super::*;
use super::test_execution::testing_diagnostic;
use reml_contracts::testing::value_runner::{
    case_seed, generated_case_id, report_output_limit_extensions, valid_explicit_id, valid_name,
    AttemptOutcome, CaseExecution, CaseStatus, ReportAttempt, ReportCase, ReportFailure, RunPolicy,
    ValueReport, MAX_CASES, MAX_OUTPUT_BYTES, REPORT_OUTPUT_LIMIT_CODE,
    REPORT_OUTPUT_LIMIT_MESSAGE,
};
use std::collections::HashSet;

impl Machine<'_> {
    pub(in crate::eval) fn call_test_runner_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        mut args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let value = match (name, args.as_mut_slice()) {
            ("std.testing.test", [name, body]) => new_test_case(mir_none(), name, body),
            ("std.testing.test_with_id", [id, name, body]) => {
                if id.as_str().is_some_and(valid_explicit_id) {
                    new_test_case(mir_some(std::mem::replace(id, MirValue::Unit)), name, body)
                } else {
                    MirValue::Unit
                }
            }
            ("std.testing.run", [MirValue::Array(cases), MirValue::Record(options)]) => self
                .run_test_cases(
                    function,
                    expr,
                    std::mem::take(cases),
                    options,
                    Ok(RunPolicy::default()),
                )?,
            (
                "std.testing.run_with",
                [MirValue::Array(cases), MirValue::Record(options), selected_ids, retries],
            ) => self.run_test_cases(
                function,
                expr,
                std::mem::take(cases),
                options,
                run_policy(selected_ids, retries),
            )?,
            ("std.testing.render", [MirValue::Record(report), format]) => {
                render_test_report(report, format).unwrap_or(MirValue::Unit)
            }
            _ => {
                return Err(self.expr_error(
                    function,
                    expr.id,
                    "execution.mir.type_contract_missing",
                    format!("{name} の引数が公開型と一致しません"),
                ))
            }
        };
        self.allocate(value)
    }

    fn run_test_cases(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        cases: Vec<MirValue>,
        options: &BTreeMap<String, MirValue>,
        policy: Result<RunPolicy, MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let (policy, plan) =
            match policy.and_then(|policy| Ok((policy, test_plan(cases, options)?))) {
                Ok(validated) => validated,
                Err(failure) => return Ok(CaseReportBuilder::default().finish(mir_some(failure))),
            };
        let TestPlan {
            seed,
            case_limit,
            output_byte_limit,
            deadline,
            target,
            cases,
        } = plan;
        let mut report = CaseReportBuilder::default();
        let mut remaining = case_limit;
        for (index, case) in cases.into_iter().enumerate() {
            let seed = case_seed(seed, index);
            let execution = match policy.admit(&case.id, &mut remaining) {
                Err(omission) => CaseExecution::Omitted(omission),
                Ok(()) => policy.try_case(|| {
                    if !self.host_time(true).is_ok_and(|now| now < target) {
                        return Ok(None);
                    }
                    let context = MirValue::Record(BTreeMap::from([
                        ("seed".into(), MirValue::UInt(seed as u128)),
                        (
                            "output_byte_limit".into(),
                            MirValue::UInt(output_byte_limit as u128),
                        ),
                        ("deadline".into(), deadline.clone()),
                    ]));
                    match self.invoke_callable(function, expr, case.body.clone(), vec![context]) {
                        Ok(value) => Ok(Some(test_outcome(value, &case.name, case.explicit))),
                        Err(error) if error.code.as_ref() == "execution.program.panic" => {
                            Ok(Some(AttemptOutcome::Failed(test_failure(
                                "testing.callback_failure",
                                format!("test '{}' panicked", case.name),
                            ))))
                        }
                        Err(error) => Err(error),
                    }
                })?,
            };
            report.push(case.id, case.name, seed, execution);
        }
        let error = report.output_limit_failure(output_byte_limit);
        Ok(report.finish(error))
    }
}

fn run_policy(selected_ids: &MirValue, retries: &MirValue) -> Result<RunPolicy, MirValue> {
    let selected = if adt_payload(selected_ids, "None") == Some(None) {
        None
    } else {
        let decode = || {
            let selected = adt_payload(selected_ids, "Some").flatten()?;
            list(&selected)?
                .iter()
                .map(|id| id.as_str().map(str::to_owned))
                .collect::<Option<HashSet<_>>>()
        };
        Some(
            decode()
                .ok_or_else(|| test_failure("testing.invalid_input", "invalid selected_ids"))?,
        )
    };
    count(retries)
        .and_then(|retries| RunPolicy::new(selected, retries))
        .ok_or_else(|| test_failure("testing.invalid_limit", "invalid retries"))
}

fn new_test_case(id: MirValue, name: &mut MirValue, body: &mut MirValue) -> MirValue {
    if !name.as_str().is_some_and(valid_name) {
        return MirValue::Unit;
    }
    adt(
        "@TestCase",
        vec![
            id,
            std::mem::replace(name, MirValue::Unit),
            std::mem::replace(body, MirValue::Unit),
        ],
    )
}

struct TestCase {
    id: String,
    name: String,
    body: MirValue,
    explicit: bool,
}

fn test_case_parts(case: MirValue, index: usize) -> Option<TestCase> {
    let MirValue::Constructor { name, args } = case else {
        return None;
    };
    if name != "@TestCase" {
        return None;
    }
    let [id, display_name, body] = <[MirValue; 3]>::try_from(args).ok()?;
    let explicit_id = adt_payload(&id, "Some").flatten();
    let id = explicit_id
        .as_ref()
        .and_then(MirValue::as_str)
        .map_or_else(|| generated_case_id(index), str::to_owned);
    Some(TestCase {
        id,
        name: display_name.as_str()?.to_owned(),
        body,
        explicit: explicit_id.is_some(),
    })
}

struct TestPlan {
    seed: u64,
    case_limit: usize,
    output_byte_limit: usize,
    deadline: MirValue,
    target: i128,
    cases: Vec<TestCase>,
}

fn test_plan(
    cases: Vec<MirValue>,
    options: &BTreeMap<String, MirValue>,
) -> Result<TestPlan, MirValue> {
    let unsigned = |key| count(options.get(key)?);
    let limit = |key, max| {
        unsigned(key)
            .and_then(|value| usize::try_from(value).ok())
            .filter(|value| (1..=max).contains(value))
    };
    let seed = unsigned("seed")
        .filter(|seed| *seed <= i64::MAX as u64)
        .ok_or_else(|| test_failure("testing.invalid_input", "invalid test seed"))?;
    let case_limit = limit("case_limit", MAX_CASES)
        .ok_or_else(|| test_failure("testing.invalid_limit", "invalid case_limit"))?;
    let output_byte_limit = limit("output_byte_limit", MAX_OUTPUT_BYTES)
        .ok_or_else(|| test_failure("testing.invalid_limit", "invalid output_byte_limit"))?;
    let deadline = options
        .get("deadline")
        .ok_or_else(|| test_failure("testing.invalid_input", "missing test deadline"))?;
    let Some(Some(MirValue::Int(target))) = adt_payload(deadline, "@MonotonicDeadline") else {
        return Err(test_failure(
            "testing.invalid_input",
            "invalid test deadline",
        ));
    };
    if cases.len() > MAX_CASES {
        return Err(test_failure(
            "testing.invalid_limit",
            "test case count exceeds implementation limit",
        ));
    }
    let mut used_ids = HashSet::new();
    let mut validated = Vec::with_capacity(cases.len());
    for (index, case) in cases.into_iter().enumerate() {
        let case = test_case_parts(case, index)
            .ok_or_else(|| test_failure("testing.invalid_input", "stale or foreign TestCase"))?;
        if case.explicit && !used_ids.insert(case.id.clone()) {
            return Err(test_failure(
                "testing.invalid_input",
                format!("duplicate test case ID '{}'", case.id),
            ));
        }
        validated.push(case);
    }
    Ok(TestPlan {
        seed,
        case_limit,
        output_byte_limit,
        deadline: deadline.clone(),
        target,
        cases: validated,
    })
}

type MirAttempt = AttemptOutcome<MirValue, MirValue>;

fn test_outcome(value: MirValue, name: &str, explicit: bool) -> MirAttempt {
    if let Some(ok) = adt_payload(&value, "Ok") {
        if explicit {
            if let Some(skip) = ok
                .as_ref()
                .and_then(|value| adt_payload(value, "Some"))
                .flatten()
            {
                if skip_reason(&skip)
                    .and_then(MirValue::as_str)
                    .is_some_and(valid_name)
                {
                    return AttemptOutcome::Skipped(skip);
                }
                return AttemptOutcome::Failed(test_failure(
                    "testing.invalid_input",
                    "invalid skip reason",
                ));
            }
        }
        return AttemptOutcome::Passed;
    }
    if let Some(Some(failure @ MirValue::Record(_))) = adt_payload(&value, "Err") {
        return AttemptOutcome::Failed(failure);
    }
    AttemptOutcome::Failed(test_failure(
        "testing.callback_failure",
        format!("test '{name}' returned an invalid result"),
    ))
}

fn skip_reason(skip: &MirValue) -> Option<&MirValue> {
    record(skip)?.get("reason")
}

#[derive(Default)]
struct CaseReportBuilder {
    passed: usize,
    not_run: usize,
    excluded: usize,
    failures: Vec<MirValue>,
    skips: Vec<MirValue>,
    cases: Vec<MirValue>,
}

impl CaseReportBuilder {
    fn push(
        &mut self,
        id: String,
        name: String,
        seed: u64,
        execution: CaseExecution<MirValue, MirValue>,
    ) {
        let (status, reason, attempts) = match execution {
            CaseExecution::Omitted(omission) => {
                let status = omission.status();
                match status {
                    CaseStatus::Excluded => self.excluded += 1,
                    _ => self.not_run += 1,
                }
                (
                    status,
                    mir_some(MirValue::String(omission.reason().into())),
                    Vec::new(),
                )
            }
            CaseExecution::Tried {
                attempts,
                retry_expired,
            } => {
                let final_attempt = attempts.last().expect("開始した試行が必要");
                let status = final_attempt.status();
                let mut reason = mir_none();
                match final_attempt {
                    AttemptOutcome::Passed => self.passed += 1,
                    AttemptOutcome::Failed(failure) => {
                        self.failures.push(failure.clone());
                        if retry_expired {
                            reason = mir_some(MirValue::String("deadline".into()));
                        }
                    }
                    AttemptOutcome::Skipped(skip) => {
                        self.skips.push(skip.clone());
                        reason = skip_reason(skip).cloned().map_or_else(mir_none, mir_some);
                    }
                }
                let attempt_records = attempts
                    .into_iter()
                    .enumerate()
                    .map(|(index, outcome)| attempt_record(index, seed, outcome))
                    .collect();
                (status, reason, attempt_records)
            }
        };
        self.cases.push(MirValue::Record(BTreeMap::from([
            ("id".into(), MirValue::String(id)),
            ("name".into(), MirValue::String(name)),
            ("status".into(), status_value(status)),
            ("reason".into(), reason),
            ("attempts".into(), MirValue::Array(attempts)),
        ])));
    }

    fn output_limit_failure(&self, limit: usize) -> MirValue {
        let summary = ValueReport {
            discovered: self.cases.len() as u64,
            passed: self.passed as u64,
            failed: self.failures.len() as u64,
            skipped: self.skips.len() as u64,
            not_run: self.not_run as u64,
            excluded: self.excluded as u64,
            error: None,
            cases: Vec::new(),
        };
        if summary.exceeds_output_limit(limit, self.cases.iter().map(report_case)) != Some(true) {
            return mir_none();
        }
        let message = REPORT_OUTPUT_LIMIT_MESSAGE.to_owned();
        let diagnostic = testing_diagnostic(
            REPORT_OUTPUT_LIMIT_CODE,
            message.clone(),
            report_output_limit_extensions(limit),
        );
        mir_some(test_failure_with_diagnostic(
            REPORT_OUTPUT_LIMIT_CODE,
            message,
            mir_some(diagnostic),
        ))
    }

    fn finish(self, error: MirValue) -> MirValue {
        MirValue::Record(BTreeMap::from([
            (
                "discovered".into(),
                MirValue::UInt(self.cases.len() as u128),
            ),
            ("passed".into(), MirValue::UInt(self.passed as u128)),
            ("failed".into(), MirValue::UInt(self.failures.len() as u128)),
            ("skipped".into(), MirValue::UInt(self.skips.len() as u128)),
            ("not_run".into(), MirValue::UInt(self.not_run as u128)),
            ("excluded".into(), MirValue::UInt(self.excluded as u128)),
            ("failures".into(), MirValue::Array(self.failures)),
            ("skips".into(), MirValue::Array(self.skips)),
            ("error".into(), error),
            ("cases".into(), MirValue::Array(self.cases)),
        ]))
    }
}

fn status_value(status: CaseStatus) -> MirValue {
    adt(&format!("TestCaseStatus::{}", status.variant()), Vec::new())
}

fn attempt_record(index: usize, seed: u64, outcome: MirAttempt) -> MirValue {
    let status = outcome.status();
    let (failure, reason) = match outcome {
        AttemptOutcome::Passed => (mir_none(), mir_none()),
        AttemptOutcome::Failed(failure) => (mir_some(failure), mir_none()),
        AttemptOutcome::Skipped(skip) => (
            mir_none(),
            skip_reason(&skip).cloned().map_or_else(mir_none, mir_some),
        ),
    };
    MirValue::Record(BTreeMap::from([
        ("attempt".into(), MirValue::UInt(index as u128 + 1)),
        ("status".into(), status_value(status)),
        ("seed".into(), MirValue::UInt(seed as u128)),
        ("failure".into(), failure),
        ("reason".into(), reason),
    ]))
}

fn test_failure(code: &str, message: impl Into<String>) -> MirValue {
    test_failure_with_diagnostic(code, message.into(), mir_none())
}

fn test_failure_with_diagnostic(code: &str, message: String, diagnostic: MirValue) -> MirValue {
    MirValue::Record(BTreeMap::from([
        ("code".into(), MirValue::String(code.into())),
        ("message".into(), MirValue::String(message)),
        ("diagnostic".into(), diagnostic),
    ]))
}

fn record(value: &MirValue) -> Option<&BTreeMap<String, MirValue>> {
    let MirValue::Record(fields) = value else {
        return None;
    };
    Some(fields)
}

fn list(value: &MirValue) -> Option<&[MirValue]> {
    let MirValue::Array(items) = value else {
        return None;
    };
    Some(items)
}

fn count(value: &MirValue) -> Option<u64> {
    match value {
        MirValue::UInt(value) => u64::try_from(*value).ok(),
        MirValue::Int(value) => u64::try_from(*value).ok(),
        _ => None,
    }
}

fn report_status(value: &MirValue) -> Option<CaseStatus> {
    CaseStatus::ALL
        .into_iter()
        .find(|status| adt_payload(value, status.variant()) == Some(None))
}

fn optional_string(value: &MirValue) -> Option<String> {
    adt_payload(value, "Some")
        .flatten()?
        .as_str()
        .map(str::to_owned)
}

fn report_failure(value: &MirValue) -> Option<ReportFailure> {
    let payload = adt_payload(value, "Some").flatten()?;
    let failure = record(&payload)?;
    let diagnostic = adt_payload(failure.get("diagnostic")?, "Some").flatten();
    let diagnostic = diagnostic.as_ref().and_then(record).map(|fields| {
        let extensions = match fields.get("extensions") {
            Some(MirValue::Map(values)) => values
                .iter()
                .filter_map(|(key, value)| {
                    Some((key.as_str()?.to_owned(), mir_json_to_serde(value).ok()?))
                })
                .collect::<serde_json::Map<_, _>>(),
            _ => serde_json::Map::new(),
        };
        serde_json::json!({
            "code": fields.get("code").and_then(optional_string),
            "message": fields.get("message").and_then(MirValue::as_str),
            "extensions": extensions,
        })
    });
    Some(ReportFailure {
        code: failure.get("code")?.as_str()?.to_owned(),
        message: failure.get("message")?.as_str()?.to_owned(),
        diagnostic,
    })
}

fn report_case(value: &MirValue) -> Option<ReportCase> {
    let case = record(value)?;
    Some(ReportCase {
        id: case.get("id")?.as_str()?.to_owned(),
        name: case.get("name")?.as_str()?.to_owned(),
        status: report_status(case.get("status")?)?,
        reason: optional_string(case.get("reason")?),
        attempts: list(case.get("attempts")?)?
            .iter()
            .map(|attempt| {
                let attempt = record(attempt)?;
                Some(ReportAttempt {
                    attempt: count(attempt.get("attempt")?)?,
                    status: report_status(attempt.get("status")?)?,
                    seed: count(attempt.get("seed")?)?,
                    failure: report_failure(attempt.get("failure")?),
                    reason: optional_string(attempt.get("reason")?),
                })
            })
            .collect::<Option<_>>()?,
    })
}

fn render_test_report(report: &BTreeMap<String, MirValue>, format: &MirValue) -> Option<MirValue> {
    let json = if adt_payload(format, "Json") == Some(None) {
        true
    } else if adt_payload(format, "Human") == Some(None) {
        false
    } else {
        return None;
    };
    let mut value_report = ValueReport {
        discovered: count(report.get("discovered")?)?,
        passed: count(report.get("passed")?)?,
        failed: count(report.get("failed")?)?,
        skipped: count(report.get("skipped")?)?,
        not_run: count(report.get("not_run")?)?,
        excluded: count(report.get("excluded")?)?,
        error: report_failure(report.get("error")?),
        cases: Vec::new(),
    };
    if value_report.output_limit().is_none() {
        value_report.cases = list(report.get("cases")?)?
            .iter()
            .map(report_case)
            .collect::<Option<_>>()?;
    }
    value_report.render(json).map(MirValue::String)
}
