//! Tracks value allocations and enforces limits without accessing the full machine or host state.
use super::{MirDiagnostic, MirValue, ResourceUsage};

pub(super) fn budget_error(dimension: &str) -> MirDiagnostic {
    MirDiagnostic::new(
        "execution.mir.budget_exhausted",
        format!("resource budget exhausted: {dimension}"),
    )
    .with_detail("resource", dimension)
}

pub(super) fn allocation_limit_error(limit: u64, observed: u64) -> MirDiagnostic {
    budget_error("allocation")
        .with_detail("limit", limit)
        .with_detail("observed", observed)
        .with_detail("unit", "bytes")
}

pub(super) fn allocate(
    usage: &mut ResourceUsage,
    max_bytes: u64,
    value: MirValue,
) -> Result<MirValue, MirDiagnostic> {
    charge_allocation(usage, max_bytes, value.estimated_bytes())?;
    Ok(value)
}

pub(super) fn charge_allocation(
    usage: &mut ResourceUsage,
    max_bytes: u64,
    bytes: u64,
) -> Result<(), MirDiagnostic> {
    let allocation_count = usage
        .allocation_count
        .checked_add(1)
        .ok_or_else(|| budget_error("allocation_count_overflow"))?;
    let allocation_bytes = usage
        .allocation_bytes
        .checked_add(bytes)
        .ok_or_else(|| budget_error("allocation_overflow"))?;
    if allocation_bytes > max_bytes {
        return Err(allocation_limit_error(max_bytes, allocation_bytes));
    }
    usage.allocation_count = allocation_count;
    usage.allocation_bytes = allocation_bytes;
    Ok(())
}
