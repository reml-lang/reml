//! Native resource limit carriers, validation, and fixed payload layouts.
use super::{
    dec_ref, reml_adt_new, reml_box_float, reml_box_i64, reml_foreign_owner_new,
    reml_foreign_owner_payload_for, reml_get_type_tag, reml_record_from, reml_result_err_payload,
    reml_result_ok_payload, reml_unbox_i64, Map_u002Eempty_map, REML_TAG_INT,
};
use reml_contracts::resource_limits::{Baseline, EnvironmentMemory, MemoryBaselines};
use std::ffi::c_void;

const CPU_QUOTA_HANDLE_MAGIC: u64 = 0x43505551554F5441; // "CPUQUOTA"
const MEMORY_LIMIT_HANDLE_MAGIC: u64 = 0x4D454D4C494D4954; // "MEMLIMIT"

#[repr(C)]
struct RuntimeCpuQuotaHandle {
    magic: u64,
    value: crate::runtime::std_concurrency_runtime::CpuQuota,
}

#[repr(C)]
struct RuntimeMemoryLimitHandle {
    magic: u64,
    value: crate::runtime::std_concurrency_runtime::MemoryLimit,
}

extern "C" fn release_cpu_quota_handle(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeCpuQuotaHandle) });
    }
}

fn cpu_quota_owner(value: crate::runtime::std_concurrency_runtime::CpuQuota) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeCpuQuotaHandle {
        magic: CPU_QUOTA_HANDLE_MAGIC,
        value,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_cpu_quota_handle as *mut c_void) }
}

fn cpu_quota_from_value(value: *mut c_void) -> Option<&'static RuntimeCpuQuotaHandle> {
    let payload =
        unsafe { reml_foreign_owner_payload_for(value, release_cpu_quota_handle as *mut c_void) };
    unsafe { payload.cast::<RuntimeCpuQuotaHandle>().as_ref() }
        .filter(|handle| handle.magic == CPU_QUOTA_HANDLE_MAGIC)
}

extern "C" fn release_memory_limit_handle(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut RuntimeMemoryLimitHandle) });
    }
}

fn memory_limit_owner(value: crate::runtime::std_concurrency_runtime::MemoryLimit) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeMemoryLimitHandle {
        magic: MEMORY_LIMIT_HANDLE_MAGIC,
        value,
    })) as *mut c_void;
    unsafe { reml_foreign_owner_new(payload, release_memory_limit_handle as *mut c_void) }
}

pub(super) fn memory_limit_from_value(
    value: *mut c_void,
) -> Option<&'static crate::runtime::std_concurrency_runtime::MemoryLimit> {
    let payload = unsafe {
        reml_foreign_owner_payload_for(value, release_memory_limit_handle as *mut c_void)
    };
    unsafe { payload.cast::<RuntimeMemoryLimitHandle>().as_ref() }
        .filter(|handle| handle.magic == MEMORY_LIMIT_HANDLE_MAGIC)
        .map(|handle| &handle.value)
}

/// Decodes a source record in structural field order.
pub(super) fn resource_limit_set_from_source_value(
    value: *mut c_void,
) -> Option<crate::runtime::std_concurrency_runtime::ResourceLimitSet> {
    let [annotations, cpu, memory]: [*mut c_void; 3] =
        unsafe { crate::p50_errors_record_fields(value, 3) }?
            .try_into()
            .ok()?;
    let cpu = if cpu.is_null() {
        None
    } else {
        Some(cpu_quota_from_value(cpu)?.value.clone())
    };
    let memory = if memory.is_null() {
        None
    } else {
        Some(memory_limit_from_value(memory)?.clone())
    };
    let annotations = unsafe { crate::collections_map_abi::runtime_map_entries(annotations) }?
        .into_iter()
        .map(|(key, value)| {
            let key = unsafe { crate::config_string_from_value(key) }.ok()??;
            let value = unsafe { crate::data_value_abi::runtime_json_from_value(value) }?;
            Some((key, value.as_serde().clone()))
        })
        .collect::<Option<_>>()?;
    Some(
        crate::runtime::std_concurrency_runtime::ResourceLimitSet::with_annotations(
            memory,
            cpu,
            annotations,
        ),
    )
}

unsafe fn resource_limit_error_value(
    error: &crate::runtime::std_concurrency_runtime::ResourceLimitError,
) -> *mut c_void {
    use crate::runtime::std_concurrency_runtime::ResourceLimitError;
    let (tag, payload) = match error {
        ResourceLimitError::ZeroOrNegative => (0, std::ptr::null_mut()),
        ResourceLimitError::PercentageOutOfRange { min, max } => (
            1,
            box_resource_pair([reml_box_float(*min), reml_box_float(*max)]),
        ),
        ResourceLimitError::MissingBaseline => (2, std::ptr::null_mut()),
        ResourceLimitError::ExceedsPhysicalMemory {
            requested,
            available,
        } => (
            3,
            box_resource_pair([
                reml_box_i64((*requested).min(i64::MAX as u64) as i64),
                reml_box_i64((*available).min(i64::MAX as u64) as i64),
            ]),
        ),
        ResourceLimitError::SchedulingOverflow {
            requested,
            available,
        } => (
            4,
            box_resource_pair([
                reml_box_i64(i64::from(*requested)),
                reml_box_i64(i64::from(*available)),
            ]),
        ),
    };
    let variant = reml_adt_new(tag, payload);
    if !payload.is_null() {
        dec_ref(payload);
    }
    variant
}

unsafe fn resource_limit_error_result(
    error: &crate::runtime::std_concurrency_runtime::ResourceLimitError,
) -> *mut c_void {
    unsafe { reml_result_err_payload(resource_limit_error_value(error)) }
}

fn bounded_u16(
    value: i64,
) -> Result<u16, crate::runtime::std_concurrency_runtime::ResourceLimitError> {
    use crate::runtime::std_concurrency_runtime::ResourceLimitError;
    if value <= 0 {
        return Err(ResourceLimitError::ZeroOrNegative);
    }
    u16::try_from(value).map_err(|_| ResourceLimitError::SchedulingOverflow {
        requested: u16::MAX,
        available: u16::MAX,
    })
}

#[export_name = "Resource_u002EMemoryLimit_u002Emebibytes"]
pub extern "C" fn reml_runtime_resource_memory_limit_mebibytes(mebibytes: i64) -> *mut c_void {
    unsafe { reml_box_i64(mebibytes) }
}

#[export_name = "Resource_u002ECpuQuota_u002Ecores"]
pub extern "C" fn reml_runtime_resource_cpu_quota_cores(cores: i64) -> *mut c_void {
    unsafe { reml_box_i64(cores) }
}

#[export_name = "reml_std_concurrency_resource_memory_limit_hard"]
pub extern "C" fn reml_std_concurrency_resource_memory_limit_hard(bytes: i64) -> *mut c_void {
    use crate::runtime::std_concurrency_runtime::{MemoryLimit, ResourceLimitError};
    let Some(bytes) = std::num::NonZeroU64::new(u64::try_from(bytes).unwrap_or_default()) else {
        return unsafe { resource_limit_error_result(&ResourceLimitError::ZeroOrNegative) };
    };
    unsafe { reml_result_ok_payload(memory_limit_owner(MemoryLimit::hard(bytes))) }
}

#[export_name = "reml_std_concurrency_resource_memory_limit_mebibytes"]
pub extern "C" fn reml_std_concurrency_resource_memory_limit_mebibytes(
    mebibytes: i64,
) -> *mut c_void {
    use crate::runtime::std_concurrency_runtime::{MemoryLimit, ResourceLimitError};
    let Some(mebibytes) = std::num::NonZeroU64::new(u64::try_from(mebibytes).unwrap_or_default())
    else {
        return unsafe { resource_limit_error_result(&ResourceLimitError::ZeroOrNegative) };
    };
    match MemoryLimit::mebibytes(mebibytes) {
        Ok(limit) => unsafe { reml_result_ok_payload(memory_limit_owner(limit)) },
        Err(error) => unsafe { resource_limit_error_result(&error) },
    }
}

#[export_name = "reml_std_concurrency_resource_memory_limit_relative"]
pub extern "C" fn reml_std_concurrency_resource_memory_limit_relative(
    percent_of_physical: f64,
) -> *mut c_void {
    match crate::runtime::std_concurrency_runtime::MemoryLimit::relative(percent_of_physical) {
        Ok(limit) => unsafe { reml_result_ok_payload(memory_limit_owner(limit)) },
        Err(error) => unsafe { resource_limit_error_result(&error) },
    }
}

#[export_name = "reml_std_concurrency_resource_memory_limit_relative_effective"]
pub extern "C" fn reml_std_concurrency_resource_memory_limit_relative_effective(
    percent_of_effective: f64,
) -> *mut c_void {
    match crate::runtime::std_concurrency_runtime::MemoryLimit::relative_effective(
        percent_of_effective,
    ) {
        Ok(limit) => unsafe { reml_result_ok_payload(memory_limit_owner(limit)) },
        Err(error) => unsafe { resource_limit_error_result(&error) },
    }
}

#[export_name = "reml_std_concurrency_resource_memory_limit_resolve"]
pub extern "C" fn reml_std_concurrency_resource_memory_limit_resolve(
    limit: *mut c_void,
    total_physical: *mut c_void,
) -> *mut c_void {
    resolve_memory(limit, total_physical, EnvironmentMemory::Unknown)
}

#[export_name = "reml_std_concurrency_resource_memory_limit_resolve_with_environment"]
pub extern "C" fn reml_std_concurrency_resource_memory_limit_resolve_with_environment(
    limit: *mut c_void,
    total_physical: *mut c_void,
    environment_limit: *mut c_void,
) -> *mut c_void {
    let environment = match positive_memory_option(environment_limit) {
        Ok(None) => EnvironmentMemory::Unbounded,
        Ok(Some(value)) => EnvironmentMemory::Limited(Baseline {
            value,
            source: "explicit_environment_bytes",
        }),
        Err(error) => return unsafe { resource_limit_error_result(&error) },
    };
    resolve_memory(limit, total_physical, environment)
}

fn resolve_memory(
    limit: *mut c_void,
    total_physical: *mut c_void,
    environment: EnvironmentMemory,
) -> *mut c_void {
    use crate::runtime::std_concurrency_runtime::ResourceLimitError;
    let Some(limit_handle) = memory_limit_from_value(limit) else {
        return unsafe { resource_limit_error_result(&ResourceLimitError::ZeroOrNegative) };
    };
    let total_physical = match positive_memory_option(total_physical) {
        Ok(value) => value,
        Err(error) => return unsafe { resource_limit_error_result(&error) },
    };
    match limit_handle
        .resolve_with_baselines(MemoryBaselines::explicit(total_physical, environment))
    {
        Ok(resolved) if resolved.hard_bytes <= i64::MAX as u64 => unsafe {
            box_resolved_memory(limit, resolved)
        },
        Ok(resolved) => unsafe {
            resource_limit_error_result(&ResourceLimitError::ExceedsPhysicalMemory {
                requested: resolved.hard_bytes,
                available: i64::MAX as u64,
            })
        },
        Err(error) => unsafe { resource_limit_error_result(&error) },
    }
}

#[export_name = "reml_std_concurrency_resource_cpu_quota_cores"]
pub extern "C" fn reml_std_concurrency_resource_cpu_quota_cores(cores: i64) -> *mut c_void {
    use crate::runtime::std_concurrency_runtime::CpuQuota;
    let cores = match bounded_u16(cores) {
        Ok(cores) => cores,
        Err(error) => return unsafe { resource_limit_error_result(&error) },
    };
    match CpuQuota::cores(cores) {
        Ok(quota) => unsafe { reml_result_ok_payload(cpu_quota_owner(quota)) },
        Err(error) => unsafe { resource_limit_error_result(&error) },
    }
}

#[export_name = "reml_std_concurrency_resource_cpu_quota_fraction"]
pub extern "C" fn reml_std_concurrency_resource_cpu_quota_fraction(share: f64) -> *mut c_void {
    match crate::runtime::std_concurrency_runtime::CpuQuota::fraction(share) {
        Ok(quota) => unsafe { reml_result_ok_payload(cpu_quota_owner(quota)) },
        Err(error) => unsafe { resource_limit_error_result(&error) },
    }
}

#[export_name = "reml_std_concurrency_resource_cpu_quota_milli_cores"]
pub extern "C" fn reml_std_concurrency_resource_cpu_quota_milli_cores(
    milli_cores: i64,
) -> *mut c_void {
    use crate::runtime::std_concurrency_runtime::{CpuQuota, ResourceLimitError};
    let milli_cores = match u32::try_from(milli_cores) {
        Ok(value) if value > 0 => value,
        _ => return unsafe { resource_limit_error_result(&ResourceLimitError::ZeroOrNegative) },
    };
    match CpuQuota::milli_cores(milli_cores) {
        Ok(quota) => unsafe { reml_result_ok_payload(cpu_quota_owner(quota)) },
        Err(error) => unsafe { resource_limit_error_result(&error) },
    }
}

#[export_name = "reml_std_concurrency_resource_cpu_quota_normalize"]
pub extern "C" fn reml_std_concurrency_resource_cpu_quota_normalize(
    quota: *mut c_void,
    logical_cores: i64,
    scheduler_parallelism: i64,
) -> *mut c_void {
    use crate::runtime::std_concurrency_runtime::ResourceLimitError;
    let Some(quota_handle) = cpu_quota_from_value(quota) else {
        return unsafe { resource_limit_error_result(&ResourceLimitError::ZeroOrNegative) };
    };
    let logical_cores = match bounded_u16(logical_cores) {
        Ok(value) => value,
        Err(error) => return unsafe { resource_limit_error_result(&error) },
    };
    let scheduler_parallelism = match bounded_u16(scheduler_parallelism) {
        Ok(value) => value,
        Err(error) => return unsafe { resource_limit_error_result(&error) },
    };
    match quota_handle
        .value
        .normalize(logical_cores, scheduler_parallelism)
    {
        Ok(normalized) => unsafe { box_normalized_quota(quota, normalized) },
        Err(error) => unsafe { resource_limit_error_result(&error) },
    }
}

#[export_name = "ResourceLimitSet_u002Enew"]
pub extern "C" fn reml_runtime_resource_limit_set_new(
    memory_limit: *mut c_void,
    cpu_quota: *mut c_void,
) -> *mut c_void {
    let annotations = unsafe { Map_u002Eempty_map() };
    let mut fields = [memory_limit, cpu_quota, annotations];
    let result = unsafe { reml_record_from(fields.len() as i64, fields.as_mut_ptr()) };
    unsafe { dec_ref(annotations) };
    result
}

#[export_name = "reml_std_concurrency_resource_resource_limit_set_new"]
pub extern "C" fn reml_std_concurrency_resource_resource_limit_set_new(
    memory_limit: *mut c_void,
    cpu_quota: *mut c_void,
) -> *mut c_void {
    if (!memory_limit.is_null() && memory_limit_from_value(memory_limit).is_none())
        || (!cpu_quota.is_null() && cpu_quota_from_value(cpu_quota).is_none())
    {
        return std::ptr::null_mut();
    }
    reml_runtime_resource_limit_set_new(memory_limit, cpu_quota)
}

unsafe fn box_resource_pair(mut fields: [*mut c_void; 2]) -> *mut c_void {
    let payload = reml_record_from(2, fields.as_mut_ptr());
    for field in fields {
        dec_ref(field);
    }
    payload
}

fn positive_memory_option(
    total_physical: *mut c_void,
) -> Result<Option<std::num::NonZeroU64>, crate::runtime::std_concurrency_runtime::ResourceLimitError>
{
    use crate::runtime::std_concurrency_runtime::ResourceLimitError;
    let total_physical = if total_physical.is_null() {
        None
    } else if unsafe { reml_get_type_tag(total_physical) } == REML_TAG_INT {
        let value = unsafe { reml_unbox_i64(total_physical) };
        match std::num::NonZeroU64::new(u64::try_from(value).unwrap_or_default()) {
            Some(value) => Some(value),
            None => return Err(ResourceLimitError::ZeroOrNegative),
        }
    } else {
        return Err(ResourceLimitError::ZeroOrNegative);
    };
    Ok(total_physical)
}

unsafe fn box_resolved_memory(
    limit: *mut c_void,
    resolved: crate::runtime::std_concurrency_runtime::MemoryLimitResolved,
) -> *mut c_void {
    let hard = reml_box_i64(resolved.hard_bytes as i64);
    let soft = resolved
        .soft_bytes
        .filter(|value| *value <= i64::MAX as u64)
        .map(|value| reml_box_i64(value as i64))
        .unwrap_or(std::ptr::null_mut());
    let mut fields = [limit, hard, soft];
    let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
    dec_ref(hard);
    if !soft.is_null() {
        dec_ref(soft);
    }
    reml_result_ok_payload(record)
}

unsafe fn box_normalized_quota(
    quota: *mut c_void,
    normalized: crate::runtime::std_concurrency_runtime::CpuQuotaNormalized,
) -> *mut c_void {
    let mut fields = [
        quota,
        reml_box_i64(i64::from(normalized.scheduler_slots)),
        reml_box_float(normalized.share),
    ];
    let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
    dec_ref(fields[1]);
    dec_ref(fields[2]);
    reml_result_ok_payload(record)
}

#[cfg(all(test, not(feature = "metrics")))]
pub(super) fn cpu_quota_valid(value: *mut c_void) -> bool {
    cpu_quota_from_value(value).is_some()
}

#[cfg(test)]
mod resource_boundary_tests {
    use super::*;
    use crate::runtime::std_concurrency_runtime::ResourceLimitError;
    use crate::{net_field_ptr, reml_adt_payload, reml_is_ctor_tag};

    #[test]
    fn resource_errors_preserve_five_tags_payload_clamping_and_field_order() {
        for (error, tag) in [
            (ResourceLimitError::ZeroOrNegative, 0),
            (ResourceLimitError::MissingBaseline, 2),
        ] {
            let value = unsafe { resource_limit_error_value(&error) };
            assert!(unsafe { reml_is_ctor_tag(value, tag) });
            assert!(unsafe { reml_adt_payload(value) }.is_null());
            unsafe { dec_ref(value) };
        }
        let percentage = unsafe {
            resource_limit_error_value(&ResourceLimitError::PercentageOutOfRange {
                min: 1.0,
                max: 100.0,
            })
        };
        assert!(unsafe { reml_is_ctor_tag(percentage, 1) });
        let payload = unsafe { reml_adt_payload(percentage) };
        assert_eq!(
            unsafe { crate::reml_unbox_float(net_field_ptr(payload, 0)) },
            1.0
        );
        assert_eq!(
            unsafe { crate::reml_unbox_float(net_field_ptr(payload, 1)) },
            100.0
        );
        unsafe { dec_ref(percentage) };
        for (error, tag, requested, available) in [
            (
                ResourceLimitError::ExceedsPhysicalMemory {
                    requested: u64::MAX,
                    available: 7,
                },
                3,
                i64::MAX,
                7,
            ),
            (
                ResourceLimitError::SchedulingOverflow {
                    requested: 9,
                    available: 3,
                },
                4,
                9,
                3,
            ),
        ] {
            let value = unsafe { resource_limit_error_value(&error) };
            assert!(unsafe { reml_is_ctor_tag(value, tag) });
            let payload = unsafe { reml_adt_payload(value) };
            assert_eq!(
                unsafe { reml_unbox_i64(net_field_ptr(payload, 0)) },
                requested
            );
            assert_eq!(
                unsafe { reml_unbox_i64(net_field_ptr(payload, 1)) },
                available
            );
            unsafe { dec_ref(value) };
        }
    }

    #[test]
    fn resource_resolution_checks_baseline_and_normalization_errors_in_order() {
        let limit_result = reml_std_concurrency_resource_memory_limit_hard(16);
        let limit = unsafe { reml_adt_payload(limit_result) };
        let invalid = unsafe { crate::reml_box_bool(1) };
        let rejected = reml_std_concurrency_resource_memory_limit_resolve(limit, invalid);
        assert!(unsafe { reml_is_ctor_tag(rejected, 1) });
        assert!(unsafe { reml_is_ctor_tag(reml_adt_payload(rejected), 0) });
        let resolved =
            reml_std_concurrency_resource_memory_limit_resolve(limit, std::ptr::null_mut());
        let record = unsafe { reml_adt_payload(resolved) };
        assert_eq!(unsafe { reml_unbox_i64(net_field_ptr(record, 1)) }, 16);
        assert_eq!(net_field_ptr(record, 0), limit);
        let quota_result = reml_std_concurrency_resource_cpu_quota_cores(1);
        let quota = unsafe { reml_adt_payload(quota_result) };
        let overflow =
            reml_std_concurrency_resource_cpu_quota_normalize(quota, i64::from(u16::MAX) + 1, 0);
        assert!(unsafe { reml_is_ctor_tag(reml_adt_payload(overflow), 4) });
        let missing = reml_std_concurrency_resource_cpu_quota_normalize(
            std::ptr::null_mut(),
            i64::from(u16::MAX) + 1,
            0,
        );
        assert!(unsafe { reml_is_ctor_tag(reml_adt_payload(missing), 0) });
        unsafe {
            dec_ref(invalid);
            dec_ref(rejected);
            dec_ref(resolved);
            dec_ref(limit_result);
            dec_ref(overflow);
            dec_ref(missing);
            dec_ref(quota_result);
        }
    }
}
