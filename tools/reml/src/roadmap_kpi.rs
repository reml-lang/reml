//! 固定した対象と観測期間からKPIを集計し、欠測を含む判定を返す。

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    schema: String,
    release: String,
    roadmap_commands: BTreeSet<String>,
    workflows: BTreeMap<String, BTreeSet<String>>,
    tutorial: Tutorial,
    targets: Targets,
    risk_after_missed_periods: usize,
    periods: Vec<Period>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tutorial {
    version: String,
    final_step: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Targets {
    cli: u8,
    ci: u8,
    tutorial: u8,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Window {
    start: u64,
    end: u64,
    cutoff: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Period {
    window: Window,
    #[serde(default)]
    cli: Vec<CommandObservation>,
    ci: Option<Vec<CiRun>>,
    tutorial: Option<Vec<Session>>,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum CommandState {
    Accepted,
    Partial,
    Planned,
    Deferred,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct CommandObservation {
    id: String,
    recorded_at: u64,
    state: CommandState,
    public_acceptance: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CiRun {
    id: u64,
    workflow: String,
    started_at: u64,
    #[serde(default)]
    attempts: Vec<Attempt>,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum ResultState {
    Success,
    Failure,
    Cancelled,
    Skipped,
    Running,
    Unknown,
}

#[derive(Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
struct Attempt {
    number: u32,
    recorded_at: u64,
    result: ResultState,
    #[serde(default)]
    jobs: BTreeMap<String, ResultState>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Session {
    id: String,
    version: String,
    consented: bool,
    started_at: Option<u64>,
    steps: Option<Vec<Step>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Step {
    name: String,
    occurred_at: u64,
    recorded_at: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Verdict {
    Achieved,
    Missed,
    Pending,
    Unavailable,
}

#[derive(Serialize)]
struct Rate {
    numerator: usize,
    denominator: Option<usize>,
    missing: Option<usize>,
    target_percent: u8,
    observed_percent: Option<f64>,
    possible_percent: Option<[f64; 2]>,
    verdict: Verdict,
    counts: BTreeMap<&'static str, usize>,
}

#[derive(Serialize)]
struct PeriodReport {
    window: Window,
    cli: Rate,
    ci: Rate,
    tutorial: Rate,
}

#[derive(Serialize)]
struct Risk {
    consecutive_missed_periods: usize,
    raise_level: bool,
}

#[derive(Serialize)]
pub(crate) struct Report<'a> {
    schema: &'static str,
    release: &'a str,
    roadmap_commands: &'a BTreeSet<String>,
    workflows: &'a BTreeMap<String, BTreeSet<String>>,
    tutorial_version: &'a str,
    tutorial_final_step: &'a str,
    risk_after_missed_periods: usize,
    periods: Vec<PeriodReport>,
    risk: BTreeMap<&'static str, Risk>,
}

impl Request {
    pub(crate) fn evaluate(&self) -> Result<Report<'_>, String> {
        if self.schema != "reml.roadmap-kpi-request/1"
            || self.release.trim().is_empty()
            || self.tutorial.version.trim().is_empty()
            || self.tutorial.final_step.trim().is_empty()
            || self.risk_after_missed_periods == 0
            || [self.targets.cli, self.targets.ci, self.targets.tutorial]
                .iter()
                .any(|rate| *rate > 100)
            || self.periods.is_empty()
            || self.periods.iter().any(|period| {
                let Window { start, end, cutoff } = period.window;
                start >= end || cutoff < end
            })
            || self
                .periods
                .windows(2)
                .any(|pair| pair[0].window.end > pair[1].window.start)
        {
            return Err(
                "kpi.input.invalid: 集計対象、期間、締め時刻、目標を確認してください".into(),
            );
        }
        let periods: Vec<_> = self
            .periods
            .iter()
            .map(|period| self.period(period))
            .collect::<Result<_, _>>()?;
        let risk = [
            (
                "cli",
                risk(
                    &periods,
                    |report| &report.cli,
                    self.risk_after_missed_periods,
                ),
            ),
            (
                "ci",
                risk(
                    &periods,
                    |report| &report.ci,
                    self.risk_after_missed_periods,
                ),
            ),
            (
                "tutorial",
                risk(
                    &periods,
                    |report| &report.tutorial,
                    self.risk_after_missed_periods,
                ),
            ),
        ]
        .into();
        Ok(Report {
            schema: "reml.roadmap-kpi-report/1",
            release: &self.release,
            roadmap_commands: &self.roadmap_commands,
            workflows: &self.workflows,
            tutorial_version: &self.tutorial.version,
            tutorial_final_step: &self.tutorial.final_step,
            risk_after_missed_periods: self.risk_after_missed_periods,
            periods,
            risk,
        })
    }

    fn period(&self, period: &Period) -> Result<PeriodReport, String> {
        let window = period.window;
        let cli = count_commands(&self.roadmap_commands, &period.cli, window)?;
        let ci = period
            .ci
            .as_deref()
            .map(|runs| count_workflows(&self.workflows, runs, window))
            .transpose()?;
        let tutorial = period
            .tutorial
            .as_deref()
            .map(|sessions| count_tutorial(&self.tutorial, sessions, window))
            .transpose()?;
        Ok(PeriodReport {
            window,
            cli: rate(Some(cli), &["accepted"], self.targets.cli),
            ci: rate(ci, &["first_success", "retry_success"], self.targets.ci),
            tutorial: rate(tutorial, &["finished"], self.targets.tutorial),
        })
    }
}

impl Window {
    fn includes(self, occurred_at: u64) -> bool {
        self.start <= occurred_at && occurred_at < self.end
    }
}

type Counts = BTreeMap<&'static str, usize>;

fn count_commands(
    commands: &BTreeSet<String>,
    observations: &[CommandObservation],
    window: Window,
) -> Result<Counts, String> {
    let mut latest = BTreeMap::<&str, &CommandObservation>::new();
    for item in observations
        .iter()
        .filter(|item| commands.contains(&item.id) && item.recorded_at <= window.cutoff)
    {
        if let Some(prior) = latest.get(item.id.as_str()) {
            if prior.recorded_at == item.recorded_at && *prior != item {
                return Err(format!("kpi.cli.observation_conflict: {}", item.id));
            }
            if prior.recorded_at >= item.recorded_at {
                continue;
            }
        }
        latest.insert(&item.id, item);
    }
    let mut counts = counts_for(&["accepted", "partial", "planned", "deferred", "unknown"]);
    for command in commands {
        let observation = latest.get(command.as_str());
        let status = match observation.map(|item| item.state) {
            Some(CommandState::Accepted)
                if observation
                    .and_then(|item| item.public_acceptance.as_deref())
                    .is_some_and(|proof| !proof.trim().is_empty()) =>
            {
                "accepted"
            }
            Some(CommandState::Partial) => "partial",
            Some(CommandState::Planned) => "planned",
            Some(CommandState::Deferred) => "deferred",
            _ => "unknown",
        };
        *counts.get_mut(status).unwrap() += 1;
    }
    Ok(counts)
}

fn count_workflows(
    workflows: &BTreeMap<String, BTreeSet<String>>,
    runs: &[CiRun],
    window: Window,
) -> Result<Counts, String> {
    let mut counted = BTreeMap::new();
    for run in runs
        .iter()
        .filter(|run| workflows.contains_key(&run.workflow) && window.includes(run.started_at))
    {
        let entry = counted.entry(run.id).or_insert_with(|| {
            (
                &run.workflow,
                run.started_at,
                BTreeMap::<u32, &Attempt>::new(),
            )
        });
        if entry.0 != &run.workflow || entry.1 != run.started_at || run.id == 0 {
            return Err(format!("kpi.ci.run_conflict: {}", run.id));
        }
        for attempt in run
            .attempts
            .iter()
            .filter(|attempt| attempt.recorded_at <= window.cutoff)
        {
            if attempt.number == 0 || attempt.recorded_at < run.started_at {
                return Err(format!("kpi.ci.attempt_invalid: {}", run.id));
            }
            if let Some(prior) = entry.2.get(&attempt.number) {
                if prior.recorded_at == attempt.recorded_at && *prior != attempt {
                    return Err(format!(
                        "kpi.ci.attempt_conflict: {}#{}",
                        run.id, attempt.number
                    ));
                }
                if prior.recorded_at >= attempt.recorded_at {
                    continue;
                }
            }
            entry.2.insert(attempt.number, attempt);
        }
    }
    let mut counts = counts_for(&[
        "first_success",
        "retry_success",
        "failure",
        "cancelled",
        "skipped_required",
        "unknown",
    ]);
    for (workflow, _, attempts) in counted.into_values() {
        let status = attempts.last_key_value().map_or("unknown", |(_, attempt)| {
            workflow_status(attempt, &workflows[workflow])
        });
        *counts.get_mut(status).unwrap() += 1;
    }
    Ok(counts)
}

fn workflow_status(attempt: &Attempt, required: &BTreeSet<String>) -> &'static str {
    match attempt.result {
        ResultState::Failure => "failure",
        ResultState::Cancelled => "cancelled",
        ResultState::Skipped => "skipped_required",
        _ if required
            .iter()
            .any(|name| attempt.jobs.get(name) == Some(&ResultState::Skipped)) =>
        {
            "skipped_required"
        }
        ResultState::Success
            if required
                .iter()
                .all(|name| attempt.jobs.get(name) == Some(&ResultState::Success)) =>
        {
            if attempt.number == 1 {
                "first_success"
            } else {
                "retry_success"
            }
        }
        _ => "unknown",
    }
}

fn count_tutorial(
    tutorial: &Tutorial,
    sessions: &[Session],
    window: Window,
) -> Result<Counts, String> {
    let mut seen = BTreeSet::new();
    let mut counts = counts_for(&["finished", "unfinished", "unknown"]);
    for session in sessions
        .iter()
        .filter(|session| session.consented && session.version == tutorial.version)
    {
        let Some(started_at) = session.started_at.filter(|start| window.includes(*start)) else {
            continue;
        };
        if session.id.trim().is_empty() || !seen.insert(&session.id) {
            return Err(
                "kpi.tutorial.session_conflict: セッションIDが不正または重複しています".into(),
            );
        }
        let status = match session.steps.as_ref() {
            Some(steps)
                if steps.iter().any(|step| {
                    step.name == tutorial.final_step
                        && started_at <= step.occurred_at
                        && window.includes(step.occurred_at)
                        && step.occurred_at <= step.recorded_at
                        && step.recorded_at <= window.cutoff
                }) =>
            {
                "finished"
            }
            Some(_) => "unfinished",
            None => "unknown",
        };
        *counts.get_mut(status).unwrap() += 1;
    }
    Ok(counts)
}

fn counts_for(labels: &[&'static str]) -> Counts {
    labels.iter().copied().map(|label| (label, 0)).collect()
}

fn rate(counts: Option<Counts>, positive: &[&str], target: u8) -> Rate {
    let denominator = counts.as_ref().map(|counts| counts.values().sum::<usize>());
    let missing = counts.as_ref().map(|counts| counts["unknown"]);
    let counts = counts.unwrap_or_default();
    let numerator = positive
        .iter()
        .map(|label| counts.get(label).copied().unwrap_or_default())
        .sum::<usize>();
    let bounds = denominator.filter(|total| *total > 0).map(|total| {
        let maximum = numerator + missing.unwrap_or_default();
        let percent = |count| count as f64 * 100.0 / total as f64;
        let target_units = u128::from(target) * total as u128;
        let verdict = if numerator as u128 * 100 >= target_units {
            Verdict::Achieved
        } else if maximum as u128 * 100 < target_units {
            Verdict::Missed
        } else {
            Verdict::Pending
        };
        ([percent(numerator), percent(maximum)], verdict)
    });
    Rate {
        numerator,
        denominator,
        missing,
        target_percent: target,
        observed_percent: bounds.map(|(range, _)| range[0]),
        possible_percent: bounds.map(|(range, _)| range),
        verdict: bounds.map_or(Verdict::Unavailable, |(_, verdict)| verdict),
        counts,
    }
}

fn risk(periods: &[PeriodReport], rate: impl Fn(&PeriodReport) -> &Rate, threshold: usize) -> Risk {
    let mut count = 0;
    let mut next_start = None;
    for period in periods.iter().rev() {
        if rate(period).verdict != Verdict::Missed
            || next_start.is_some_and(|start| period.window.end != start)
        {
            break;
        }
        count += 1;
        next_start = Some(period.window.start);
    }
    Risk {
        consecutive_missed_periods: count,
        raise_level: count >= threshold,
    }
}
