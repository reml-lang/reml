//! 検証モデルを読み、有限探索と実行時の観測をレポートにする。

use super::{fail, take_value};
use reml_contracts::concurrency_model::{ConcurrencyAuthorityArtifact, ConcurrencyModelError};
use reml_contracts::concurrency_progress::{
    explore_with_limits, BoundedProgressArtifact, BoundedProgressCounterexample, ExplorationLimits,
    ProgressRequest, PropertyStatus, SchedulerAssumption,
};
use reml_contracts::concurrency_trace::{
    ConcurrencyRuntimeTraceArtifact, ConcurrencyStressEvidenceArtifact,
};
use reml_contracts::testing::stable_sha256;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

const INPUT_SCHEMA: &str = "reml.schedule-check-input/1";
const REPORT_SCHEMA: &str = "reml.schedule-check-report/1";
const USAGE: &str =
    "reml schedule check MODEL.json [--time-limit-ms N] [--memory-limit-bytes N] [--report PATH]";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    schema: String,
    authority: ConcurrencyAuthorityArtifact,
    source: PathBuf,
    source_events: BTreeMap<String, SourceRange>,
    #[serde(default)]
    requests: Vec<ProgressRequest>,
    #[serde(default)]
    runtime_trace: Option<ConcurrencyRuntimeTraceArtifact>,
    #[serde(default)]
    stress_evidence: Option<ConcurrencyStressEvidenceArtifact>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceRange {
    start_byte: usize,
    end_byte: usize,
}

#[derive(Serialize)]
struct Point {
    line: usize,
    column: usize,
}

#[derive(Serialize)]
struct LocatedEvent<'a> {
    event_id: &'a str,
    task_id: &'a str,
    ordinal: u32,
    source_event_id: &'a str,
    source: &'a Path,
    start: Point,
    end: Point,
}

fn point(source: &str, line_starts: &[usize], offset: usize) -> Point {
    let line = line_starts.partition_point(|start| *start <= offset);
    let column = source[line_starts[line - 1]..offset].chars().count() + 1;
    Point { line, column }
}

fn locations<'a>(
    input: &'a Input,
    source_path: &'a Path,
    source: &str,
) -> Result<BTreeMap<&'a str, LocatedEvent<'a>>, String> {
    let mut lines = vec![0];
    lines.extend(source.match_indices('\n').map(|(index, _)| index + 1));
    let mut events = BTreeMap::new();
    for event in &input.authority.events {
        let range = input
            .source_events
            .get(&event.source_event_id)
            .ok_or_else(|| format!("schedule.source.missing: {}", event.source_event_id))?;
        if range.start_byte > range.end_byte
            || !source.is_char_boundary(range.start_byte)
            || !source.is_char_boundary(range.end_byte)
        {
            return Err(format!("schedule.source.range: {}", event.source_event_id));
        }
        events.insert(
            event.id.as_str(),
            LocatedEvent {
                event_id: &event.id,
                task_id: &event.task_id,
                ordinal: event.ordinal,
                source_event_id: &event.source_event_id,
                source: source_path,
                start: point(source, &lines, range.start_byte),
                end: point(source, &lines, range.end_byte),
            },
        );
    }
    Ok(events)
}

fn mapped_counterexample(
    property: &str,
    witness: &BoundedProgressCounterexample,
    progress: &BoundedProgressArtifact,
    events: &BTreeMap<&str, LocatedEvent<'_>>,
) -> Value {
    let trace: Vec<_> = witness
        .event_trace
        .iter()
        .map(|event| &events[event.as_str()])
        .collect();
    let pending_tasks: Vec<_> = witness
        .pending_tasks
        .iter()
        .map(|task| json!({ "event": events[task.event_id.as_str()], "enabled": task.enabled }))
        .collect();
    let pending_requests: Vec<_> = progress.requests.iter()
        .filter(|request| witness.pending_request_ids.contains(&request.id))
        .map(|request| {
            let expected: Vec<_> = request.terminal_event_ids.iter().map(|event| &events[event.as_str()]).collect();
            json!({"id": request.id, "request": events[request.request_event_id.as_str()], "terminal_events": expected})
        }).collect();
    json!({
        "property": property,
        "kind": witness.kind,
        "trace": trace,
        "pending_tasks": pending_tasks,
        "pending_requests": pending_requests,
    })
}

fn runtime_observations(input: &Input) -> Result<Option<Value>, String> {
    let Some(trace) = &input.runtime_trace else {
        return if input.stress_evidence.is_some() {
            Err(
                "schedule.observation.missing_trace: stress evidence requires a runtime trace"
                    .into(),
            )
        } else {
            Ok(None)
        };
    };
    trace
        .validate(&input.authority)
        .map_err(|error| error.to_string())?;
    if let Some(stress) = &input.stress_evidence {
        stress
            .validate(&input.authority, trace)
            .map_err(|error| error.to_string())?;
    }
    Ok(Some(json!({
        "assurance": "runtime_observed",
        "trace": trace,
        "stress": input.stress_evidence,
    })))
}

fn evaluate(path: &Path, limits: ExplorationLimits) -> Result<(Value, i32), String> {
    let bytes = fs::read(path)
        .map_err(|error| format!("schedule.input.read: {}: {error}", path.display()))?;
    let mut input: Input = serde_json::from_slice(&bytes)
        .map_err(|error| format!("schedule.input.invalid: {error}"))?;
    if input.schema != INPUT_SCHEMA {
        return Err(format!("schedule.input.schema: {}", input.schema));
    }
    let source_path = path
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .join(&input.source);
    let source_path = fs::canonicalize(&source_path)
        .map_err(|error| format!("schedule.source.read: {}: {error}", source_path.display()))?;
    let source = fs::read_to_string(&source_path)
        .map_err(|error| format!("schedule.source.read: {}: {error}", source_path.display()))?;
    if stable_sha256(source.as_bytes()) != input.authority.source_sha256 {
        return Err(format!("schedule.source.digest: {}", source_path.display()));
    }
    if input.authority.authority_sha256.is_empty() {
        input
            .authority
            .reseal()
            .map_err(|error| error.to_string())?;
    }
    let events = locations(&input, &source_path, &source)?;
    let model = json!({
        "kind": "declared_event_model",
        "source": source_path,
        "authority": input.authority,
    });
    let mut report = json!({
        "schema": REPORT_SCHEMA,
        "model": model,
        "safety": { "status": "passed" },
        "finite_progress": null,
        "counterexamples": [],
        "runtime_observed": null,
    });

    if let Err(error) = input.authority.validate() {
        report["safety"] = match &error {
            ConcurrencyModelError::DataRace { left, right } => json!({
                "status": "violation", "kind": "data_race", "detail": error.to_string(),
                "events": [&events[left.as_str()], &events[right.as_str()]],
            }),
            ConcurrencyModelError::UseAfterTransfer { event_id, resource } => json!({
                "status": "violation", "kind": "use_after_transfer", "detail": error.to_string(),
                "resource": resource, "event": events[event_id.as_str()],
            }),
            ConcurrencyModelError::ProtocolViolation(_) => json!({
                "status": "violation", "kind": "protocol_violation", "detail": error.to_string(),
            }),
            _ => return Err(error.to_string()),
        };
        return Ok((report, 1));
    }
    report["runtime_observed"] = runtime_observations(&input)?.unwrap_or(Value::Null);
    let progress = explore_with_limits(
        &input.authority,
        SchedulerAssumption::default(),
        input.requests.clone(),
        limits,
    )
    .map_err(|error| error.to_string())?;
    let counterexamples: Vec<_> = [
        ("deadlock_freedom", &progress.deadlock_freedom),
        ("response_within_bound", &progress.response_within_bound),
    ]
    .into_iter()
    .flat_map(|(name, property)| {
        property
            .counterexamples
            .iter()
            .map(|witness| mapped_counterexample(name, witness, &progress, &events))
            .collect::<Vec<_>>()
    })
    .collect();
    let exit = if progress.stopped_by.is_some() {
        2
    } else if [
        progress.deadlock_freedom.status,
        progress.response_within_bound.status,
    ]
    .contains(&PropertyStatus::Counterexample)
    {
        1
    } else {
        0
    };
    report["counterexamples"] = json!(counterexamples);
    report["finite_progress"] = json!(progress);
    Ok((report, exit))
}

struct Arguments {
    model: PathBuf,
    report: Option<PathBuf>,
    limits: ExplorationLimits,
}

fn parse(args: &[String]) -> Result<Arguments, String> {
    if args.first().map(String::as_str) != Some("check") {
        return Err(format!("schedule.command.invalid\n{USAGE}"));
    }
    let mut model = None;
    let mut report = None;
    let mut limits = ExplorationLimits::default();
    let mut index = 1;
    while let Some(arg) = args.get(index).map(String::as_str) {
        match arg {
            "--report" if report.is_none() => {
                report = Some(PathBuf::from(take_value(args, &mut index, arg)?))
            }
            "--time-limit-ms" if limits.time_limit_ms.is_none() => {
                let value = take_value(args, &mut index, arg)?;
                limits.time_limit_ms = Some(
                    value
                        .parse()
                        .map_err(|_| format!("schedule.time.invalid: {value}"))?,
                );
            }
            "--memory-limit-bytes" if limits.memory_limit_bytes.is_none() => {
                let value = take_value(args, &mut index, arg)?;
                limits.memory_limit_bytes = Some(
                    value
                        .parse()
                        .map_err(|_| format!("schedule.memory.invalid: {value}"))?,
                );
            }
            path if !path.starts_with('-') && model.is_none() => model = Some(PathBuf::from(path)),
            _ => return Err(format!("schedule.argument.invalid: {arg}")),
        }
        index += 1;
    }
    let model = model.ok_or_else(|| format!("schedule.input.missing\n{USAGE}"))?;
    Ok(Arguments {
        model,
        report,
        limits,
    })
}

pub(super) fn run(args: &[String]) {
    if args.is_empty()
        || matches!(args, [flag] if flag == "--help" || flag == "-h")
        || matches!(args, [cmd, flag] if cmd == "check" && (flag == "--help" || flag == "-h"))
    {
        println!("{USAGE}");
        return;
    }
    let args = parse(args).unwrap_or_else(|error| fail(error));
    let (report, status) = evaluate(&args.model, args.limits).unwrap_or_else(|error| fail(error));
    let mut bytes =
        serde_json::to_vec_pretty(&report).unwrap_or_else(|error| fail(error.to_string()));
    bytes.push(b'\n');
    if let Some(path) = args.report {
        fs::write(&path, &bytes).unwrap_or_else(|error| {
            fail(format!(
                "schedule.report.write: {}: {error}",
                path.display()
            ))
        });
    } else {
        io::stdout()
            .lock()
            .write_all(&bytes)
            .unwrap_or_else(|error| fail(error.to_string()));
    }
    std::process::exit(status);
}
