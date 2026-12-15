//! Typed Arc registration, opaque ownership, and lifecycle ABI for schemas.
use super::config_witness_abi::{runtime_config_witness_equal, runtime_config_witness_retain};
use super::schema_patch_abi::runtime_schema_from_descriptor;
use super::{
    config_string_from_value, dec_ref, inc_ref, reml_foreign_owner_new, reml_foreign_owner_payload,
    reml_foreign_owner_payload_for, reml_get_type_tag, REML_TAG_FOREIGN_OWNER, REML_TAG_STRING,
};
use once_cell::sync::Lazy;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};

pub(super) type RuntimeConfigEncodeCallback = unsafe fn(*mut c_void) -> *mut c_void;
pub(super) type RuntimeConfigDecodeCallback = unsafe fn(*mut c_void) -> *mut c_void;
pub(super) type RuntimeConfigEqualCallback = unsafe fn(*mut c_void, *mut c_void) -> bool;
pub(super) type RuntimeConfigApplyCallback = unsafe fn(*mut c_void) -> *mut c_void;

#[derive(Debug)]
pub(super) struct RuntimeConfigSchemaWitness {
    type_id: AtomicU64,
    pub(super) encode: RuntimeConfigEncodeCallback,
    pub(super) decode: RuntimeConfigDecodeCallback,
    pub(super) equal: RuntimeConfigEqualCallback,
    pub(super) apply: RuntimeConfigApplyCallback,
}

impl Default for RuntimeConfigSchemaWitness {
    fn default() -> Self {
        Self {
            type_id: AtomicU64::new(0),
            encode: runtime_config_witness_retain,
            decode: runtime_config_witness_retain,
            equal: runtime_config_witness_equal,
            apply: runtime_config_witness_retain,
        }
    }
}

impl RuntimeConfigSchemaWitness {
    pub(super) fn bind(&self, type_id: u64) -> bool {
        type_id != 0
            && match self
                .type_id
                .compare_exchange(0, type_id, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => true,
                Err(bound) => bound == type_id,
            }
    }
}

#[repr(C)]
#[derive(Debug)]
pub(super) struct RuntimeSchemaHandle {
    pub(super) value: crate::data::Schema,
    pub(super) config_witness: RuntimeConfigSchemaWitness,
}

impl RuntimeSchemaHandle {
    pub(super) fn new(value: crate::data::Schema) -> Self {
        Self {
            value,
            config_witness: RuntimeConfigSchemaWitness::default(),
        }
    }
}

pub(super) const RUNTIME_SCHEMA_BUILDER_MAGIC: u64 = 0x5245_4D4C_5342_5631;

#[repr(C)]
pub(super) struct RuntimeSchemaBuilderHandle {
    pub(super) magic: u64,
    pub(super) value: Option<crate::data::Schema>,
}

const RUNTIME_SCHEMA_RESULT_OWNER_MAGIC: u64 = 0x5245_4D4C_5352_5631;
pub(super) const RUNTIME_COLUMN_STATS_RESULT_OWNER_MAGIC: u64 = 0x5245_4D4C_4353_5631;

#[repr(C)]
struct RuntimeSchemaResultOwner {
    pub(super) magic: u64,
    pub(super) inner: *mut c_void,
}

#[repr(C)]
pub(super) struct RuntimeColumnStatsResultOwner {
    pub(super) magic: u64,
    pub(super) inner: *mut c_void,
}

#[repr(C)]
#[derive(Debug)]
pub(super) struct RuntimeSchemaVersionHandle {
    pub(super) value: crate::data::SchemaVersion,
}

#[repr(C)]
#[derive(Debug)]
pub(super) struct RuntimeCompatibilityResultHandle {
    pub(super) value: crate::data::schema::CompatibilityResult,
}

#[repr(C)]
#[derive(Debug)]
pub(super) struct RuntimeColumnStatsHandle {
    pub(super) value: crate::data::quality_stats::ColumnStats,
}

#[repr(C)]
#[derive(Debug, Clone)]
pub(super) struct RuntimeSchemaPatchHandle {
    pub(super) operation: RuntimeSchemaPatchOperation,
}

#[derive(Debug, Clone)]
pub(super) enum RuntimeSchemaPatchOperation {
    Identity,
    Combine {
        left: Box<RuntimeSchemaPatchHandle>,
        right: Box<RuntimeSchemaPatchHandle>,
    },
    SetRequired {
        field_name: String,
        required: bool,
    },
    ReplaceFieldType {
        field_name: String,
        next_type: PatchFieldType,
    },
    SetDescription {
        field_name: String,
        description: Option<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PatchFieldType {
    Int,
    String,
}

impl PatchFieldType {
    pub(super) fn schema_type(self) -> crate::data::SchemaDataType {
        match self {
            Self::Int => crate::data::SchemaDataType::Integer,
            Self::String => crate::data::SchemaDataType::String,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Int => "Int",
            Self::String => "String",
        }
    }
}

pub(super) static RUNTIME_SCHEMA_HANDLES: Lazy<Mutex<BTreeSet<usize>>> =
    Lazy::new(|| Mutex::new(BTreeSet::new()));
pub(super) static RUNTIME_SCHEMA_PATCH_HANDLES: Lazy<Mutex<BTreeSet<usize>>> =
    Lazy::new(|| Mutex::new(BTreeSet::new()));
static RUNTIME_SCHEMA_PATCH_RESULT_OWNERS: Lazy<
    Mutex<BTreeMap<usize, Arc<RuntimeSchemaPatchHandle>>>,
> = Lazy::new(|| Mutex::new(BTreeMap::new()));
pub(super) static RUNTIME_SCHEMA_VERSION_HANDLES: Lazy<Mutex<BTreeSet<usize>>> =
    Lazy::new(|| Mutex::new(BTreeSet::new()));
pub(super) static RUNTIME_COMPATIBILITY_RESULT_HANDLES: Lazy<Mutex<BTreeSet<usize>>> =
    Lazy::new(|| Mutex::new(BTreeSet::new()));
pub(super) static RUNTIME_COLUMN_STATS_HANDLES: Lazy<Mutex<BTreeSet<usize>>> =
    Lazy::new(|| Mutex::new(BTreeSet::new()));
static RUNTIME_SCHEMA_RELEASED_HANDLES: Lazy<Mutex<BTreeSet<usize>>> =
    Lazy::new(|| Mutex::new(BTreeSet::new()));
static RUNTIME_SCHEMA_PATCH_RELEASED_HANDLES: Lazy<Mutex<BTreeSet<usize>>> =
    Lazy::new(|| Mutex::new(BTreeSet::new()));

pub(super) fn runtime_registered_arc_into_ptr<T>(
    value: T,
    registry: &Lazy<Mutex<BTreeSet<usize>>>,
) -> *mut c_void {
    let handle = Arc::into_raw(Arc::new(value)).cast_mut().cast::<c_void>();
    registry.lock().unwrap().insert(handle as usize);
    handle
}

pub(super) fn runtime_schema_into_ptr(value: RuntimeSchemaHandle) -> *mut c_void {
    let handle = runtime_registered_arc_into_ptr(value, &RUNTIME_SCHEMA_HANDLES);
    RUNTIME_SCHEMA_RELEASED_HANDLES
        .lock()
        .unwrap()
        .remove(&(handle as usize));
    handle
}

pub(super) fn runtime_schema_patch_into_ptr(value: RuntimeSchemaPatchHandle) -> *mut c_void {
    let handle = runtime_registered_arc_into_ptr(value, &RUNTIME_SCHEMA_PATCH_HANDLES);
    RUNTIME_SCHEMA_PATCH_RELEASED_HANDLES
        .lock()
        .unwrap()
        .remove(&(handle as usize));
    handle
}

extern "C" fn release_schema_patch_result_owner(payload: *mut c_void) {
    if !payload.is_null() {
        let owner = unsafe { Box::from_raw(payload.cast::<usize>()) };
        RUNTIME_SCHEMA_PATCH_RESULT_OWNERS
            .lock()
            .unwrap()
            .remove(&*owner);
    }
}

pub(super) fn runtime_schema_patch_result_owner(patch: RuntimeSchemaPatchHandle) -> *mut c_void {
    let key = Box::into_raw(Box::new(0_usize));
    let owner = unsafe {
        reml_foreign_owner_new(key.cast(), release_schema_patch_result_owner as *mut c_void)
    };
    if owner.is_null() {
        release_schema_patch_result_owner(key.cast());
        return owner;
    }
    unsafe { key.write(owner as usize) };
    RUNTIME_SCHEMA_PATCH_RESULT_OWNERS
        .lock()
        .unwrap()
        .insert(owner as usize, Arc::new(patch));
    owner
}

pub(super) fn runtime_schema_version_into_ptr(value: crate::data::SchemaVersion) -> *mut c_void {
    runtime_registered_arc_into_ptr(
        RuntimeSchemaVersionHandle { value },
        &RUNTIME_SCHEMA_VERSION_HANDLES,
    )
}

extern "C" fn release_schema_version_payload(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload.cast::<crate::data::SchemaVersion>()) });
    }
}

pub(super) fn runtime_schema_version_box(value: crate::data::SchemaVersion) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast();
    let owner =
        unsafe { reml_foreign_owner_new(payload, release_schema_version_payload as *mut c_void) };
    if owner.is_null() {
        release_schema_version_payload(payload);
    }
    owner
}

pub(super) unsafe fn runtime_schema_version_from_box(
    value: *mut c_void,
) -> Option<crate::data::SchemaVersion> {
    let payload = unsafe {
        reml_foreign_owner_payload_for(value, release_schema_version_payload as *mut c_void)
    }
    .cast::<crate::data::SchemaVersion>();
    unsafe { payload.as_ref() }.cloned()
}

pub(super) fn runtime_compatibility_result_into_ptr(
    value: crate::data::schema::CompatibilityResult,
) -> *mut c_void {
    runtime_registered_arc_into_ptr(
        RuntimeCompatibilityResultHandle { value },
        &RUNTIME_COMPATIBILITY_RESULT_HANDLES,
    )
}

pub(super) unsafe fn runtime_registered_arc_clone<T>(
    value: *mut c_void,
    registry: &Lazy<Mutex<BTreeSet<usize>>>,
) -> Option<Arc<T>> {
    if value.is_null() {
        return None;
    }
    let handles = registry.lock().unwrap();
    if !handles.contains(&(value as usize)) {
        return None;
    }
    unsafe { Arc::increment_strong_count(value as *const T) };
    drop(handles);
    Some(unsafe { Arc::from_raw(value as *const T) })
}

unsafe fn runtime_schema_result_inner(value: *mut c_void) -> Option<*mut c_void> {
    if value.is_null() || unsafe { reml_get_type_tag(value) } != REML_TAG_FOREIGN_OWNER {
        return None;
    }
    let payload = unsafe { reml_foreign_owner_payload(value) } as *const RuntimeSchemaResultOwner;
    if payload.is_null() || unsafe { (*payload).magic } != RUNTIME_SCHEMA_RESULT_OWNER_MAGIC {
        return None;
    }
    Some(unsafe { (*payload).inner })
}

pub(super) unsafe fn runtime_schema_arc_clone(
    value: *mut c_void,
) -> Option<Arc<RuntimeSchemaHandle>> {
    if let Some(handle) = unsafe {
        runtime_registered_arc_clone::<RuntimeSchemaHandle>(value, &RUNTIME_SCHEMA_HANDLES)
    } {
        return Some(handle);
    }
    let inner = unsafe { runtime_schema_result_inner(value) }?;
    unsafe { runtime_registered_arc_clone::<RuntimeSchemaHandle>(inner, &RUNTIME_SCHEMA_HANDLES) }
}

extern "C" fn release_runtime_schema_result_owner(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let payload = unsafe { Box::from_raw(payload as *mut RuntimeSchemaResultOwner) };
    unsafe {
        runtime_registered_arc_release::<RuntimeSchemaHandle>(
            payload.inner,
            &RUNTIME_SCHEMA_HANDLES,
        );
    }
}

pub(super) fn runtime_schema_result_owner(inner: *mut c_void) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeSchemaResultOwner {
        magic: RUNTIME_SCHEMA_RESULT_OWNER_MAGIC,
        inner,
    })) as *mut c_void;
    let owner = unsafe {
        reml_foreign_owner_new(payload, release_runtime_schema_result_owner as *mut c_void)
    };
    if owner.is_null() {
        release_runtime_schema_result_owner(payload);
    }
    owner
}

extern "C" fn release_runtime_column_stats_result_owner(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let payload = unsafe { Box::from_raw(payload as *mut RuntimeColumnStatsResultOwner) };
    if payload.magic == RUNTIME_COLUMN_STATS_RESULT_OWNER_MAGIC {
        unsafe {
            runtime_registered_arc_release::<RuntimeColumnStatsHandle>(
                payload.inner,
                &RUNTIME_COLUMN_STATS_HANDLES,
            );
        }
    }
}

pub(super) fn runtime_column_stats_result_owner(inner: *mut c_void) -> *mut c_void {
    let payload = Box::into_raw(Box::new(RuntimeColumnStatsResultOwner {
        magic: RUNTIME_COLUMN_STATS_RESULT_OWNER_MAGIC,
        inner,
    })) as *mut c_void;
    let owner = unsafe {
        reml_foreign_owner_new(
            payload,
            release_runtime_column_stats_result_owner as *mut c_void,
        )
    };
    if owner.is_null() {
        release_runtime_column_stats_result_owner(payload);
    }
    owner
}

unsafe fn runtime_registered_arc_retain<T>(
    value: *mut c_void,
    registry: &Lazy<Mutex<BTreeSet<usize>>>,
) -> bool {
    if value.is_null() {
        return false;
    }
    let handles = registry.lock().unwrap();
    if !handles.contains(&(value as usize)) {
        return false;
    }
    unsafe { Arc::increment_strong_count(value as *const T) };
    drop(handles);
    true
}

pub(super) unsafe fn runtime_registered_arc_release<T>(
    value: *mut c_void,
    registry: &Lazy<Mutex<BTreeSet<usize>>>,
) -> bool {
    if value.is_null() {
        return false;
    }
    let mut handles = registry.lock().unwrap();
    if !handles.contains(&(value as usize)) {
        return false;
    }
    let handle = std::mem::ManuallyDrop::new(unsafe { Arc::from_raw(value as *const T) });
    if Arc::strong_count(&handle) == 1 {
        handles.remove(&(value as usize));
    }
    unsafe { Arc::decrement_strong_count(value as *const T) };
    true
}

pub(super) unsafe fn migration_schema_from_value(
    value: *mut c_void,
) -> Result<crate::data::Schema, String> {
    if let Some(handle) = unsafe {
        runtime_registered_arc_clone::<RuntimeSchemaHandle>(value, &RUNTIME_SCHEMA_HANDLES)
    } {
        return Ok(handle.value.clone());
    }
    if value.is_null()
        || RUNTIME_SCHEMA_RELEASED_HANDLES
            .lock()
            .unwrap()
            .contains(&(value as usize))
        || RUNTIME_SCHEMA_PATCH_HANDLES
            .lock()
            .unwrap()
            .contains(&(value as usize))
        || RUNTIME_SCHEMA_PATCH_RELEASED_HANDLES
            .lock()
            .unwrap()
            .contains(&(value as usize))
    {
        return Err("schema handle is null, stale, or has the wrong type".into());
    }
    if unsafe { reml_get_type_tag(value) } == REML_TAG_STRING {
        let name = unsafe { config_string_from_value(value) }?
            .ok_or_else(|| "schema compatibility descriptor is null".to_string())?;
        return Ok(runtime_schema_from_descriptor(&name));
    }
    Err("schema handle is null, stale, or has the wrong type".into())
}

pub(super) unsafe fn runtime_schema_patch_from_value(
    value: *mut c_void,
) -> Result<Arc<RuntimeSchemaPatchHandle>, String> {
    unsafe { runtime_schema_patch_arc_clone(value) }
        .ok_or_else(|| "schema patch handle is null, stale, or has the wrong type".to_string())
}

#[export_name = "reml_std_encode_schema_retain_v1"]
pub extern "C" fn reml_runtime_data_schema_retain(value: *mut c_void) {
    if unsafe { runtime_schema_result_inner(value) }.is_some() {
        unsafe { inc_ref(value) };
        return;
    }
    unsafe {
        runtime_registered_arc_retain::<RuntimeSchemaHandle>(value, &RUNTIME_SCHEMA_HANDLES);
    }
}

#[export_name = "reml_std_encode_schema_release_v1"]
pub extern "C" fn reml_runtime_data_schema_release(value: *mut c_void) {
    if unsafe { runtime_schema_result_inner(value) }.is_some() {
        unsafe { dec_ref(value) };
        return;
    }
    unsafe {
        runtime_registered_arc_release::<RuntimeSchemaHandle>(value, &RUNTIME_SCHEMA_HANDLES);
    }
    remember_released_handle(
        value,
        &RUNTIME_SCHEMA_HANDLES,
        &RUNTIME_SCHEMA_RELEASED_HANDLES,
    );
}

#[export_name = "reml_std_encode_patch_retain_v1"]
pub extern "C" fn reml_runtime_data_patch_retain(value: *mut c_void) {
    if RUNTIME_SCHEMA_PATCH_RESULT_OWNERS
        .lock()
        .unwrap()
        .contains_key(&(value as usize))
    {
        unsafe { inc_ref(value) };
        return;
    }
    unsafe {
        runtime_registered_arc_retain::<RuntimeSchemaPatchHandle>(
            value,
            &RUNTIME_SCHEMA_PATCH_HANDLES,
        );
    }
}

#[export_name = "reml_std_encode_patch_release_v1"]
pub extern "C" fn reml_runtime_data_patch_release(value: *mut c_void) {
    if RUNTIME_SCHEMA_PATCH_RESULT_OWNERS
        .lock()
        .unwrap()
        .contains_key(&(value as usize))
    {
        unsafe { dec_ref(value) };
        return;
    }
    unsafe {
        runtime_registered_arc_release::<RuntimeSchemaPatchHandle>(
            value,
            &RUNTIME_SCHEMA_PATCH_HANDLES,
        );
    }
    remember_released_handle(
        value,
        &RUNTIME_SCHEMA_PATCH_HANDLES,
        &RUNTIME_SCHEMA_PATCH_RELEASED_HANDLES,
    );
}

#[export_name = "reml_std_encode_column_stats_retain_v1"]
pub extern "C" fn reml_runtime_column_stats_retain(value: *mut c_void) {
    unsafe {
        runtime_registered_arc_retain::<RuntimeColumnStatsHandle>(
            value,
            &RUNTIME_COLUMN_STATS_HANDLES,
        );
    }
}

#[export_name = "reml_std_encode_column_stats_release_v1"]
pub extern "C" fn reml_runtime_column_stats_release(value: *mut c_void) {
    unsafe {
        runtime_registered_arc_release::<RuntimeColumnStatsHandle>(
            value,
            &RUNTIME_COLUMN_STATS_HANDLES,
        );
    }
}

#[export_name = "reml_std_encode_schema_version_retain_v1"]
pub extern "C" fn reml_runtime_schema_version_retain(value: *mut c_void) {
    unsafe {
        runtime_registered_arc_retain::<RuntimeSchemaVersionHandle>(
            value,
            &RUNTIME_SCHEMA_VERSION_HANDLES,
        );
    }
}

#[export_name = "reml_std_encode_schema_version_release_v1"]
pub extern "C" fn reml_runtime_schema_version_release(value: *mut c_void) {
    unsafe {
        runtime_registered_arc_release::<RuntimeSchemaVersionHandle>(
            value,
            &RUNTIME_SCHEMA_VERSION_HANDLES,
        );
    }
}

#[export_name = "reml_std_encode_compatibility_result_retain_v1"]
pub extern "C" fn reml_runtime_compatibility_result_retain(value: *mut c_void) {
    unsafe {
        runtime_registered_arc_retain::<RuntimeCompatibilityResultHandle>(
            value,
            &RUNTIME_COMPATIBILITY_RESULT_HANDLES,
        );
    }
}

#[export_name = "reml_std_encode_compatibility_result_release_v1"]
pub extern "C" fn reml_runtime_compatibility_result_release(value: *mut c_void) {
    unsafe {
        runtime_registered_arc_release::<RuntimeCompatibilityResultHandle>(
            value,
            &RUNTIME_COMPATIBILITY_RESULT_HANDLES,
        );
    }
}

pub(super) unsafe fn runtime_schema_version_arc_clone(
    value: *mut c_void,
) -> Option<Arc<RuntimeSchemaVersionHandle>> {
    unsafe {
        runtime_registered_arc_clone::<RuntimeSchemaVersionHandle>(
            value,
            &RUNTIME_SCHEMA_VERSION_HANDLES,
        )
    }
}

pub(super) unsafe fn runtime_schema_patch_arc_clone(
    value: *mut c_void,
) -> Option<Arc<RuntimeSchemaPatchHandle>> {
    unsafe {
        runtime_registered_arc_clone::<RuntimeSchemaPatchHandle>(
            value,
            &RUNTIME_SCHEMA_PATCH_HANDLES,
        )
    }
    .or_else(|| {
        RUNTIME_SCHEMA_PATCH_RESULT_OWNERS
            .lock()
            .unwrap()
            .get(&(value as usize))
            .cloned()
    })
}

pub(super) unsafe fn runtime_column_stats_arc_clone(
    value: *mut c_void,
) -> Option<Arc<RuntimeColumnStatsHandle>> {
    unsafe {
        runtime_registered_arc_clone::<RuntimeColumnStatsHandle>(
            value,
            &RUNTIME_COLUMN_STATS_HANDLES,
        )
    }
}

pub(super) fn runtime_column_stats_into_ptr(value: RuntimeColumnStatsHandle) -> *mut c_void {
    runtime_registered_arc_into_ptr(value, &RUNTIME_COLUMN_STATS_HANDLES)
}

fn remember_released_handle(
    value: *mut c_void,
    handles: &Lazy<Mutex<BTreeSet<usize>>>,
    released: &Lazy<Mutex<BTreeSet<usize>>>,
) {
    if !value.is_null() && !handles.lock().unwrap().contains(&(value as usize)) {
        released.lock().unwrap().insert(value as usize);
    }
}
