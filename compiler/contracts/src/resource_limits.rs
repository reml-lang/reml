//! Typed resource declarations and normalization shared by execution providers.

use serde::Serialize;
use serde_json::{Map as JsonMap, Value as JsonValue};
use std::{fmt, num::NonZeroU64, sync::Arc};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
enum CpuQuotaDeclaration {
    Unlimited,
    Fraction(f64),
    MilliCores(u32),
    FixedCores(u16),
}

/// Opaque CPU quota carrier created and shared by the provider.
#[derive(Debug, Clone, PartialEq)]
pub struct CpuQuota(Arc<CpuQuotaDeclaration>);

/// Public read-only snapshot created by `CpuQuota::normalize`.
#[derive(Debug, Clone, PartialEq)]
pub struct CpuQuotaNormalized {
    /// Original declaration, held through a shared owner independent of the snapshot.
    pub declaration: CpuQuota,
    /// Number of execution slots to pass to the scheduler.
    pub scheduler_slots: u16,
    /// Fraction of the scheduler width, or logical core share for absolute declarations.
    pub share: f64,
}

/// Public failure classifications for resource limit normalization.
#[derive(Debug, Clone, PartialEq)]
#[repr(u32)]
pub enum ResourceLimitError {
    /// Zero or negative value.
    ZeroOrNegative = 0,
    /// Fraction outside the permitted range.
    PercentageOutOfRange { min: f64, max: f64 } = 1,
    /// Required machine baseline is unavailable.
    MissingBaseline = 2,
    /// Requested memory exceeds available memory.
    ExceedsPhysicalMemory { requested: u64, available: u64 } = 3,
    /// Parallelism exceeds the scheduler's representable slot count.
    SchedulingOverflow { requested: u16, available: u16 } = 4,
}

impl ResourceLimitError {
    pub const fn name(&self) -> &'static str {
        match self {
            Self::ZeroOrNegative => "ZeroOrNegative",
            Self::PercentageOutOfRange { .. } => "PercentageOutOfRange",
            Self::MissingBaseline => "MissingBaseline",
            Self::ExceedsPhysicalMemory { .. } => "ExceedsPhysicalMemory",
            Self::SchedulingOverflow { .. } => "SchedulingOverflow",
        }
    }

    /// Constructor tag fixed by the contract.
    pub const fn tag(&self) -> u32 {
        match self {
            Self::ZeroOrNegative => 0,
            Self::PercentageOutOfRange { .. } => 1,
            Self::MissingBaseline => 2,
            Self::ExceedsPhysicalMemory { .. } => 3,
            Self::SchedulingOverflow { .. } => 4,
        }
    }
}

impl fmt::Display for ResourceLimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroOrNegative => f.write_str("resource limit must be positive"),
            Self::PercentageOutOfRange { min, max } => {
                write!(
                    f,
                    "resource limit percentage must be between {min} and {max}"
                )
            }
            Self::MissingBaseline => f.write_str("resource limit baseline is unavailable"),
            Self::ExceedsPhysicalMemory {
                requested,
                available,
            } => write!(
                f,
                "requested memory {requested} exceeds available memory {available}"
            ),
            Self::SchedulingOverflow {
                requested,
                available,
            } => write!(
                f,
                "requested scheduler slots {requested} exceed available slots {available}"
            ),
        }
    }
}

impl std::error::Error for ResourceLimitError {}

/// Denominator selected by a memory percentage declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryBasis {
    Physical,
    Effective,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Baseline<T> {
    pub value: T,
    pub source: &'static str,
}

/// A failed probe is distinct from a successful probe with no applicable limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(tag = "kind", content = "limit", rename_all = "snake_case")]
pub enum EnvironmentMemory {
    #[default]
    Unknown,
    Unbounded,
    Limited(Baseline<NonZeroU64>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct MemoryBaselines {
    pub physical: Option<Baseline<NonZeroU64>>,
    pub environment: EnvironmentMemory,
}

impl MemoryBaselines {
    fn for_basis(self, basis: MemoryBasis) -> Result<Baseline<NonZeroU64>, ResourceLimitError> {
        let physical = self.physical.ok_or(ResourceLimitError::MissingBaseline)?;
        match (basis, self.environment) {
            (MemoryBasis::Physical, _) | (MemoryBasis::Effective, EnvironmentMemory::Unbounded) => {
                Ok(physical)
            }
            (MemoryBasis::Effective, EnvironmentMemory::Limited(limit)) => {
                Ok(if limit.value < physical.value {
                    limit
                } else {
                    physical
                })
            }
            (MemoryBasis::Effective, EnvironmentMemory::Unknown) => {
                Err(ResourceLimitError::MissingBaseline)
            }
        }
    }

    pub fn explicit(physical: Option<NonZeroU64>, environment: EnvironmentMemory) -> Self {
        Self {
            physical: physical.map(|value| Baseline {
                value,
                source: "explicit_physical_bytes",
            }),
            environment,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum MemoryLimitDeclaration {
    Unlimited,
    Absolute {
        bytes: u64,
    },
    Relative {
        share: f64,
        basis: MemoryBasis,
    },
    Soft {
        soft_bytes: u64,
        hard_bytes: Option<u64>,
    },
}

/// Opaque memory limit carrier created and shared by the provider.
#[derive(Debug, Clone, PartialEq)]
pub struct MemoryLimit(Arc<MemoryLimitDeclaration>);

/// Public read-only snapshot created by `MemoryLimit::resolve`.
#[derive(Debug, Clone, PartialEq)]
pub struct MemoryLimitResolved {
    /// Original declaration, held through a shared owner independent of the snapshot.
    pub declaration: MemoryLimit,
    /// Hard limit in bytes.
    pub hard_bytes: u64,
    /// Soft limit in bytes.
    pub soft_bytes: Option<u64>,
    /// Denominator and source used by the calculation, if required.
    pub baseline: Option<Baseline<NonZeroU64>>,
}

impl MemoryLimit {
    pub fn declaration_json(&self) -> JsonValue {
        serde_json::json!(self.0.as_ref())
    }

    pub fn has_finite_bound(&self) -> bool {
        match self.0.as_ref() {
            MemoryLimitDeclaration::Absolute { .. } | MemoryLimitDeclaration::Relative { .. } => {
                true
            }
            MemoryLimitDeclaration::Soft {
                hard_bytes,
                soft_bytes,
            } => hard_bytes.is_some_and(|hard| *soft_bytes <= hard),
            MemoryLimitDeclaration::Unlimited => false,
        }
    }

    /// Uses the entire machine baseline as the limit.
    pub fn unlimited() -> Self {
        Self(Arc::new(MemoryLimitDeclaration::Unlimited))
    }

    /// Hard limit in bytes.
    pub fn hard(bytes: NonZeroU64) -> Self {
        Self(Arc::new(MemoryLimitDeclaration::Absolute {
            bytes: bytes.get(),
        }))
    }

    /// Hard limit in MiB. Overflow when converting to bytes is reported as exceeding physical memory.
    pub fn mebibytes(mebibytes: NonZeroU64) -> Result<Self, ResourceLimitError> {
        let requested = mebibytes.get();
        let bytes = requested.checked_mul(1024 * 1024).ok_or(
            ResourceLimitError::ExceedsPhysicalMemory {
                requested,
                available: u64::MAX / (1024 * 1024),
            },
        )?;
        Ok(Self::hard(
            NonZeroU64::new(bytes).expect("non-zero MiB remains non-zero"),
        ))
    }

    /// Fraction of physical memory.
    pub fn relative(percent_of_physical: f64) -> Result<Self, ResourceLimitError> {
        Self::relative_to(percent_of_physical, MemoryBasis::Physical)
    }

    /// Fraction of the smaller of physical memory and the imposed environment limit.
    pub fn relative_effective(share: f64) -> Result<Self, ResourceLimitError> {
        Self::relative_to(share, MemoryBasis::Effective)
    }

    fn relative_to(share: f64, basis: MemoryBasis) -> Result<Self, ResourceLimitError> {
        const MIN: f64 = 0.01;
        const MAX: f64 = 1.0;
        if !share.is_finite() || !(MIN..=MAX).contains(&share) {
            return Err(ResourceLimitError::PercentageOutOfRange { min: MIN, max: MAX });
        }
        Ok(Self(Arc::new(MemoryLimitDeclaration::Relative {
            share,
            basis,
        })))
    }

    /// Soft limit with an optional hard limit.
    pub fn soft(soft_bytes: NonZeroU64, hard_bytes: Option<NonZeroU64>) -> Self {
        Self(Arc::new(MemoryLimitDeclaration::Soft {
            soft_bytes: soft_bytes.get(),
            hard_bytes: hard_bytes.map(NonZeroU64::get),
        }))
    }

    /// Resolves a positive limit against the machine baseline.
    pub fn resolve(
        &self,
        total_physical: Option<NonZeroU64>,
    ) -> Result<MemoryLimitResolved, ResourceLimitError> {
        self.resolve_with_baselines(MemoryBaselines::explicit(
            total_physical,
            EnvironmentMemory::Unknown,
        ))
    }

    pub fn resolve_with_baselines(
        &self,
        baselines: MemoryBaselines,
    ) -> Result<MemoryLimitResolved, ResourceLimitError> {
        let available = baselines.physical.map(|baseline| baseline.value.get());
        let (hard_bytes, soft_bytes, baseline) = match self.0.as_ref() {
            MemoryLimitDeclaration::Unlimited => (
                available.ok_or(ResourceLimitError::MissingBaseline)?,
                None,
                baselines.physical,
            ),
            MemoryLimitDeclaration::Absolute { bytes } => (*bytes, None, None),
            MemoryLimitDeclaration::Relative { share, basis } => {
                let baseline = baselines.for_basis(*basis)?;
                let total = baseline.value.get();
                let bytes = ((total as f64) * share).ceil().max(1.0) as u64;
                (bytes.min(total), None, Some(baseline))
            }
            MemoryLimitDeclaration::Soft {
                soft_bytes,
                hard_bytes,
            } => {
                let hard = match (hard_bytes, available) {
                    (Some(hard), _) => *hard,
                    (None, Some(total)) => total,
                    (None, None) => return Err(ResourceLimitError::MissingBaseline),
                };
                if *soft_bytes > hard {
                    return Err(ResourceLimitError::ExceedsPhysicalMemory {
                        requested: *soft_bytes,
                        available: hard,
                    });
                }
                (
                    hard,
                    Some(*soft_bytes),
                    baselines.physical.filter(|_| hard_bytes.is_none()),
                )
            }
        };
        if let Some(available) = available {
            if hard_bytes > available {
                return Err(ResourceLimitError::ExceedsPhysicalMemory {
                    requested: hard_bytes,
                    available,
                });
            }
        }
        Ok(MemoryLimitResolved {
            declaration: self.clone(),
            hard_bytes,
            soft_bytes,
            baseline,
        })
    }
}

/// Public three-field read-only resource limit input with a user-facing constructor.
#[derive(Debug, Clone, PartialEq)]
pub struct ResourceLimitSet {
    /// Memory limit.
    pub memory: Option<MemoryLimit>,
    /// CPU limit.
    pub cpu: Option<CpuQuota>,
    /// Additional provider-specific annotations.
    pub annotations: JsonMap<String, JsonValue>,
}

impl ResourceLimitSet {
    /// Uses an empty map when annotations are omitted.
    pub fn new(memory: Option<MemoryLimit>, cpu: Option<CpuQuota>) -> Self {
        Self {
            memory,
            cpu,
            annotations: JsonMap::new(),
        }
    }

    /// Takes ownership of explicit annotations.
    pub fn with_annotations(
        memory: Option<MemoryLimit>,
        cpu: Option<CpuQuota>,
        annotations: JsonMap<String, JsonValue>,
    ) -> Self {
        Self {
            memory,
            cpu,
            annotations,
        }
    }
}

impl CpuQuota {
    pub fn declaration_json(&self) -> JsonValue {
        serde_json::json!(self.0.as_ref())
    }

    pub fn has_finite_bound(&self) -> bool {
        !matches!(self.0.as_ref(), CpuQuotaDeclaration::Unlimited)
    }

    /// Unrestricted CPU quota.
    pub fn unlimited() -> Self {
        Self(Arc::new(CpuQuotaDeclaration::Unlimited))
    }

    /// Fraction of the scheduler’s available parallel width. Enforces the specified range of 0.05 through 1.0.
    pub fn fraction(share: f64) -> Result<Self, ResourceLimitError> {
        if !share.is_finite() || !(0.05..=1.0).contains(&share) {
            return Err(ResourceLimitError::PercentageOutOfRange {
                min: 0.05,
                max: 1.0,
            });
        }
        Ok(Self(Arc::new(CpuQuotaDeclaration::Fraction(share))))
    }

    /// CPU quota in millicores.
    pub fn milli_cores(milli_cores: u32) -> Result<Self, ResourceLimitError> {
        if milli_cores == 0 {
            return Err(ResourceLimitError::ZeroOrNegative);
        }
        Ok(Self(Arc::new(CpuQuotaDeclaration::MilliCores(milli_cores))))
    }

    /// Fixed number of CPU cores.
    pub fn cores(cores: u16) -> Result<Self, ResourceLimitError> {
        if cores == 0 {
            return Err(ResourceLimitError::ZeroOrNegative);
        }
        Ok(Self(Arc::new(CpuQuotaDeclaration::FixedCores(cores))))
    }

    /// Computes the share and scheduler slots from the machine baseline.
    pub fn normalize(
        &self,
        logical_cores: u16,
        scheduler_parallelism: u16,
    ) -> Result<CpuQuotaNormalized, ResourceLimitError> {
        if logical_cores == 0 || scheduler_parallelism == 0 {
            return Err(ResourceLimitError::ZeroOrNegative);
        }
        let logical = f64::from(logical_cores);
        let requested_cores = match self.0.as_ref() {
            CpuQuotaDeclaration::Unlimited => logical,
            CpuQuotaDeclaration::Fraction(share) => {
                return Ok(CpuQuotaNormalized {
                    declaration: self.clone(),
                    scheduler_slots: (f64::from(scheduler_parallelism) * share).ceil() as u16,
                    share: *share,
                });
            }
            CpuQuotaDeclaration::MilliCores(value) => f64::from(*value) / 1000.0,
            CpuQuotaDeclaration::FixedCores(value) => f64::from(*value),
        };
        if requested_cores > logical {
            return Err(ResourceLimitError::SchedulingOverflow {
                requested: requested_cores.ceil().min(f64::from(u16::MAX)) as u16,
                available: logical_cores,
            });
        }
        let share = requested_cores / logical;
        let slots = (f64::from(scheduler_parallelism) * share).ceil().max(1.0);
        if slots > f64::from(scheduler_parallelism) {
            return Err(ResourceLimitError::SchedulingOverflow {
                requested: slots.min(f64::from(u16::MAX)) as u16,
                available: scheduler_parallelism,
            });
        }
        Ok(CpuQuotaNormalized {
            declaration: self.clone(),
            scheduler_slots: slots as u16,
            share,
        })
    }
}

/// Host facts captured once for all consumers of an execution.
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct ResourceBaselines {
    pub memory: MemoryBaselines,
    pub scheduler: Option<Baseline<u16>>,
    pub logical_cores: Option<u16>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedResourceLimits {
    pub memory: Option<MemoryLimitResolved>,
    pub cpu: Option<CpuQuotaNormalized>,
    pub scheduler: Option<Baseline<u16>>,
}

impl ResourceLimitSet {
    pub fn resolve(
        &self,
        baselines: ResourceBaselines,
    ) -> Result<ResolvedResourceLimits, (&'static str, ResourceLimitError)> {
        let memory = self
            .memory
            .as_ref()
            .map(|limit| limit.resolve_with_baselines(baselines.memory))
            .transpose()
            .map_err(|error| ("memory", error))?;
        let cpu = self
            .cpu
            .as_ref()
            .map(|quota| {
                let scheduler = baselines
                    .scheduler
                    .ok_or(ResourceLimitError::MissingBaseline)?;
                quota.normalize(
                    baselines.logical_cores.unwrap_or(scheduler.value),
                    scheduler.value,
                )
            })
            .transpose()
            .map_err(|error| ("cpu", error))?;
        Ok(ResolvedResourceLimits {
            memory,
            cpu,
            scheduler: baselines.scheduler,
        })
    }
}

impl ResolvedResourceLimits {
    pub fn audit(&self) -> JsonValue {
        serde_json::json!({
            "event": "execution.resource_limits",
            "memory": self.memory.as_ref().map(|limit| serde_json::json!({
                "declaration": limit.declaration.declaration_json(),
                "baseline": limit.baseline,
                "hard_bytes": limit.hard_bytes,
                "soft_bytes": limit.soft_bytes,
            })),
            "cpu": self.cpu.as_ref().map(|quota| serde_json::json!({
                "declaration": quota.declaration.declaration_json(),
                "baseline": self.scheduler,
                "scheduler_slots": quota.scheduler_slots,
                "share": quota.share,
            })),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentage_denominators_and_absolute_limits_are_distinct() {
        let gib = 1024 * 1024 * 1024;
        let physical = NonZeroU64::new(16 * gib);
        let container = Baseline {
            value: NonZeroU64::new(4 * gib).unwrap(),
            source: "container",
        };
        let baselines = MemoryBaselines::explicit(physical, EnvironmentMemory::Limited(container));
        let physical_limit = MemoryLimit::relative(0.25).unwrap();
        let environment_limit = MemoryLimit::relative_effective(0.25).unwrap();
        assert_eq!(
            physical_limit
                .resolve_with_baselines(baselines)
                .unwrap()
                .hard_bytes,
            4 * gib
        );
        let resolved = environment_limit.resolve_with_baselines(baselines).unwrap();
        assert_eq!(resolved.hard_bytes, gib);
        assert_eq!(resolved.baseline, Some(container));
        assert_eq!(
            environment_limit.resolve(physical),
            Err(ResourceLimitError::MissingBaseline)
        );
        assert_eq!(
            physical_limit.resolve(None),
            Err(ResourceLimitError::MissingBaseline)
        );
        assert_eq!(
            MemoryLimit::mebibytes(NonZeroU64::new(512).unwrap())
                .unwrap()
                .resolve(None)
                .unwrap()
                .hard_bytes,
            512 * 1024 * 1024
        );
    }

    #[test]
    fn scheduler_width_rounds_up_and_preserves_the_declared_share() {
        let limits = ResourceLimitSet::new(None, Some(CpuQuota::fraction(0.25).unwrap()));
        let resolved = limits
            .resolve(ResourceBaselines {
                logical_cores: Some(16),
                scheduler: Some(Baseline {
                    value: 6,
                    source: "scheduler",
                }),
                ..ResourceBaselines::default()
            })
            .unwrap();
        assert_eq!(resolved.cpu.as_ref().unwrap().scheduler_slots, 2);
        assert_eq!(resolved.audit()["cpu"]["baseline"]["value"], 6);
        assert_eq!(resolved.audit()["cpu"]["share"], 0.25);
        assert_eq!(
            limits.resolve(ResourceBaselines::default()),
            Err(("cpu", ResourceLimitError::MissingBaseline))
        );
    }
}
