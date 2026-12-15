//! HTTPの監査ログを呼び出し単位に集計する。

use reml_contracts::net_http_audit::{
    self, HttpAuditOutcome, ATTEMPT, FINISH, MISSING_METADATA, REQUEST, RESPONSE, START,
};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    error::Error,
    fs::File,
    io::{self, BufRead, BufReader, Write},
};
use time::{format_description::well_known::Rfc3339, Duration, OffsetDateTime};

#[derive(Default)]
struct Call {
    started_at: Option<OffsetDateTime>,
    finish: Option<Value>,
    conflicting_finish: bool,
}

#[derive(Serialize)]
struct Warning {
    code: &'static str,
    source: String,
    line: usize,
    event_kind: String,
    keys: Vec<String>,
}

#[derive(Default, Serialize)]
struct Report {
    response_complete: u64,
    transport_error: u64,
    timed_out: u64,
    cancelled: u64,
    rejected: u64,
    in_progress: u64,
    unobserved: u64,
    conflicting_finish: u64,
    legacy_events: u64,
    failure_numerator: u64,
    failure_denominator: u64,
    failure_rate: Option<f64>,
    warnings: Vec<Warning>,
}

struct Collector {
    observed_at: OffsetDateTime,
    observation_window: Duration,
    calls: BTreeMap<String, Call>,
    report: Report,
}

impl Collector {
    fn new(observed_at: OffsetDateTime, observation_window: Duration) -> Self {
        Self {
            observed_at,
            observation_window,
            calls: BTreeMap::new(),
            report: Report::default(),
        }
    }

    fn read(&mut self, input: impl BufRead, source: &str) -> Result<(), Box<dyn Error>> {
        for (index, line) in input.lines().enumerate() {
            let line = line?;
            let line = line.trim();
            let payload = match line.strip_prefix("[audit] ") {
                Some(audit) => audit.split_once(' ').ok_or("監査行にJSONがありません")?.1,
                None if line.starts_with('{') => line,
                _ => continue,
            };
            let line_number = index + 1;
            let event: Value = serde_json::from_str(payload).map_err(|err| {
                format!("{source}:{line_number} 監査JSONの解析に失敗しました: {err}")
            })?;
            self.observe(event, source, line_number)?;
        }
        Ok(())
    }

    fn observe(&mut self, event: Value, source: &str, line: usize) -> Result<(), Box<dyn Error>> {
        let envelope = &event["envelope"];
        let metadata = &envelope["metadata"];
        let Some(kind) = metadata["event.kind"].as_str() else {
            return Ok(());
        };
        let Some(required) = net_http_audit::required_metadata(kind) else {
            return Ok(());
        };
        let timestamp = event["timestamp"]
            .as_str()
            .ok_or("HTTP監査に時刻がありません")?;
        let timestamp = OffsetDateTime::parse(timestamp, &Rfc3339)?;
        if timestamp > self.observed_at {
            return Ok(());
        }
        let correlated = matches!(kind, START | FINISH)
            || envelope.get("audit_id").is_some()
            || metadata.get(ATTEMPT).is_some();
        if !correlated {
            self.report.legacy_events += 1;
            return Ok(());
        }
        let mut absent: Vec<_> = required
            .iter()
            .filter(|key| metadata.get(**key).is_none())
            .map(|key| (*key).to_owned())
            .collect();
        if envelope.get("audit_id").is_none() {
            absent.push("audit_id".into());
        }
        if !absent.is_empty() {
            absent.sort();
            self.warn(MISSING_METADATA, source, line, kind, absent);
            return Ok(());
        }
        let mut invalid = Vec::new();
        let id = envelope["audit_id"]
            .as_str()
            .filter(|id| !id.trim().is_empty());
        if id.is_none() {
            invalid.push("audit_id".into());
        }
        if matches!(kind, REQUEST | RESPONSE) || !metadata[ATTEMPT].is_null() {
            if !metadata[ATTEMPT].as_u64().is_some_and(|number| number > 0) {
                invalid.push(ATTEMPT.into());
            }
        }
        if kind == FINISH
            && serde_json::from_value::<HttpAuditOutcome>(metadata["net.outcome"].clone()).is_err()
        {
            invalid.push("net.outcome".into());
        }
        if !invalid.is_empty() {
            self.warn("net.audit.invalid_metadata", source, line, kind, invalid);
            return Ok(());
        }
        let call = self
            .calls
            .entry(id.expect("検証済みの監査ID").into())
            .or_default();
        match kind {
            START | REQUEST => {
                call.started_at = Some(
                    call.started_at
                        .map_or(timestamp, |start| start.min(timestamp)),
                );
            }
            FINISH => {
                if let Some(finish) = &call.finish {
                    call.conflicting_finish |= finish != &event;
                } else {
                    call.finish = Some(event);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn warn(
        &mut self,
        code: &'static str,
        source: &str,
        line: usize,
        kind: &str,
        keys: Vec<String>,
    ) {
        self.report.warnings.push(Warning {
            code,
            source: source.into(),
            line,
            event_kind: kind.into(),
            keys,
        });
    }

    fn summarize(mut self) -> Report {
        for call in self.calls.into_values() {
            if call.conflicting_finish {
                self.report.conflicting_finish += 1;
            } else if let Some(finish) = call.finish {
                let outcome = finish["envelope"]["metadata"]["net.outcome"].clone();
                match serde_json::from_value(outcome).expect("検証済みの監査終了理由") {
                    HttpAuditOutcome::ResponseComplete => self.report.response_complete += 1,
                    HttpAuditOutcome::TransportError => self.report.transport_error += 1,
                    HttpAuditOutcome::TimedOut => self.report.timed_out += 1,
                    HttpAuditOutcome::Cancelled => self.report.cancelled += 1,
                    HttpAuditOutcome::Rejected => self.report.rejected += 1,
                }
            } else if let Some(start) = call.started_at {
                if self.observed_at - start < self.observation_window {
                    self.report.in_progress += 1;
                } else {
                    self.report.unobserved += 1;
                }
            }
        }
        self.report.failure_numerator = self.report.transport_error + self.report.timed_out;
        self.report.failure_denominator =
            self.report.response_complete + self.report.failure_numerator;
        if self.report.failure_denominator != 0 {
            self.report.failure_rate =
                Some(self.report.failure_numerator as f64 / self.report.failure_denominator as f64);
        }
        self.report
    }
}

pub(super) fn run(mut args: impl Iterator<Item = String>) -> Result<(), Box<dyn Error>> {
    let mut logs = Vec::new();
    let mut observed_at = None;
    let mut observation_window = None;
    while let Some(option) = args.next() {
        let value = args
            .next()
            .ok_or_else(|| format!("{option} に値が必要です"))?;
        match option.as_str() {
            "--log" => logs.push(value),
            "--as-of" => observed_at = Some(OffsetDateTime::parse(&value, &Rfc3339)?),
            "--observation-ms" => {
                let millis = value.parse::<i64>()?;
                if millis <= 0 {
                    return Err("--observation-ms は正の整数を指定してください".into());
                }
                observation_window = Some(Duration::milliseconds(millis));
            }
            _ => return Err(format!("未対応の引数です {option}").into()),
        }
    }
    if logs.is_empty() {
        return Err("--log を少なくとも1件指定してください".into());
    }
    let mut collector = Collector::new(
        observed_at.unwrap_or_else(OffsetDateTime::now_utc),
        observation_window.ok_or("--observation-ms を指定してください")?,
    );
    for path in logs {
        let file = File::open(&path).map_err(|err| format!("{path} を開けません: {err}"))?;
        collector.read(BufReader::new(file), &path)?;
    }
    let mut output = io::stdout().lock();
    serde_json::to_writer_pretty(&mut output, &collector.summarize())?;
    writeln!(output)?;
    Ok(())
}
