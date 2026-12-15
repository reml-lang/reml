//! Handlers for Reml runtime I/O effects.
//!
//! Handles open, read, write, close, and log operations with runtime path checks,
//! permission checks, and audit logging. Also provides in-memory I/O for end-to-end tests.

use std::collections::HashMap;
use std::env;
use std::ffi::{c_char, c_void, CStr};
use std::ptr;
use std::sync::{Arc, Mutex, OnceLock};

use crate::io::{File, FileOptions, IoErrorKind, Reader, Writer};
use crate::parse::ffi::reml_string_t;
use crate::path::{validate_path, PathBuf, SecurityPolicy};
use crate::run_config::{RunConfig, RunConfigExtensionValue};
use crate::runtime::api::guard_io_capability;
use crate::stage::{StageId, StageRequirement};
use serde::Deserialize;

/// Reml integer type tag.
const REML_TAG_INT: u32 = 1;
/// Reml string type tag.
const REML_TAG_STRING: u32 = 4;
/// Reml tuple type tag.
const REML_TAG_TUPLE: u32 = 5;
/// Reml record type tag.
const REML_TAG_RECORD: u32 = 6;
/// Reml algebraic data type tag.
const REML_TAG_ADT: u32 = 8;
/// Reml array type tag.
const REML_TAG_ARRAY: u32 = 11;

/// Tag identifying an I/O handle value.
const IO_HANDLE_TAG: i64 = 1;
/// Magic value used to validate an I/O handle.
const IO_HANDLE_MAGIC: u64 = 0x494F5F48414E444C; // "IO_HANDLE"
/// Environment variable that selects the I/O profile for end-to-end tests.
const ENV_E2E_IO_PROFILE: &str = "REML_E2E_IO_PROFILE";
/// Environment variable that enables audit output for I/O errors.
const ENV_IO_AUDIT_ERRORS: &str = "REML_IO_AUDIT_ERRORS";
/// Capability name for I/O reads.
const CAP_IO_FS_READ: &str = "io.fs.read";
/// Capability name for I/O writes.
const CAP_IO_FS_WRITE: &str = "io.fs.write";
/// Capability name for permission changes.
const CAP_FS_PERMISSIONS_MODIFY: &str = "fs.permissions.modify";
/// Effect requirements for I/O reads.
const EFFECTS_IO_FS_READ: &[&str] = &["io", "fs.read"];
/// Effect requirements for I/O writes.
const EFFECTS_IO_FS_WRITE: &[&str] = &["io", "fs.write", "mem"];
/// Effect requirements for permission changes.
const EFFECTS_FS_PERMISSIONS: &[&str] = &["io", "security"];

/// FFI representation of a Reml tuple.
#[repr(C)]
struct RemlTuple {
    /// Number of elements.
    len: i64,
    /// Pointer to the element array.
    items: *mut *mut c_void,
}

/// FFI representation of a Reml record.
#[repr(C)]
struct RemlRecord {
    /// Number of fields.
    field_count: i64,
    /// Pointer to the field value array.
    values: *mut *mut c_void,
}

/// FFI representation of a Reml array.
#[repr(C)]
struct RemlArray {
    /// Number of elements.
    len: i64,
    /// Pointer to the element array.
    items: *mut *mut c_void,
}

/// Runtime state for an I/O handle.
struct RuntimeIoHandle {
    /// Magic value used to validate the handle.
    magic: u64,
    /// Backing I/O implementation.
    kind: RuntimeIoHandleKind,
    /// Path as a Reml value for audit logging.
    path_value: *mut c_void,
    /// Whether the handle supports reading.
    readable: bool,
    /// Whether the handle supports writing.
    writable: bool,
}

impl Drop for RuntimeIoHandle {
    fn drop(&mut self) {
        unsafe {
            if !self.path_value.is_null() {
                dec_ref(self.path_value);
                self.path_value = ptr::null_mut();
            }
        }
        self.magic = 0;
    }
}

#[derive(Clone, Copy)]
/// I/O open mode.
enum IoOpenMode {
    /// Read only.
    Read,
    /// Write only.
    Write,
    /// Append to the end.
    Append,
    /// Create if needed.
    Create,
    /// Truncate existing contents.
    Truncate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Operating profile for the I/O handler.
enum IoHandlerProfile {
    /// Regular filesystem I/O.
    Default,
    /// In-memory I/O.
    Memory,
    /// Audit logging only.
    AuditOnly,
    /// Denies all I/O.
    Deny,
}

/// Backing implementation of a runtime I/O handle.
enum RuntimeIoHandleKind {
    /// Filesystem I/O.
    File(File),
    /// In-memory I/O.
    Memory(MemoryIoHandle),
    /// Audit logging only.
    AuditOnly,
}

#[derive(Clone)]
/// State of an in-memory I/O handle.
struct MemoryIoHandle {
    /// Buffer associated with the path.
    file: Arc<Mutex<Vec<u8>>>,
    /// Next read or write position.
    cursor: usize,
    /// Whether the handle is in append mode.
    append: bool,
}

#[derive(Default)]
/// File store for in-memory I/O.
struct MemoryIoStore {
    /// Maps paths to memory buffers.
    files: HashMap<PathBuf, Arc<Mutex<Vec<u8>>>>,
}

impl MemoryIoStore {
    /// Opens the path in the in-memory file store.
    fn open(&mut self, path: &PathBuf, mode: IoOpenMode) -> Result<MemoryIoHandle, IoErrorKind> {
        match mode {
            IoOpenMode::Read => {
                let file = self.files.get(path).cloned().ok_or(IoErrorKind::NotFound)?;
                Ok(MemoryIoHandle {
                    file,
                    cursor: 0,
                    append: false,
                })
            }
            IoOpenMode::Write => {
                let file = self.files.get(path).cloned().ok_or(IoErrorKind::NotFound)?;
                Ok(MemoryIoHandle {
                    file,
                    cursor: 0,
                    append: false,
                })
            }
            IoOpenMode::Append => {
                let file = self
                    .files
                    .entry(path.clone())
                    .or_insert_with(|| Arc::new(Mutex::new(Vec::new())))
                    .clone();
                let cursor = file.lock().map(|data| data.len()).unwrap_or(0);
                Ok(MemoryIoHandle {
                    file,
                    cursor,
                    append: true,
                })
            }
            IoOpenMode::Create => {
                let file = self
                    .files
                    .entry(path.clone())
                    .or_insert_with(|| Arc::new(Mutex::new(Vec::new())))
                    .clone();
                Ok(MemoryIoHandle {
                    file,
                    cursor: 0,
                    append: false,
                })
            }
            IoOpenMode::Truncate => {
                let file = self
                    .files
                    .entry(path.clone())
                    .or_insert_with(|| Arc::new(Mutex::new(Vec::new())))
                    .clone();
                if let Ok(mut data) = file.lock() {
                    data.clear();
                }
                Ok(MemoryIoHandle {
                    file,
                    cursor: 0,
                    append: false,
                })
            }
        }
    }
}

impl MemoryIoHandle {
    /// Reads up to the requested size from the current cursor.
    fn read(&mut self, size: usize) -> Vec<u8> {
        if size == 0 {
            return Vec::new();
        }
        let Ok(data) = self.file.lock() else {
            return Vec::new();
        };
        if self.cursor >= data.len() {
            return Vec::new();
        }
        let end = self.cursor.saturating_add(size).min(data.len());
        let out = data[self.cursor..end].to_vec();
        self.cursor = end;
        out
    }

    /// Writes the bytes and returns the number written.
    fn write(&mut self, bytes: &[u8]) -> usize {
        let Ok(mut data) = self.file.lock() else {
            return 0;
        };
        if self.append {
            self.cursor = data.len();
        }
        let end = self.cursor.saturating_add(bytes.len());
        if end > data.len() {
            data.resize(end, 0);
        }
        data[self.cursor..end].copy_from_slice(bytes);
        self.cursor = end;
        bytes.len()
    }
}

/// Returns the current I/O profile.
fn io_handler_profile() -> IoHandlerProfile {
    let lock = IO_PROFILE.get_or_init(|| Mutex::new(profile_from_env()));
    *lock.lock().expect("io handler profile lock poisoned")
}

/// Forces an update of the I/O profile.
fn set_io_handler_profile(profile: IoHandlerProfile) {
    let lock = IO_PROFILE.get_or_init(|| Mutex::new(profile));
    if let Ok(mut current) = lock.lock() {
        *current = profile;
    }
}

/// Reads the I/O profile from the environment.
fn profile_from_env() -> IoHandlerProfile {
    let value = env::var(ENV_E2E_IO_PROFILE).unwrap_or_default();
    parse_profile(value.as_str()).unwrap_or(IoHandlerProfile::Default)
}

/// Parses an I/O profile string.
fn parse_profile(value: &str) -> Option<IoHandlerProfile> {
    match value.trim().to_lowercase().as_str() {
        "default" | "" => Some(IoHandlerProfile::Default),
        "memory" => Some(IoHandlerProfile::Memory),
        "audit_only" | "audit-only" | "audit" => Some(IoHandlerProfile::AuditOnly),
        "deny" | "denied" => Some(IoHandlerProfile::Deny),
        _ => None,
    }
}

/// Global store for the I/O profile.
static IO_PROFILE: OnceLock<Mutex<IoHandlerProfile>> = OnceLock::new();

#[derive(Debug, Clone, Deserialize, Default)]
/// I/O extension configuration payload.
struct IoExtensionConfig {
    /// Profile name.
    profile: Option<String>,
}

/// Error applying I/O handler settings.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::io_handler::IoHandlerConfigError;
///
/// let error = IoHandlerConfigError::UnknownProfile("custom".into());
/// let _ = error;
/// ```
#[derive(Debug, thiserror::Error)]
pub enum IoHandlerConfigError {
    /// Could not decode the extension configuration.
    #[error("io extension decode failed: {0}")]
    InvalidFormat(String),
    /// The I/O profile name is unknown.
    #[error("io handler profile '{0}' is not recognized")]
    UnknownProfile(String),
}

/// Applies the I/O extension from the run configuration.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::io_handler::apply_io_extension_from_run_config;
/// use reml_runtime::run_config::RunConfig;
/// use serde_json::json;
///
/// let config = RunConfig::default().with_extension("io", |mut ext| {
///     ext.insert("profile".into(), json!("memory"));
///     ext
/// });
/// apply_io_extension_from_run_config(&config).expect("apply failed");
/// ```
///
/// # Errors
///
/// Returns an [`IoHandlerConfigError`] if JSON decoding fails or
/// the profile name is unknown.
pub fn apply_io_extension_from_run_config(
    run_config: &RunConfig,
) -> Result<(), IoHandlerConfigError> {
    apply_io_extension_from_extension(run_config.extension("io"))
}

/// Applies I/O settings from the extension configuration object.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::io_handler::apply_io_extension_from_extension;
/// use reml_runtime::run_config::RunConfigExtensionValue;
/// use serde_json::json;
///
/// let mut extension = RunConfigExtensionValue::new();
/// extension.insert("profile".into(), json!("audit_only"));
/// apply_io_extension_from_extension(Some(&extension)).expect("apply failed");
/// ```
///
/// # Errors
///
/// Returns an [`IoHandlerConfigError`] if JSON decoding fails or
/// the profile name is unknown.
pub fn apply_io_extension_from_extension(
    extension: Option<&RunConfigExtensionValue>,
) -> Result<(), IoHandlerConfigError> {
    let Some(extension) = extension else {
        return Ok(());
    };
    let config = decode_io_extension(extension)?;
    if let Some(profile) = config.profile.as_ref() {
        let parsed = parse_profile(profile)
            .ok_or_else(|| IoHandlerConfigError::UnknownProfile(profile.clone()))?;
        set_io_handler_profile(parsed);
    }
    Ok(())
}

/// Decodes the I/O extension configuration.
fn decode_io_extension(
    extension: &RunConfigExtensionValue,
) -> Result<IoExtensionConfig, IoHandlerConfigError> {
    let value = serde_json::Value::Object(extension.clone());
    serde_json::from_value(value)
        .map_err(|err| IoHandlerConfigError::InvalidFormat(err.to_string()))
}

/// Returns the global in-memory file store.
fn memory_store() -> &'static Mutex<MemoryIoStore> {
    static STORE: OnceLock<Mutex<MemoryIoStore>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(MemoryIoStore::default()))
}

/// Logs an I/O effect in the audit-only profile.
unsafe fn emit_audit_only(event: &str, path_value: *mut c_void) {
    let mut metadata = format!("{{\"io.audit_only.operation\":\"{}\"", escape_json(event));
    if let Some(path) = extract_string(path_value) {
        metadata.push_str(",\"io.audit_only.path\":\"");
        metadata.push_str(&escape_json(&path));
        metadata.push('"');
    }
    metadata.push('}');
    let event = cstr("io.audit_only");
    let metadata_c = cstr(&metadata);
    reml_std_system_audit_emit_effect_with_metadata(event.as_ptr(), metadata_c.as_ptr());
}

/// Checks whether I/O errors should be logged as audit events.
fn should_audit_errors() -> bool {
    env::var(ENV_IO_AUDIT_ERRORS).is_ok()
}

/// Returns the audit label for an I/O error kind.
fn io_error_kind_name(kind: IoErrorKind) -> &'static str {
    match kind {
        IoErrorKind::NotFound => "NotFound",
        IoErrorKind::PermissionDenied => "PermissionDenied",
        IoErrorKind::ConnectionRefused => "ConnectionRefused",
        IoErrorKind::InvalidInput => "InvalidInput",
        IoErrorKind::TimedOut => "TimedOut",
        IoErrorKind::WriteZero => "WriteZero",
        IoErrorKind::Interrupted => "Interrupted",
        IoErrorKind::UnexpectedEof => "UnexpectedEof",
        IoErrorKind::OutOfMemory => "OutOfMemory",
        IoErrorKind::LimitExceeded => "LimitExceeded",
        IoErrorKind::SecurityViolation => "SecurityViolation",
        IoErrorKind::UnsupportedPlatform => "UnsupportedPlatform",
        IoErrorKind::Closed => "Closed",
        IoErrorKind::BrokenPipe => "BrokenPipe",
        IoErrorKind::OutsideRoot => "OutsideRoot",
        IoErrorKind::SymlinkForbidden => "SymlinkForbidden",
        IoErrorKind::AlreadyExists => "AlreadyExists",
        IoErrorKind::CrossDevice => "CrossDevice",
    }
}

/// Returns the audit label for an I/O profile.
fn io_handler_profile_name(profile: IoHandlerProfile) -> &'static str {
    match profile {
        IoHandlerProfile::Default => "default",
        IoHandlerProfile::Memory => "memory",
        IoHandlerProfile::AuditOnly => "audit_only",
        IoHandlerProfile::Deny => "deny",
    }
}

/// Returns the audit label for an I/O open mode.
fn io_open_mode_name(mode: IoOpenMode) -> &'static str {
    match mode {
        IoOpenMode::Read => "Read",
        IoOpenMode::Write => "Write",
        IoOpenMode::Append => "Append",
        IoOpenMode::Create => "Create",
        IoOpenMode::Truncate => "Truncate",
    }
}

/// Logs an `IO.open` audit event.
unsafe fn emit_io_open_audit(profile: IoHandlerProfile, mode: IoOpenMode, path_value: *mut c_void) {
    if !should_audit_errors() {
        return;
    }
    let mut metadata = format!(
        "{{\"io.open.profile\":\"{}\",\"io.open.mode\":\"{}\"",
        io_handler_profile_name(profile),
        io_open_mode_name(mode)
    );
    if let Some(path) = extract_string(path_value) {
        metadata.push_str(",\"io.open.path\":\"");
        metadata.push_str(&escape_json(&path));
        metadata.push('"');
    }
    metadata.push('}');
    let event = cstr("io.open");
    let metadata_c = cstr(&metadata);
    reml_std_system_audit_emit_effect_with_metadata(event.as_ptr(), metadata_c.as_ptr());
}

/// Logs an `IO.read` audit event.
unsafe fn emit_io_read_audit(size: usize, actual: usize, path_value: *mut c_void) {
    if !should_audit_errors() {
        return;
    }
    let mut metadata = format!(
        "{{\"io.read.requested\":{},\"io.read.actual\":{}",
        size, actual
    );
    if let Some(path) = extract_string(path_value) {
        metadata.push_str(",\"io.read.path\":\"");
        metadata.push_str(&escape_json(&path));
        metadata.push('"');
    }
    metadata.push('}');
    let event = cstr("io.read");
    let metadata_c = cstr(&metadata);
    reml_std_system_audit_emit_effect_with_metadata(event.as_ptr(), metadata_c.as_ptr());
}

/// Logs an `IO.write` audit event.
unsafe fn emit_io_write_audit(size: usize, actual: usize, path_value: *mut c_void) {
    if !should_audit_errors() {
        return;
    }
    let mut metadata = format!(
        "{{\"io.write.requested\":{},\"io.write.actual\":{}",
        size, actual
    );
    if let Some(path) = extract_string(path_value) {
        metadata.push_str(",\"io.write.path\":\"");
        metadata.push_str(&escape_json(&path));
        metadata.push('"');
    }
    metadata.push('}');
    let event = cstr("io.write");
    let metadata_c = cstr(&metadata);
    reml_std_system_audit_emit_effect_with_metadata(event.as_ptr(), metadata_c.as_ptr());
}

/// Logs an I/O error audit event.
unsafe fn emit_io_error_audit(kind: IoErrorKind, message: &str, path_value: Option<*mut c_void>) {
    if !should_audit_errors() {
        return;
    }
    let mut metadata = format!(
        "{{\"io.error.kind\":\"{}\",\"io.error.message\":\"{}\"",
        io_error_kind_name(kind),
        escape_json(message)
    );
    if let Some(path_value) = path_value {
        if let Some(path) = extract_string(path_value) {
            metadata.push_str(",\"io.error.path\":\"");
            metadata.push_str(&escape_json(&path));
            metadata.push('"');
        }
    }
    metadata.push('}');
    let event = cstr("io.error");
    let metadata_c = cstr(&metadata);
    reml_std_system_audit_emit_effect_with_metadata(event.as_ptr(), metadata_c.as_ptr());
}

extern "C" {
    fn reml_get_type_tag(ptr: *mut c_void) -> u32;
    fn reml_unbox_i64(ptr: *mut c_void) -> i64;
    fn reml_box_i64(value: i64) -> *mut c_void;
    fn reml_tuple_from(len: i64, items: *mut *mut c_void) -> *mut c_void;
    fn reml_record_from(field_count: i64, values: *mut *mut c_void) -> *mut c_void;
    fn reml_adt_new(tag: i32, payload: *mut c_void) -> *mut c_void;
    fn reml_is_ctor_tag(ptr: *mut c_void, tag: i32) -> bool;
    fn reml_box_string(value: reml_string_t) -> *mut c_void;
    fn reml_unbox_string(ptr: *mut c_void) -> reml_string_t;
    fn reml_result_ok_payload(payload: *mut c_void) -> *mut c_void;
    fn reml_result_err_payload(payload: *mut c_void) -> *mut c_void;
    // Pass the native const char* as c_char for the target OS and preserve the UTF-8 bytes.
    fn reml_std_system_audit_emit_effect(event: *const c_char);
    fn reml_std_system_audit_emit_effect_with_metadata(
        event: *const c_char,
        metadata_json: *const c_char,
    );
    fn mem_alloc(size: usize) -> *mut c_void;
    fn inc_ref(ptr: *mut c_void);
    fn dec_ref(ptr: *mut c_void);
    fn reml_runtime_io_perform_set(
        hook: Option<unsafe extern "C" fn(*const c_char, *mut c_void) -> *mut c_void>,
    );
}

#[no_mangle]
/// Registers the I/O handler with the runtime.
///
/// # Examples
///
/// TODO: Add an FFI example once the runtime initialization sequence is finalized.
pub extern "C" fn reml_runtime_io_perform_register() {
    unsafe {
        reml_runtime_io_perform_set(Some(reml_runtime_io_perform));
    }
}

#[cfg(target_os = "macos")]
#[used]
#[link_section = "__DATA,__mod_init_func"]
static REML_IO_HANDLER_INIT: extern "C" fn() = reml_runtime_io_perform_register;

#[cfg(not(target_os = "macos"))]
#[used]
#[link_section = ".init_array"]
static REML_IO_HANDLER_INIT: extern "C" fn() = reml_runtime_io_perform_register;

#[no_mangle]
/// Entry point for performing an I/O effect.
///
/// # Examples
///
/// TODO: Add an example once the FFI calling sequence is finalized.
///
/// # Safety
///
/// `effect` must point to a valid NUL-terminated C string, and `payload` must
/// point to the Reml runtime value for the specified I/O effect.
pub unsafe extern "C" fn reml_runtime_io_perform(
    effect: *const c_char,
    payload: *mut c_void,
) -> *mut c_void {
    if effect.is_null() {
        return ptr::null_mut();
    }
    let effect = CStr::from_ptr(effect);
    let effect = match effect.to_str() {
        Ok(value) => value,
        Err(_) => return ptr::null_mut(),
    };
    match effect {
        "IO::open" | "IO.open" => perform_open(payload),
        "IO::read" | "IO.read" => perform_read(payload),
        "IO::write" | "IO.write" => perform_write(payload),
        "IO::close" | "IO.close" => perform_close(payload),
        "IO::log" | "IO.log" => perform_log(payload),
        _ => {
            if should_audit_errors() {
                let metadata = format!("{{\"io.unhandled.effect\":\"{}\"}}", escape_json(effect));
                let event = cstr("io.unhandled");
                let metadata_c = cstr(&metadata);
                reml_std_system_audit_emit_effect_with_metadata(
                    event.as_ptr(),
                    metadata_c.as_ptr(),
                );
            }
            ptr::null_mut()
        }
    }
}

#[no_mangle]
/// Alias for the I/O effect entry point.
///
/// # Examples
///
/// TODO: Add an FFI example once the runtime initialization sequence is finalized.
///
/// # Safety
///
/// `effect` and `payload` must satisfy the prerequisites of [`reml_runtime_io_perform`].
pub unsafe extern "C" fn reml_runtime_io_perform_impl(
    effect: *const c_char,
    payload: *mut c_void,
) -> *mut c_void {
    reml_runtime_io_perform(effect, payload)
}

/// Handles the `IO.open` effect.
unsafe fn perform_open(payload: *mut c_void) -> *mut c_void {
    let (path_value, mode_value) = match read_pair(payload) {
        Some(pair) => pair,
        None => return err_invalid_input("IO.open expects (path, mode) tuple", None),
    };
    let (normalized, path_value) = match extract_path(path_value) {
        Ok(value) => value,
        Err(ExtractPathError::InvalidInput(message)) => {
            return err_invalid_input(&message, Some(path_value))
        }
        Err(ExtractPathError::Security(message)) => {
            return err_security_violation(&message, Some(path_value))
        }
    };
    let mode = match parse_open_mode(mode_value) {
        Ok(mode) => mode,
        Err(message) => return err_invalid_input(&message, Some(path_value)),
    };

    let profile = io_handler_profile();
    emit_io_open_audit(profile, mode, path_value);
    if let Some(err) = ensure_open_capability(profile, mode, path_value) {
        return err;
    }
    let kind = match profile {
        IoHandlerProfile::Default => match open_file(&normalized, mode) {
            Ok(file) => RuntimeIoHandleKind::File(file),
            Err(err) => return err_from_io_error(*err, Some(path_value)),
        },
        IoHandlerProfile::Memory => {
            let mut store = memory_store()
                .lock()
                .expect("memory io store lock poisoned");
            match store.open(&normalized, mode) {
                Ok(handle) => RuntimeIoHandleKind::Memory(handle),
                Err(kind) => return err_with_kind(kind, "memory io open failed", Some(path_value)),
            }
        }
        IoHandlerProfile::AuditOnly => {
            emit_audit_only("open", path_value);
            RuntimeIoHandleKind::AuditOnly
        }
        IoHandlerProfile::Deny => {
            return err_security_violation("IO is denied by handler profile", Some(path_value))
        }
    };

    if !path_value.is_null() {
        inc_ref(path_value);
    }
    let readable = matches!(mode, IoOpenMode::Read);
    let writable = !matches!(mode, IoOpenMode::Read);
    let handle = Box::new(RuntimeIoHandle {
        magic: IO_HANDLE_MAGIC,
        kind,
        path_value,
        readable,
        writable,
    });
    let handle_ptr = Box::into_raw(handle);
    let value = io_handle_value(handle_ptr);
    ok(value)
}

/// Checks the capability required for `IO.open`.
fn ensure_open_capability(
    profile: IoHandlerProfile,
    mode: IoOpenMode,
    path_value: *mut c_void,
) -> Option<*mut c_void> {
    if matches!(profile, IoHandlerProfile::Default) {
        return None;
    }
    match mode {
        IoOpenMode::Read => guard_or_err(
            CAP_IO_FS_READ,
            StageRequirement::AtLeast(StageId::Beta),
            EFFECTS_IO_FS_READ,
            path_value,
        ),
        _ => {
            let err = guard_or_err(
                CAP_IO_FS_WRITE,
                StageRequirement::AtLeast(StageId::Beta),
                EFFECTS_IO_FS_WRITE,
                path_value,
            );
            if err.is_some() {
                return err;
            }
            guard_or_err(
                CAP_FS_PERMISSIONS_MODIFY,
                StageRequirement::Exact(StageId::Stable),
                EFFECTS_FS_PERMISSIONS,
                path_value,
            )
        }
    }
}

/// Converts a capability error to a runtime error value.
fn guard_or_err(
    capability: &'static str,
    requirement: StageRequirement,
    required_effects: &[&str],
    path_value: *mut c_void,
) -> Option<*mut c_void> {
    match guard_io_capability(capability, requirement, required_effects) {
        Ok(_) => None,
        Err(err) => Some(unsafe {
            err_security_violation(
                &format!("capability `{capability}` is not available: {err}"),
                Some(path_value),
            )
        }),
    }
}

/// Handles the `IO.read` effect.
unsafe fn perform_read(payload: *mut c_void) -> *mut c_void {
    let (handle_value, size_value) = match read_pair(payload) {
        Some(pair) => pair,
        None => return err_invalid_input("IO.read expects (handle, size) tuple", None),
    };
    let handle_ptr = match io_handle_from_value(handle_value) {
        Some(handle) => handle,
        None => return err_invalid_input("IO.read received invalid handle", None),
    };
    let handle = &mut *handle_ptr;
    if !handle.readable {
        if let RuntimeIoHandleKind::Memory(mem) = &mut handle.kind {
            mem.cursor = 0;
        } else {
            return err_invalid_input(
                "IO.read called on non-readable handle",
                Some(handle.path_value),
            );
        }
    }
    let size = match value_as_usize(size_value) {
        Some(value) => value,
        None => {
            return err_invalid_input(
                "IO.read size must be non-negative integer",
                Some(handle.path_value),
            )
        }
    };
    if size == 0 {
        return ok(box_bytes(&[]));
    }
    match &mut handle.kind {
        RuntimeIoHandleKind::File(file) => {
            let mut buffer = vec![0_u8; size];
            match Reader::read(file, &mut buffer) {
                Ok(read) => {
                    buffer.truncate(read);
                    ok(box_bytes(&buffer))
                }
                Err(err) => err_from_io_error(err, Some(handle.path_value)),
            }
        }
        RuntimeIoHandleKind::Memory(mem) => {
            let buffer = mem.read(size);
            emit_io_read_audit(size, buffer.len(), handle.path_value);
            ok(box_bytes(&buffer))
        }
        RuntimeIoHandleKind::AuditOnly => {
            emit_audit_only("read", handle.path_value);
            ok(box_bytes(&[]))
        }
    }
}

/// Handles the `IO.write` effect.
unsafe fn perform_write(payload: *mut c_void) -> *mut c_void {
    let (handle_value, bytes_value) = match read_pair(payload) {
        Some(pair) => pair,
        None => return err_invalid_input("IO.write expects (handle, bytes) tuple", None),
    };
    let handle_ptr = match io_handle_from_value(handle_value) {
        Some(handle) => handle,
        None => return err_invalid_input("IO.write received invalid handle", None),
    };
    let handle = &mut *handle_ptr;
    if !handle.writable {
        return err_invalid_input(
            "IO.write called on non-writable handle",
            Some(handle.path_value),
        );
    }
    let bytes = match bytes_from_value(bytes_value) {
        Ok(bytes) => bytes,
        Err(message) => return err_invalid_input(&message, Some(handle.path_value)),
    };
    match &mut handle.kind {
        RuntimeIoHandleKind::File(file) => match Writer::write(file, &bytes) {
            Ok(written) => {
                let boxed = reml_box_i64(written as i64);
                ok(boxed)
            }
            Err(err) => err_from_io_error(err, Some(handle.path_value)),
        },
        RuntimeIoHandleKind::Memory(mem) => {
            let written = mem.write(&bytes);
            emit_io_write_audit(bytes.len(), written, handle.path_value);
            let boxed = reml_box_i64(written as i64);
            ok(boxed)
        }
        RuntimeIoHandleKind::AuditOnly => {
            emit_audit_only("write", handle.path_value);
            let boxed = reml_box_i64(bytes.len() as i64);
            ok(boxed)
        }
    }
}

/// Handles the `IO.close` effect.
unsafe fn perform_close(payload: *mut c_void) -> *mut c_void {
    let handle_ptr = match io_handle_from_value(payload) {
        Some(handle) => handle,
        None => return err_invalid_input("IO.close received invalid handle", None),
    };
    if let RuntimeIoHandleKind::AuditOnly = &(*handle_ptr).kind {
        emit_audit_only("close", (*handle_ptr).path_value);
    }
    let boxed = Box::from_raw(handle_ptr);
    drop(boxed);
    ok(ptr::null_mut())
}

/// Writes the `IO.log` effect to the audit log.
unsafe fn perform_log(payload: *mut c_void) -> *mut c_void {
    let event = cstr("io.log");
    if payload.is_null() {
        reml_std_system_audit_emit_effect(event.as_ptr());
        return ok(ptr::null_mut());
    }
    let message = match extract_string(payload) {
        Some(message) => message,
        None => {
            reml_std_system_audit_emit_effect(event.as_ptr());
            return ok(ptr::null_mut());
        }
    };
    let metadata = format!("{{\"io.log.message\":\"{}\"}}", escape_json(&message));
    let metadata_c = cstr(&metadata);
    reml_std_system_audit_emit_effect_with_metadata(event.as_ptr(), metadata_c.as_ptr());
    ok(ptr::null_mut())
}

/// Extracts the two elements of a `(path, mode)` tuple or record.
unsafe fn read_pair(payload: *mut c_void) -> Option<(*mut c_void, *mut c_void)> {
    if payload.is_null() {
        return None;
    }
    let tag = reml_get_type_tag(payload);
    if tag == REML_TAG_TUPLE {
        let tuple = payload as *mut RemlTuple;
        if tuple.is_null() {
            return None;
        }
        if (*tuple).len < 2 || (*tuple).items.is_null() {
            return None;
        }
        let first = *(*tuple).items;
        let second = *(*tuple).items.add(1);
        return Some((first, second));
    }
    if tag == REML_TAG_RECORD {
        let record = payload as *mut RemlRecord;
        if record.is_null() {
            return None;
        }
        if (*record).field_count < 2 || (*record).values.is_null() {
            return None;
        }
        let first = *(*record).values;
        let second = *(*record).values.add(1);
        return Some((first, second));
    }
    None
}

/// Internal error resolving an I/O path.
enum ExtractPathError {
    /// The input has an unexpected representation.
    InvalidInput(String),
    /// The path violates the security policy.
    Security(String),
}

/// Extracts a path from a Reml value and validates it against the security policy.
unsafe fn extract_path(value: *mut c_void) -> Result<(PathBuf, *mut c_void), ExtractPathError> {
    if !crate::reml_path_has_native_style(value) {
        return Err(ExtractPathError::InvalidInput(
            "path style does not match the host".into(),
        ));
    }
    let path_str = extract_string(value)
        .ok_or_else(|| ExtractPathError::InvalidInput("path must be string-like".to_string()))?;
    let policy = SecurityPolicy::new().allow_relative(true);
    let path_buf = PathBuf::from_std(std::path::PathBuf::from(&path_str));
    let normalized = validate_path(&path_buf, &policy)
        .map_err(|err| ExtractPathError::Security(err.to_string()))?;
    Ok((normalized, value))
}

/// Extracts a string from a Reml value.
unsafe fn extract_string(value: *mut c_void) -> Option<String> {
    if value.is_null() {
        return None;
    }
    let tag = reml_get_type_tag(value);
    if tag == REML_TAG_STRING {
        let raw = reml_unbox_string(value);
        if raw.data.is_null() || raw.length <= 0 {
            return Some(String::new());
        }
        let bytes = std::slice::from_raw_parts(raw.data, raw.length as usize);
        return Some(String::from_utf8_lossy(bytes).into_owned());
    }
    if tag == REML_TAG_ARRAY {
        if let Ok(bytes) = bytes_from_value(value) {
            return Some(String::from_utf8_lossy(&bytes).into_owned());
        }
    }
    if tag == REML_TAG_TUPLE || tag == REML_TAG_RECORD {
        let first = read_first(value)?;
        return extract_string(first);
    }
    None
}

/// Gets the first element of a tuple or record.
unsafe fn read_first(value: *mut c_void) -> Option<*mut c_void> {
    if value.is_null() {
        return None;
    }
    let tag = reml_get_type_tag(value);
    if tag == REML_TAG_TUPLE {
        let tuple = value as *mut RemlTuple;
        if tuple.is_null() || (*tuple).len <= 0 || (*tuple).items.is_null() {
            return None;
        }
        return Some(*(*tuple).items);
    }
    if tag == REML_TAG_RECORD {
        let record = value as *mut RemlRecord;
        if record.is_null() || (*record).field_count <= 0 || (*record).values.is_null() {
            return None;
        }
        return Some(*(*record).values);
    }
    None
}

/// Parses an I/O open mode from a Reml value.
unsafe fn parse_open_mode(value: *mut c_void) -> Result<IoOpenMode, String> {
    if value.is_null() {
        return Ok(IoOpenMode::Read);
    }
    if reml_get_type_tag(value) == REML_TAG_ADT {
        if reml_is_ctor_tag(value, 0) {
            return Ok(IoOpenMode::Append);
        }
        if reml_is_ctor_tag(value, 1) {
            return Ok(IoOpenMode::Create);
        }
        if reml_is_ctor_tag(value, 2) {
            return Ok(IoOpenMode::Read);
        }
        if reml_is_ctor_tag(value, 3) {
            return Ok(IoOpenMode::Truncate);
        }
        if reml_is_ctor_tag(value, 4) {
            return Ok(IoOpenMode::Write);
        }
    }
    if reml_get_type_tag(value) == REML_TAG_INT {
        return match reml_unbox_i64(value) {
            0 => Ok(IoOpenMode::Append),
            1 => Ok(IoOpenMode::Create),
            2 => Ok(IoOpenMode::Read),
            3 => Ok(IoOpenMode::Truncate),
            4 => Ok(IoOpenMode::Write),
            _ => Err("IO.open mode tag out of range".to_string()),
        };
    }
    if reml_get_type_tag(value) == REML_TAG_STRING {
        let name = extract_string(value).unwrap_or_default();
        return match name.as_str() {
            "Read" | "read" => Ok(IoOpenMode::Read),
            "Write" | "write" => Ok(IoOpenMode::Write),
            "Append" | "append" => Ok(IoOpenMode::Append),
            "Create" | "create" => Ok(IoOpenMode::Create),
            "Truncate" | "truncate" => Ok(IoOpenMode::Truncate),
            _ => Err("IO.open mode string is not recognized".to_string()),
        };
    }
    Err("IO.open mode must be IoOpenMode".to_string())
}

/// Opens a file using the requested I/O mode.
unsafe fn open_file(path: &PathBuf, mode: IoOpenMode) -> Result<File, Box<crate::io::IoError>> {
    match mode {
        IoOpenMode::Read => File::open(path.as_std_path()).map_err(Box::new),
        IoOpenMode::Write => {
            let options = FileOptions::new()
                .read(false)
                .write(true)
                .create(false)
                .truncate(false);
            File::create(path.as_std_path(), options).map_err(Box::new)
        }
        IoOpenMode::Append => {
            let options = FileOptions::new()
                .read(false)
                .write(true)
                .append(true)
                .create(true);
            File::create(path.as_std_path(), options).map_err(Box::new)
        }
        IoOpenMode::Create => {
            let options = FileOptions::new()
                .read(false)
                .write(true)
                .create(true)
                .truncate(false);
            File::create(path.as_std_path(), options).map_err(Box::new)
        }
        IoOpenMode::Truncate => {
            let options = FileOptions::new()
                .read(false)
                .write(true)
                .create(true)
                .truncate(true);
            File::create(path.as_std_path(), options).map_err(Box::new)
        }
    }
}

/// Interprets a Reml value as a byte array.
unsafe fn bytes_from_value(value: *mut c_void) -> Result<Vec<u8>, String> {
    if value.is_null() {
        return Ok(Vec::new());
    }
    let tag = reml_get_type_tag(value);
    if tag == REML_TAG_STRING {
        let raw = reml_unbox_string(value);
        if raw.data.is_null() || raw.length <= 0 {
            return Ok(Vec::new());
        }
        let bytes = std::slice::from_raw_parts(raw.data, raw.length as usize);
        return Ok(bytes.to_vec());
    }
    if tag == REML_TAG_ARRAY {
        let array = value as *mut RemlArray;
        if array.is_null() || (*array).len < 0 || (*array).items.is_null() {
            return Err("bytes array is invalid".to_string());
        }
        let len = (*array).len as usize;
        let mut out = Vec::with_capacity(len);
        for idx in 0..len {
            let item = *(*array).items.add(idx);
            if item.is_null() || reml_get_type_tag(item) != REML_TAG_INT {
                return Err("bytes array contains non-integer".to_string());
            }
            let value = reml_unbox_i64(item);
            if !(0..=255).contains(&value) {
                return Err("bytes array contains value out of range".to_string());
            }
            out.push(value as u8);
        }
        return Ok(out);
    }
    Err("bytes must be String or Array<i64>".to_string())
}

/// Converts a Reml integer to a `usize`.
unsafe fn value_as_usize(value: *mut c_void) -> Option<usize> {
    if value.is_null() {
        return Some(0);
    }
    if reml_get_type_tag(value) != REML_TAG_INT {
        return None;
    }
    let raw = reml_unbox_i64(value);
    if raw < 0 {
        return None;
    }
    Some(raw as usize)
}

/// Converts a runtime I/O handle to a Reml value.
unsafe fn io_handle_value(handle_ptr: *mut RuntimeIoHandle) -> *mut c_void {
    let tag = reml_box_i64(IO_HANDLE_TAG);
    let handle_box = reml_box_i64(handle_ptr as usize as i64);
    let mut items = [tag, handle_box];
    let tuple = reml_tuple_from(2, items.as_mut_ptr());
    dec_ref(tag);
    dec_ref(handle_box);
    tuple
}

/// Extracts and validates an I/O handle from a Reml value.
unsafe fn io_handle_from_value(value: *mut c_void) -> Option<*mut RuntimeIoHandle> {
    if value.is_null() {
        return None;
    }
    let tag = reml_get_type_tag(value);
    let handle_ptr = if tag == REML_TAG_TUPLE {
        let tuple = value as *mut RemlTuple;
        if tuple.is_null() || (*tuple).len < 2 || (*tuple).items.is_null() {
            return None;
        }
        let tag_value = *(*tuple).items;
        if tag_value.is_null() || reml_get_type_tag(tag_value) != REML_TAG_INT {
            return None;
        }
        if reml_unbox_i64(tag_value) != IO_HANDLE_TAG {
            return None;
        }
        let handle_value = *(*tuple).items.add(1);
        if handle_value.is_null() || reml_get_type_tag(handle_value) != REML_TAG_INT {
            return None;
        }
        reml_unbox_i64(handle_value) as usize as *mut RuntimeIoHandle
    } else if tag == REML_TAG_INT {
        reml_unbox_i64(value) as usize as *mut RuntimeIoHandle
    } else {
        return None;
    };
    if handle_ptr.is_null() {
        return None;
    }
    let handle = &mut *handle_ptr;
    if handle.magic != IO_HANDLE_MAGIC {
        return None;
    }
    Some(handle_ptr)
}

/// Converts bytes to a Reml string value.
unsafe fn box_bytes(bytes: &[u8]) -> *mut c_void {
    let len = bytes.len();
    if len == 0 {
        let empty = reml_string_t {
            data: ptr::null(),
            length: 0,
        };
        return reml_box_string(empty);
    }
    let data = mem_alloc(len) as *mut u8;
    if data.is_null() {
        return ptr::null_mut();
    }
    ptr::copy_nonoverlapping(bytes.as_ptr(), data, len);
    let value = reml_string_t {
        data: data as *const u8,
        length: len as i64,
    };
    reml_box_string(value)
}

/// Builds a Reml `Result::Ok`.
unsafe fn ok(payload: *mut c_void) -> *mut c_void {
    reml_result_ok_payload(payload)
}

/// Converts an I/O error to a Reml `Result::Err`.
unsafe fn err_from_io_error(
    err: crate::io::IoError,
    path_value: Option<*mut c_void>,
) -> *mut c_void {
    let message = err.message();
    emit_io_error_audit(err.kind(), message, path_value);
    let record = io_error_record(
        err.kind(),
        message,
        path_value,
        err.operation(),
        err.capability(),
    );
    reml_result_err_payload(record)
}

/// Converts an input error to a Reml `Result::Err`.
unsafe fn err_invalid_input(message: &str, path_value: Option<*mut c_void>) -> *mut c_void {
    emit_io_error_audit(IoErrorKind::InvalidInput, message, path_value);
    let record = io_error_record(IoErrorKind::InvalidInput, message, path_value, None, None);
    reml_result_err_payload(record)
}

/// Converts a security violation to a Reml `Result::Err`.
unsafe fn err_security_violation(message: &str, path_value: Option<*mut c_void>) -> *mut c_void {
    emit_io_error_audit(IoErrorKind::SecurityViolation, message, path_value);
    let record = io_error_record(
        IoErrorKind::SecurityViolation,
        message,
        path_value,
        None,
        None,
    );
    reml_result_err_payload(record)
}

/// Converts an error of the specified kind to a Reml `Result::Err`.
unsafe fn err_with_kind(
    kind: IoErrorKind,
    message: &str,
    path_value: Option<*mut c_void>,
) -> *mut c_void {
    emit_io_error_audit(kind, message, path_value);
    let record = io_error_record(kind, message, path_value, None, None);
    reml_result_err_payload(record)
}

/// Builds an `IoError` record in declaration order.
pub(crate) unsafe fn io_error_record(
    kind: IoErrorKind,
    message: &str,
    path_value: Option<*mut c_void>,
    operation: Option<&str>,
    capability: Option<&str>,
) -> *mut c_void {
    io_error_record_in_layout(kind, message, path_value, operation, capability, false)
}

/// ネストしたADTペイロードなど、呼出し元が直接読む構造順のIoError。
pub(crate) unsafe fn source_io_error_record(
    kind: IoErrorKind,
    message: &str,
    path_value: Option<*mut c_void>,
    operation: &str,
) -> *mut c_void {
    io_error_record_in_layout(kind, message, path_value, Some(operation), None, true)
}

unsafe fn io_error_record_in_layout(
    kind: IoErrorKind,
    message: &str,
    path_value: Option<*mut c_void>,
    operation: Option<&str>,
    capability: Option<&str>,
    source_order: bool,
) -> *mut c_void {
    let kind_value = io_error_kind_value(kind);
    let message_value = box_string(message);
    let operation_value = operation.map_or(ptr::null_mut(), |value| box_string(value));
    let capability_value = capability.map_or(ptr::null_mut(), |value| box_string(value));
    let mut fields = [
        kind_value,
        message_value,
        path_value.unwrap_or(ptr::null_mut()),
        operation_value,
        capability_value,
        ptr::null_mut(), // This provider does not perform read_exact.
    ];
    if source_order {
        let [kind, message, path, operation, capability, read_exact_eof] = fields;
        fields = [capability, kind, message, operation, path, read_exact_eof];
    }
    let record = reml_record_from(fields.len() as i64, fields.as_mut_ptr());
    dec_ref(kind_value);
    dec_ref(message_value);
    dec_ref(operation_value);
    dec_ref(capability_value);
    record
}

/// Builds the algebraic data type value for an I/O error kind.
unsafe fn io_error_kind_value(kind: IoErrorKind) -> *mut c_void {
    let tag = match kind {
        IoErrorKind::NotFound => 0,
        IoErrorKind::PermissionDenied => 1,
        IoErrorKind::ConnectionRefused => 2,
        IoErrorKind::InvalidInput => 3,
        IoErrorKind::TimedOut => 4,
        IoErrorKind::WriteZero => 5,
        IoErrorKind::Interrupted => 6,
        IoErrorKind::UnexpectedEof => 7,
        IoErrorKind::OutOfMemory => 8,
        IoErrorKind::SecurityViolation => 9,
        IoErrorKind::UnsupportedPlatform => 10,
        // Preserve ABI tags 0 through 10 and append new variants at the end.
        IoErrorKind::LimitExceeded => 11,
        IoErrorKind::Closed => 12,
        IoErrorKind::BrokenPipe => 13,
        IoErrorKind::OutsideRoot => 14,
        IoErrorKind::SymlinkForbidden => 15,
        IoErrorKind::AlreadyExists => 16,
        IoErrorKind::CrossDevice => 17,
    };
    reml_adt_new(tag, ptr::null_mut())
}

/// Converts UTF-8 text to a Reml string value.
unsafe fn box_string(value: &str) -> *mut c_void {
    if value.is_empty() {
        let empty = reml_string_t {
            data: ptr::null(),
            length: 0,
        };
        return reml_box_string(empty);
    }
    let bytes = value.as_bytes();
    let data = mem_alloc(bytes.len()) as *mut u8;
    if data.is_null() {
        return ptr::null_mut();
    }
    ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
    let boxed = reml_string_t {
        data: data as *const u8,
        length: bytes.len() as i64,
    };
    reml_box_string(boxed)
}

/// Applies the minimal escaping required for a JSON string.
fn escape_json(message: &str) -> String {
    let mut escaped = String::with_capacity(message.len());
    for ch in message.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

/// Builds a C string without interior NUL characters.
fn cstr(value: &str) -> std::ffi::CString {
    std::ffi::CString::new(value).unwrap_or_else(|_| std::ffi::CString::new("invalid").unwrap())
}
