//! Typed concurrency resource declarations and their public normalization operations.
use super::super::*;
use super::ValueOperationContext;
use reml_contracts::resource_limits::{
    Baseline, CpuQuota, EnvironmentMemory, MemoryBaselines, MemoryLimit, ResourceLimitError,
    ResourceLimitSet,
};
use std::num::NonZeroU64;

const MEMORY_BYTES: &str = "@MemoryLimitBytes";
const MEMORY_PHYSICAL: &str = "@MemoryLimitPhysical";
const MEMORY_EFFECTIVE: &str = "@MemoryLimitEffective";
const CPU_CORES: &str = "@CpuCores";
const CPU_MILLI_CORES: &str = "@CpuMilliCores";
const CPU_FRACTION: &str = "@CpuFraction";

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let value = match (name, args.as_slice()) {
        ("std.concurrency.resource.memory_limit.hard", [MirValue::Int(bytes)]) => {
            declaration_result(
                MEMORY_BYTES,
                positive_bytes(*bytes).map(|_| args[0].clone()),
            )
        }
        ("std.concurrency.resource.memory_limit.mebibytes", [MirValue::Int(mib)]) => {
            declaration_result(
                MEMORY_BYTES,
                positive_bytes(*mib).and_then(|mib| {
                    let bytes = MemoryLimit::mebibytes(mib)?.resolve(None)?.hard_bytes;
                    Ok(MirValue::Int(i128::from(bytes)))
                }),
            )
        }
        ("std.concurrency.resource.memory_limit.relative", [MirValue::Float(share)]) => {
            declaration_result(
                MEMORY_PHYSICAL,
                MemoryLimit::relative(*share).map(|_| args[0].clone()),
            )
        }
        ("std.concurrency.resource.memory_limit.relative_effective", [MirValue::Float(share)]) => {
            declaration_result(
                MEMORY_EFFECTIVE,
                MemoryLimit::relative_effective(*share).map(|_| args[0].clone()),
            )
        }
        ("std.concurrency.resource.memory_limit.resolve", [limit, physical]) => {
            resource_result(resolve_memory(limit, physical, None))
        }
        (
            "std.concurrency.resource.memory_limit.resolve_with_environment",
            [limit, physical, environment],
        ) => resource_result(resolve_memory(limit, physical, Some(environment))),
        ("std.concurrency.resource.cpu_quota.cores", [MirValue::Int(cores)]) => declaration_result(
            CPU_CORES,
            cores_value(*cores)
                .and_then(CpuQuota::cores)
                .map(|_| args[0].clone()),
        ),
        ("std.concurrency.resource.cpu_quota.milli_cores", [MirValue::Int(milli)]) => {
            declaration_result(
                CPU_MILLI_CORES,
                milli_cores(*milli)
                    .and_then(CpuQuota::milli_cores)
                    .map(|_| args[0].clone()),
            )
        }
        ("std.concurrency.resource.cpu_quota.fraction", [MirValue::Float(share)]) => {
            declaration_result(
                CPU_FRACTION,
                CpuQuota::fraction(*share).map(|_| args[0].clone()),
            )
        }
        (
            "std.concurrency.resource.cpu_quota.normalize",
            [quota, MirValue::Int(cores), MirValue::Int(width)],
        ) => resource_result((|| {
            let normalized =
                cpu_declaration(quota)?.normalize(cores_value(*cores)?, cores_value(*width)?)?;
            Ok(MirValue::Record(BTreeMap::from([
                ("declaration".into(), quota.clone()),
                (
                    "scheduler_slots".into(),
                    MirValue::Int(i128::from(normalized.scheduler_slots)),
                ),
                ("share".into(), MirValue::Float(normalized.share)),
            ])))
        })()),
        ("std.concurrency.resource.resource_limit_set.new", [memory, cpu]) => {
            MirValue::Record(BTreeMap::from([
                ("memory".into(), memory.clone()),
                ("cpu".into(), cpu.clone()),
                ("annotations".into(), MirValue::Map(Vec::new())),
            ]))
        }
        _ => {
            return Err(at_expr(
                context.function_name,
                context.expr,
                "execution.mir.type_contract_missing",
                format!("invalid resource limit operation arguments: {name}"),
            ))
        }
    };
    context.allocate(value)
}

fn resolve_memory(
    value: &MirValue,
    physical: &MirValue,
    environment: Option<&MirValue>,
) -> Result<MirValue, ResourceLimitError> {
    let physical = baseline_bytes(physical)?;
    let environment = match environment {
        None => EnvironmentMemory::Unknown,
        Some(env) => match baseline_bytes(env)? {
            None => EnvironmentMemory::Unbounded,
            Some(value) => EnvironmentMemory::Limited(Baseline {
                value,
                source: "explicit_environment_bytes",
            }),
        },
    };
    let resolved = memory_declaration(value)?
        .resolve_with_baselines(MemoryBaselines::explicit(physical, environment))?;
    if resolved.hard_bytes > i64::MAX as u64 {
        return Err(ResourceLimitError::ExceedsPhysicalMemory {
            requested: resolved.hard_bytes,
            available: i64::MAX as u64,
        });
    }
    Ok(MirValue::Record(BTreeMap::from([
        ("declaration".into(), value.clone()),
        (
            "hard_bytes".into(),
            MirValue::Int(i128::from(resolved.hard_bytes)),
        ),
        (
            "soft_bytes".into(),
            mir_option(
                resolved
                    .soft_bytes
                    .map(|bytes| MirValue::Int(i128::from(bytes))),
            ),
        ),
    ])))
}

fn positive_bytes(bytes: i128) -> Result<NonZeroU64, ResourceLimitError> {
    i64::try_from(bytes)
        .ok()
        .and_then(|bytes| NonZeroU64::new(u64::try_from(bytes).ok()?))
        .ok_or(ResourceLimitError::ZeroOrNegative)
}

fn baseline_bytes(value: &MirValue) -> Result<Option<NonZeroU64>, ResourceLimitError> {
    mir_option_int(value)
        .ok_or(ResourceLimitError::ZeroOrNegative)?
        .map(positive_bytes)
        .transpose()
}

fn cores_value(value: i128) -> Result<u16, ResourceLimitError> {
    if value <= 0 {
        return Err(ResourceLimitError::ZeroOrNegative);
    }
    u16::try_from(value).map_err(|_| ResourceLimitError::SchedulingOverflow {
        requested: u16::MAX,
        available: u16::MAX,
    })
}

fn milli_cores(value: i128) -> Result<u32, ResourceLimitError> {
    u32::try_from(value).map_err(|_| ResourceLimitError::ZeroOrNegative)
}

fn declaration_result(kind: &str, result: Result<MirValue, ResourceLimitError>) -> MirValue {
    match result {
        Ok(value) => mir_resource_limit_ok(kind, value),
        Err(error) => resource_result(Err(error)),
    }
}

fn resource_result(value: Result<MirValue, ResourceLimitError>) -> MirValue {
    match value {
        Ok(value) => adt("Ok", vec![value]),
        Err(error) => {
            use ResourceLimitError::*;
            let payload = match error {
                PercentageOutOfRange { min, max } => vec![MirValue::Record(BTreeMap::from([
                    ("min".into(), MirValue::Float(min)),
                    ("max".into(), MirValue::Float(max)),
                ]))],
                ExceedsPhysicalMemory {
                    requested,
                    available,
                } => vec![resource_range(requested, available)],
                SchedulingOverflow {
                    requested,
                    available,
                } => vec![resource_range(u64::from(requested), u64::from(available))],
                MissingBaseline | ZeroOrNegative => Vec::new(),
            };
            adt("Err", vec![adt(error.name(), payload)])
        }
    }
}

fn resource_range(requested: u64, available: u64) -> MirValue {
    MirValue::Record(BTreeMap::from([
        ("requested".into(), MirValue::UInt(u128::from(requested))),
        ("available".into(), MirValue::UInt(u128::from(available))),
    ]))
}

fn resource_option(value: &MirValue) -> Result<Option<&MirValue>, ResourceLimitError> {
    match resource_parts(value) {
        Some(("None", [])) => Ok(None),
        Some(("Some", [declaration])) => Ok(Some(declaration)),
        _ => Err(ResourceLimitError::ZeroOrNegative),
    }
}

fn resource_parts(value: &MirValue) -> Option<(&str, &[MirValue])> {
    match value {
        MirValue::Constructor { name, args } => Some((constructor_leaf(name), args)),
        _ => None,
    }
}

fn memory_declaration(value: &MirValue) -> Result<MemoryLimit, ResourceLimitError> {
    match resource_parts(value) {
        Some((MEMORY_BYTES, [MirValue::Int(bytes)])) => {
            NonZeroU64::new(u64::try_from(*bytes).unwrap_or_default())
                .map(MemoryLimit::hard)
                .ok_or(ResourceLimitError::ZeroOrNegative)
        }
        Some((MEMORY_PHYSICAL, [MirValue::Float(share)])) => MemoryLimit::relative(*share),
        Some((MEMORY_EFFECTIVE, [MirValue::Float(share)])) => {
            MemoryLimit::relative_effective(*share)
        }
        _ => Err(ResourceLimitError::ZeroOrNegative),
    }
}

fn cpu_declaration(value: &MirValue) -> Result<CpuQuota, ResourceLimitError> {
    match resource_parts(value) {
        Some((CPU_CORES, [MirValue::Int(value)])) => CpuQuota::cores(cores_value(*value)?),
        Some((CPU_MILLI_CORES, [MirValue::Int(value)])) => {
            CpuQuota::milli_cores(milli_cores(*value)?)
        }
        Some((CPU_FRACTION, [MirValue::Float(share)])) => CpuQuota::fraction(*share),
        _ => Err(ResourceLimitError::ZeroOrNegative),
    }
}

pub(in crate::eval) fn resource_set(
    memory: &MirValue,
    cpu: &MirValue,
) -> Result<ResourceLimitSet, ResourceLimitError> {
    Ok(ResourceLimitSet::new(
        resource_option(memory)?
            .map(memory_declaration)
            .transpose()?,
        resource_option(cpu)?.map(cpu_declaration).transpose()?,
    ))
}

pub(in crate::eval) fn stream_memory_limit(
    memory: &MirValue,
    baselines: MemoryBaselines,
) -> Result<Option<u64>, ResourceLimitError> {
    resource_option(memory)?
        .map(|value| {
            let declaration = memory_declaration(value)?;
            match declaration.resolve(None) {
                Err(ResourceLimitError::MissingBaseline) => {
                    declaration.resolve_with_baselines(baselines)
                }
                result => result,
            }
            .map(|resolved| resolved.hard_bytes)
        })
        .transpose()
}
