//! 標準値ランナーが各実行方式で共有する識別子と実行結果。
use serde::Serialize;
use std::collections::HashSet;
use std::io::Write as _;
use std::{fmt, io};

const GENERATED_ID_PREFIX: &str = "std.testing:case/";
pub const MAX_CASES: usize = 100_000;
pub const MAX_NAME_BYTES: usize = 1_024;
pub const MAX_OUTPUT_BYTES: usize = 16 * 1_048_576;
pub const REPORT_OUTPUT_LIMIT_CODE: &str = "testing.output_limit";
pub const REPORT_OUTPUT_LIMIT_MESSAGE: &str = "test report exceeds output_byte_limit";

pub fn report_output_limit_extensions(limit: usize) -> serde_json::Map<String, serde_json::Value> {
    serde_json::Map::from_iter([("output_byte_limit".into(), limit.into())])
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME_BYTES && !name.contains('\0')
}

pub fn valid_explicit_id(id: &str) -> bool {
    valid_name(id) && !id.starts_with(GENERATED_ID_PREFIX)
}

pub fn generated_case_id(index: usize) -> String {
    format!("{GENERATED_ID_PREFIX}{index}")
}

pub fn case_seed(seed: u64, index: usize) -> u64 {
    seed.wrapping_add(index as u64) & i64::MAX as u64
}

#[derive(Default)]
pub struct RunPolicy {
    selected_ids: Option<HashSet<String>>,
    retries: u32,
}

impl RunPolicy {
    pub fn new(selected_ids: Option<HashSet<String>>, retries: u64) -> Option<Self> {
        (retries <= u64::from(super::MAX_TEST_RETRIES)).then_some(Self {
            selected_ids,
            retries: retries as u32,
        })
    }

    pub fn admit(&self, id: &str, remaining: &mut usize) -> Result<(), CaseOmission> {
        if !self.selects(id) {
            return Err(CaseOmission::Selection);
        }
        if *remaining == 0 {
            return Err(CaseOmission::CaseLimit);
        }
        *remaining -= 1;
        Ok(())
    }

    pub fn selects(&self, id: &str) -> bool {
        self.selected_ids
            .as_ref()
            .is_none_or(|ids| ids.contains(id))
    }

    /// 本体を開始できなかった場合、呼び出し側は `Ok(None)` を返す。
    pub fn try_case<F, S, E>(
        &self,
        mut call: impl FnMut() -> Result<Option<AttemptOutcome<F, S>>, E>,
    ) -> Result<CaseExecution<F, S>, E> {
        let mut attempts = Vec::new();
        for _ in 0..=self.retries {
            let Some(attempt) = call()? else {
                return Ok(if attempts.is_empty() {
                    CaseExecution::Omitted(CaseOmission::Deadline)
                } else {
                    CaseExecution::Tried {
                        attempts,
                        retry_expired: true,
                    }
                });
            };
            let retry = matches!(attempt, AttemptOutcome::Failed(_));
            attempts.push(attempt);
            if !retry {
                break;
            }
        }
        Ok(CaseExecution::Tried {
            attempts,
            retry_expired: false,
        })
    }
}

pub enum CaseOmission {
    Selection,
    CaseLimit,
    Deadline,
}

impl CaseOmission {
    pub fn status(&self) -> CaseStatus {
        match self {
            Self::Selection => CaseStatus::Excluded,
            Self::CaseLimit | Self::Deadline => CaseStatus::NotRun,
        }
    }

    pub fn reason(&self) -> &'static str {
        match self {
            Self::Selection => "selection",
            Self::CaseLimit => "case_limit",
            Self::Deadline => "deadline",
        }
    }
}

pub enum CaseExecution<F, S> {
    Omitted(CaseOmission),
    Tried {
        attempts: Vec<AttemptOutcome<F, S>>,
        retry_expired: bool,
    },
}

pub enum AttemptOutcome<F, S> {
    Passed,
    Failed(F),
    Skipped(S),
}

impl<F, S> AttemptOutcome<F, S> {
    pub fn status(&self) -> CaseStatus {
        match self {
            Self::Passed => CaseStatus::Passed,
            Self::Failed(_) => CaseStatus::Failed,
            Self::Skipped(_) => CaseStatus::Skipped,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[repr(u32)]
pub enum CaseStatus {
    Passed = 0,
    Failed = 1,
    Skipped = 2,
    NotRun = 3,
    Excluded = 4,
}

impl CaseStatus {
    pub const ALL: [Self; 5] = [
        Self::Passed,
        Self::Failed,
        Self::Skipped,
        Self::NotRun,
        Self::Excluded,
    ];

    pub fn variant(self) -> &'static str {
        match self {
            Self::Passed => "Passed",
            Self::Failed => "Failed",
            Self::Skipped => "Skipped",
            Self::NotRun => "NotRun",
            Self::Excluded => "Excluded",
        }
    }
}

#[derive(Serialize)]
pub struct ReportFailure {
    pub code: String,
    pub message: String,
    pub diagnostic: Option<serde_json::Value>,
}

#[derive(Serialize)]
pub struct ReportAttempt {
    pub attempt: u64,
    pub status: CaseStatus,
    pub seed: u64,
    pub failure: Option<ReportFailure>,
    pub reason: Option<String>,
}

#[derive(Serialize)]
pub struct ReportCase {
    pub id: String,
    pub name: String,
    pub status: CaseStatus,
    pub reason: Option<String>,
    pub attempts: Vec<ReportAttempt>,
}

#[derive(Serialize)]
pub struct ValueReport {
    pub discovered: u64,
    pub passed: u64,
    pub failed: u64,
    pub skipped: u64,
    pub not_run: u64,
    pub excluded: u64,
    pub error: Option<ReportFailure>,
    pub cases: Vec<ReportCase>,
}

impl ValueReport {
    /// 集計と、別に保持しているケース列を実際の表示形式と同じバイト数で測る。
    pub fn exceeds_output_limit(
        &self,
        limit: usize,
        cases: impl IntoIterator<Item = Option<ReportCase>>,
    ) -> Option<bool> {
        debug_assert!(self.cases.is_empty());
        let mut json = ByteBudget(limit);
        let mut human = ByteBudget(limit);
        if serde_json::to_writer(&mut json, self).is_err() || self.write_human(&mut human).is_err()
        {
            return Some(true);
        }
        for (index, case) in cases.into_iter().enumerate() {
            let case = case?;
            if (index > 0 && json.write_all(b",").is_err())
                || serde_json::to_writer(&mut json, &case).is_err()
                || case.write_human(&mut human).is_err()
            {
                return Some(true);
            }
        }
        Some(false)
    }

    /// 上限を超えたレポートの失敗診断に記録された表示予算。
    pub fn output_limit(&self) -> Option<usize> {
        let error = self.error.as_ref()?;
        if error.code != REPORT_OUTPUT_LIMIT_CODE {
            return None;
        }
        let limit = error.diagnostic.as_ref()?["extensions"]["output_byte_limit"].as_u64()?;
        usize::try_from(limit)
            .ok()
            .filter(|limit| (1..=MAX_OUTPUT_BYTES).contains(limit))
    }

    pub fn render(&self, json: bool) -> Option<String> {
        let rendered = if json {
            serde_json::to_string(self).ok()?
        } else {
            let mut output = String::new();
            self.write_human(&mut output).ok()?;
            output
        };
        let Some(limit) = self.output_limit().filter(|&limit| rendered.len() > limit) else {
            return Some(rendered);
        };
        let code = if json {
            format!("{{\"error\":{{\"code\":\"{REPORT_OUTPUT_LIMIT_CODE}\"}}}}")
        } else {
            REPORT_OUTPUT_LIMIT_CODE.into()
        };
        Some(if code.len() <= limit {
            code
        } else {
            String::new()
        })
    }

    fn write_human(&self, output: &mut impl fmt::Write) -> fmt::Result {
        write!(
            output,
            "tests: {}; passed: {}; failed: {}; skipped: {}; not run: {}; excluded: {}",
            self.discovered, self.passed, self.failed, self.skipped, self.not_run, self.excluded,
        )?;
        if let Some(error) = &self.error {
            write!(output, "\n{}: {}", error.code, error.message)?;
        }
        for case in &self.cases {
            case.write_human(output)?;
        }
        Ok(())
    }
}

impl ReportCase {
    fn write_human(&self, output: &mut impl fmt::Write) -> fmt::Result {
        write!(output, "\n{:?} {:?} {:?}", self.id, self.name, self.status)?;
        if let Some(reason) = &self.reason {
            write!(output, " {reason:?}")?;
        }
        for attempt in &self.attempts {
            if let Some(failure) = &attempt.failure {
                write!(
                    output,
                    "\n  #{} {}: {}",
                    attempt.attempt, failure.code, failure.message
                )?;
            }
        }
        Ok(())
    }
}

struct ByteBudget(usize);

impl ByteBudget {
    fn take(&mut self, bytes: usize) -> bool {
        if let Some(remaining) = self.0.checked_sub(bytes) {
            self.0 = remaining;
            true
        } else {
            false
        }
    }
}

impl io::Write for ByteBudget {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.take(bytes.len())
            .then_some(bytes.len())
            .ok_or_else(|| io::Error::other(REPORT_OUTPUT_LIMIT_MESSAGE))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl fmt::Write for ByteBudget {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.take(text.len()).then_some(()).ok_or(fmt::Error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_limit_counts_serialized_utf8_and_case_separators() {
        let make_cases = || {
            ["一件目\n", "二件目\""]
                .into_iter()
                .enumerate()
                .map(|(index, name)| ReportCase {
                    id: generated_case_id(index),
                    name: name.into(),
                    status: CaseStatus::Passed,
                    reason: None,
                    attempts: vec![ReportAttempt {
                        attempt: 1,
                        status: CaseStatus::Passed,
                        seed: 73 + index as u64,
                        failure: None,
                        reason: None,
                    }],
                })
        };
        let mut report = ValueReport {
            discovered: 2,
            passed: 2,
            failed: 0,
            skipped: 0,
            not_run: 0,
            excluded: 0,
            error: None,
            cases: make_cases().collect(),
        };
        let exact = report
            .render(true)
            .unwrap()
            .len()
            .max(report.render(false).unwrap().len());
        report.cases.clear();
        assert_eq!(
            report.exceeds_output_limit(exact - 1, make_cases().map(Some)),
            Some(true)
        );
        assert_eq!(
            report.exceeds_output_limit(exact, make_cases().map(Some)),
            Some(false)
        );
    }
}
