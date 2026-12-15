//! 固定条件のビルド時間を比較し、中央値の悪化率と95%信頼区間を返す。

use serde::{Deserialize, Serialize};

const BOOTSTRAP_SAMPLES: usize = 10_000;
const BOOTSTRAP_SEED: u64 = 177;
const FOLLOW_UP_SECONDS: u64 = 14 * 24 * 60 * 60;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    schema: String,
    context: Context,
    reference: Reference,
    candidate: Candidate,
    repetitions: usize,
    assessed_at: u64,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Context {
    PullRequest,
    Release,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ReferenceKind {
    PullRequestBase,
    PreviousOfficialRelease,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reference {
    kind: ReferenceKind,
    id: Option<String>,
    cold: Option<Batch>,
    warm: Option<Batch>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Candidate {
    id: String,
    cold: Option<Batch>,
    warm: Option<Batch>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Conditions {
    ci_run: String,
    machine: String,
    os: String,
    architecture: String,
    engine: String,
    input_sha256: String,
    target: String,
    profile: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    conditions: Conditions,
    elapsed_ns: Vec<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Regression,
    BelowThreshold,
    Pending,
    Incomparable,
}

#[derive(Serialize)]
struct Stats {
    samples: usize,
    median_ns: f64,
    p95_ns: u64,
}

#[derive(Serialize)]
struct Comparison {
    status: Status,
    reasons: Vec<&'static str>,
    reference_conditions: Option<Conditions>,
    candidate_conditions: Option<Conditions>,
    reference: Option<Stats>,
    candidate: Option<Stats>,
    change_percent: Option<f64>,
    confidence_95_percent: Option<[f64; 2]>,
    confirmed_at_epoch_seconds: Option<u64>,
    due_at_epoch_seconds: Option<u64>,
}

#[derive(Serialize)]
pub(crate) struct Report<'a> {
    schema: &'static str,
    context: Context,
    reference_kind: ReferenceKind,
    reference_id: Option<&'a str>,
    candidate_id: &'a str,
    repetitions: usize,
    threshold_percent: u8,
    bootstrap_samples: usize,
    bootstrap_seed: u64,
    cold: Comparison,
    warm: Comparison,
}

impl Request {
    pub(crate) fn evaluate(&self) -> Result<Report<'_>, String> {
        if self.schema != "reml.build-performance-request/1"
            || self.candidate.id.trim().is_empty()
            || self.repetitions < 2
            || self.assessed_at.checked_add(FOLLOW_UP_SECONDS).is_none()
        {
            return Err(
                "performance.input.invalid: 変更版、反復回数、観測日時を確認してください".into(),
            );
        }
        let reference_id = self
            .reference
            .id
            .as_deref()
            .filter(|id| !id.trim().is_empty());
        let required_reference = match self.context {
            Context::PullRequest => ReferenceKind::PullRequestBase,
            Context::Release => ReferenceKind::PreviousOfficialRelease,
        };
        let mut common = Vec::new();
        if self.reference.kind != required_reference {
            common.push("reference_kind_mismatch");
        }
        if reference_id.is_none() {
            common.push("reference_unavailable");
        }
        Ok(Report {
            schema: "reml.build-performance-report/1",
            context: self.context,
            reference_kind: self.reference.kind,
            reference_id,
            candidate_id: &self.candidate.id,
            repetitions: self.repetitions,
            threshold_percent: 5,
            bootstrap_samples: BOOTSTRAP_SAMPLES,
            bootstrap_seed: BOOTSTRAP_SEED,
            cold: self.compare(
                self.reference.cold.as_ref(),
                self.candidate.cold.as_ref(),
                &common,
            ),
            warm: self.compare(
                self.reference.warm.as_ref(),
                self.candidate.warm.as_ref(),
                &common,
            ),
        })
    }

    fn compare(
        &self,
        reference: Option<&Batch>,
        candidate: Option<&Batch>,
        common: &[&'static str],
    ) -> Comparison {
        let mut comparison = Comparison {
            status: Status::Incomparable,
            reasons: common.to_vec(),
            reference_conditions: reference.map(|batch| batch.conditions.clone()),
            candidate_conditions: candidate.map(|batch| batch.conditions.clone()),
            reference: reference.and_then(|batch| stats(&batch.elapsed_ns)),
            candidate: candidate.and_then(|batch| stats(&batch.elapsed_ns)),
            change_percent: None,
            confidence_95_percent: None,
            confirmed_at_epoch_seconds: None,
            due_at_epoch_seconds: None,
        };
        let (Some(reference), Some(candidate)) = (reference, candidate) else {
            comparison.reasons.push("samples_unavailable");
            return comparison;
        };
        comparison
            .reasons
            .extend(reference.conditions.differences(&candidate.conditions));
        if reference.elapsed_ns.len() != self.repetitions
            || candidate.elapsed_ns.len() != self.repetitions
        {
            comparison.reasons.push("sample_count_mismatch");
        }
        if comparison.reference.is_none() || comparison.candidate.is_none() {
            comparison.reasons.push("sample_duration_invalid");
        }
        if !comparison.reasons.is_empty() {
            return comparison;
        }

        let (interval, below_threshold_count) =
            bootstrap(&reference.elapsed_ns, &candidate.elapsed_ns);
        comparison.change_percent = Some(change(
            doubled_median(&reference.elapsed_ns),
            doubled_median(&candidate.elapsed_ns),
        ));
        comparison.confidence_95_percent = Some(interval);
        let lo = BOOTSTRAP_SAMPLES * 25 / 1000 - 1;
        let hi = BOOTSTRAP_SAMPLES * 975 / 1000 - 1;
        comparison.status = if below_threshold_count <= lo {
            comparison.confirmed_at_epoch_seconds = Some(self.assessed_at);
            comparison.due_at_epoch_seconds = self.assessed_at.checked_add(FOLLOW_UP_SECONDS);
            Status::Regression
        } else if below_threshold_count > hi {
            Status::BelowThreshold
        } else {
            Status::Pending
        };
        comparison
    }
}

impl Report<'_> {
    pub(crate) fn regressed(&self) -> bool {
        self.cold.status == Status::Regression || self.warm.status == Status::Regression
    }
}

impl Conditions {
    fn differences(&self, other: &Self) -> Vec<&'static str> {
        let mut differences: Vec<_> = [
            ("ci_run", &self.ci_run, &other.ci_run),
            ("machine", &self.machine, &other.machine),
            ("os", &self.os, &other.os),
            ("architecture", &self.architecture, &other.architecture),
            ("engine", &self.engine, &other.engine),
            ("input_sha256", &self.input_sha256, &other.input_sha256),
            ("target", &self.target, &other.target),
            ("profile", &self.profile, &other.profile),
        ]
        .into_iter()
        .filter_map(|(name, reference, candidate)| {
            (reference.trim().is_empty() || reference != candidate).then_some(name)
        })
        .collect();
        if ![self.input_sha256.as_str(), other.input_sha256.as_str()]
            .iter()
            .all(|hash| hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()))
            && !differences.contains(&"input_sha256")
        {
            differences.push("input_sha256");
        }
        differences
    }
}

fn stats(values: &[u64]) -> Option<Stats> {
    if values.is_empty() || values.contains(&0) {
        return None;
    }
    let mut ordered = values.to_vec();
    ordered.sort_unstable();
    Some(Stats {
        samples: values.len(),
        median_ns: sorted_doubled_median(&ordered) as f64 / 2.0,
        p95_ns: ordered[(95 * ordered.len()).div_ceil(100) - 1],
    })
}

fn doubled_median(values: &[u64]) -> u128 {
    let mut ordered = values.to_vec();
    ordered.sort_unstable();
    sorted_doubled_median(&ordered)
}

fn sorted_doubled_median(values: &[u64]) -> u128 {
    u128::from(values[(values.len() - 1) / 2]) + u128::from(values[values.len() / 2])
}

fn change(reference: u128, candidate: u128) -> f64 {
    (candidate as i128 - reference as i128) as f64 * 100.0 / reference as f64
}

fn bootstrap(reference: &[u64], candidate: &[u64]) -> ([f64; 2], usize) {
    let count = reference.len();
    let mut sampler = Sampler(BOOTSTRAP_SEED);
    let mut changes = Vec::with_capacity(BOOTSTRAP_SAMPLES);
    let mut base = Vec::with_capacity(count);
    let mut next = Vec::with_capacity(count);
    let mut below_threshold = 0;
    for _ in 0..BOOTSTRAP_SAMPLES {
        base.clear();
        next.clear();
        for _ in 0..count {
            let index = sampler.index(count);
            base.push(reference[index]);
            next.push(candidate[index]);
        }
        base.sort_unstable();
        next.sort_unstable();
        let before = sorted_doubled_median(&base);
        let after = sorted_doubled_median(&next);
        below_threshold += usize::from(after * 100 < before * 105);
        changes.push(change(before, after));
    }
    changes.sort_by(f64::total_cmp);
    let lo = BOOTSTRAP_SAMPLES * 25 / 1000 - 1;
    let hi = BOOTSTRAP_SAMPLES * 975 / 1000 - 1;
    ([changes[lo], changes[hi]], below_threshold)
}

struct Sampler(u64);

impl Sampler {
    fn index(&mut self, limit: usize) -> usize {
        let limit = limit as u64;
        loop {
            self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
            let mut value = self.0;
            value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
            let value = value ^ (value >> 31);
            if value >= limit.wrapping_neg() % limit {
                return (value % limit) as usize;
            }
        }
    }
}
