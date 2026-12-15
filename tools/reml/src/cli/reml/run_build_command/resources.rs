//! Resolve launch limits once and retain the declaration and host inputs in preflight diagnostics.

use reml_contracts::{
    execution::ExecutionDiagnostic,
    resource_limits::{
        CpuQuota, MemoryLimit, ResolvedResourceLimits, ResourceBaselines, ResourceLimitError,
        ResourceLimitSet,
    },
};
use serde_json::json;
use std::num::NonZeroU64;

#[derive(Default)]
pub(in super::super) struct ResourceArguments {
    pub(in super::super) memory: Option<String>,
    pub(in super::super) cpu: Option<String>,
}

pub(super) fn resolve(
    args: &ResourceArguments,
    baselines: ResourceBaselines,
) -> Result<ResolvedResourceLimits, ExecutionDiagnostic> {
    let memory = args
        .memory
        .as_deref()
        .map(memory_declaration)
        .transpose()
        .map_err(|reason| rejected("memory", args.memory.as_deref(), baselines, &reason))?;
    let cpu = args
        .cpu
        .as_deref()
        .map(cpu_declaration)
        .transpose()
        .map_err(|reason| rejected("cpu", args.cpu.as_deref(), baselines, &reason))?;
    ResourceLimitSet::new(memory, cpu)
        .resolve(baselines)
        .map_err(|(dimension, reason)| {
            let raw = if dimension == "memory" {
                &args.memory
            } else {
                &args.cpu
            };
            rejected(dimension, raw.as_deref(), baselines, &reason)
        })
}

fn memory_declaration(raw: &str) -> Result<MemoryLimit, ResourceLimitError> {
    if let Some(percent) = raw.strip_suffix("%physical") {
        return MemoryLimit::relative(share(percent));
    }
    if let Some(percent) = raw.strip_suffix("%effective") {
        return MemoryLimit::relative_effective(share(percent));
    }
    if let Some(mib) = raw.strip_suffix("MiB") {
        return MemoryLimit::mebibytes(positive(mib.trim_end())?);
    }
    Ok(MemoryLimit::hard(positive(
        raw.strip_suffix('B').unwrap_or(raw).trim_end(),
    )?))
}

fn cpu_declaration(raw: &str) -> Result<CpuQuota, ResourceLimitError> {
    let value = raw.strip_suffix('%').map(share).unwrap_or(f64::NAN);
    CpuQuota::fraction(value)
}

fn positive(raw: &str) -> Result<NonZeroU64, ResourceLimitError> {
    raw.parse().map_err(|_| ResourceLimitError::ZeroOrNegative)
}

fn share(raw: &str) -> f64 {
    raw.parse::<f64>().unwrap_or(f64::NAN) / 100.0
}

fn rejected(
    dimension: &str,
    raw: Option<&str>,
    baselines: ResourceBaselines,
    reason: &ResourceLimitError,
) -> ExecutionDiagnostic {
    ExecutionDiagnostic {
        code: if matches!(reason, ResourceLimitError::MissingBaseline) {
            "execution.resources.missing_baseline"
        } else {
            "execution.resources.invalid_limit"
        }
        .into(),
        message: format!("{dimension}: {reason}"),
        stage: Some("preflight".into()),
        details: [
            ("dimension".into(), json!(dimension)),
            ("declaration".into(), json!(raw)),
            ("baselines".into(), json!(baselines)),
            ("reason".into(), json!(reason.name())),
        ]
        .into(),
    }
}
