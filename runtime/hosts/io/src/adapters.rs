//! Adapters connecting `std.io` to the runtime capability registry.
//!
//! `std.io` の Capability ID を検査し、実行時に Stage をキャッシュする。
//! 検査する組み合わせは `tests/capabilities/std_io_registry.json` を参照。

use once_cell::sync::OnceCell;

use crate::{
    capability::registry::CapabilityError,
    runtime::api::guard_io_capability,
    stage::{StageId, StageRequirement},
};

use super::{record_bridge_stage_probe, IoError, IoErrorKind, IoResult};

/// Capability ID for `io.fs.read`.
pub(crate) const CAP_IO_FS_READ: &str = "io.fs.read";
/// Capability ID for `io.fs.write`.
pub(crate) const CAP_IO_FS_WRITE: &str = "io.fs.write";
/// Capability ID for `fs.permissions.read`.
pub(crate) const CAP_FS_PERMISSIONS_READ: &str = "fs.permissions.read";
/// Capability ID for `fs.permissions.modify`.
pub(crate) const CAP_FS_PERMISSIONS_MODIFY: &str = "fs.permissions.modify";
/// Capability ID for `fs.symlink.query`.
pub(crate) const CAP_FS_SYMLINK_QUERY: &str = "fs.symlink.query";
/// Capability ID for `fs.symlink.modify`.
pub(crate) const CAP_FS_SYMLINK_MODIFY: &str = "fs.symlink.modify";
/// Capability ID for `fs.watcher.native`.
pub(crate) const CAP_FS_WATCH_NATIVE: &str = "fs.watcher.native";
/// Capability ID for `fs.watcher.recursive`.
pub(crate) const CAP_FS_WATCH_RECURSIVE: &str = "fs.watcher.recursive";
/// Capability ID for `security.fs.policy`.
pub(crate) const CAP_SECURITY_FS_POLICY: &str = "security.fs.policy";
/// Capability ID for `memory.buffered_io`.
pub(crate) const CAP_MEMORY_BUFFERED_IO: &str = "memory.buffered_io";
/// Capability ID for `watcher.resource_limits`.
pub(crate) const CAP_WATCH_RESOURCE_LIMITS: &str = "watcher.resource_limits";

/// Effects required by the `io.fs.read` guard.
const EFFECTS_IO_FS_READ: &[&str] = &["io", "fs.read"];
/// Effects required by the `io.fs.write` guard.
const EFFECTS_IO_FS_WRITE: &[&str] = &["io", "fs.write", "mem"];
/// Effects required by `fs.permissions.*` guards.
const EFFECTS_FS_PERMISSIONS: &[&str] = &["io", "security"];
/// Effects required by the `fs.symlink.query` guard.
const EFFECTS_FS_SYMLINK_QUERY: &[&str] = &["io", "fs.symlink"];
/// Effects required by the `fs.symlink.modify` guard.
const EFFECTS_FS_SYMLINK_MODIFY: &[&str] = &["io", "fs.symlink", "security"];
/// Effects required by the `memory.buffered_io` guard.
const EFFECTS_MEMORY_BUFFERED_IO: &[&str] = &["mem"];
/// Effects required by the `security.fs.policy` guard.
const EFFECTS_SECURITY_POLICY: &[&str] = &["security"];
/// Effects required by `fs.watcher.*` guards.
const EFFECTS_WATCHER: &[&str] = &["io", "watcher"];

/// Validates capabilities for filesystem operations.
///
/// Connects the capability registry to the runtime and caches stage decisions.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::io::FsAdapter;
///
/// let adapter = FsAdapter::global();
/// adapter.ensure_read_capability()?;
/// # Ok::<(), reml_runtime::io::IoError>(())
/// ```
pub struct FsAdapter;

impl FsAdapter {
    /// Returns the global adapter.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::FsAdapter;
    ///
    /// let adapter = FsAdapter::global();
    /// let _ = adapter;
    /// ```
    pub fn global() -> &'static Self {
        static INSTANCE: OnceCell<FsAdapter> = OnceCell::new();
        INSTANCE.get_or_init(|| FsAdapter)
    }

    /// Checks the `io.fs.read` capability.
    ///
    /// # Errors
    ///
    /// Returns `IoError` if the capability is invalid or fails to meet the stage requirement.
    pub fn ensure_read_capability(&self) -> IoResult<()> {
        self.ensure_stage(
            &IO_FS_READ_STAGE,
            CAP_IO_FS_READ,
            StageRequirement::AtLeast(StageId::Beta),
            EFFECTS_IO_FS_READ,
        )
    }

    /// Checks the `io.fs.write` capability.
    ///
    /// # Errors
    ///
    /// Returns `IoError` if the capability is invalid or fails to meet the stage requirement.
    pub fn ensure_write_capability(&self) -> IoResult<()> {
        self.ensure_stage(
            &IO_FS_WRITE_STAGE,
            CAP_IO_FS_WRITE,
            StageRequirement::AtLeast(StageId::Beta),
            EFFECTS_IO_FS_WRITE,
        )
    }

    /// Checks the `fs.permissions.read` capability.
    ///
    /// # Errors
    ///
    /// Returns `IoError` if the capability is invalid or fails to meet the stage requirement.
    pub fn ensure_permissions_read(&self) -> IoResult<()> {
        self.ensure_stage(
            &FS_PERMISSIONS_READ_STAGE,
            CAP_FS_PERMISSIONS_READ,
            StageRequirement::Exact(StageId::Stable),
            EFFECTS_FS_PERMISSIONS,
        )
    }

    /// Checks the `fs.permissions.modify` capability.
    ///
    /// # Errors
    ///
    /// Returns `IoError` if the capability is invalid or fails to meet the stage requirement.
    pub fn ensure_permissions_modify(&self) -> IoResult<()> {
        self.ensure_stage(
            &FS_PERMISSIONS_MODIFY_STAGE,
            CAP_FS_PERMISSIONS_MODIFY,
            StageRequirement::Exact(StageId::Stable),
            EFFECTS_FS_PERMISSIONS,
        )
    }

    /// Checks the `fs.symlink.query` capability.
    ///
    /// # Errors
    ///
    /// Returns `IoError` if the capability is invalid or fails to meet the stage requirement.
    pub fn ensure_symlink_query(&self) -> IoResult<()> {
        self.ensure_stage(
            &FS_SYMLINK_QUERY_STAGE,
            CAP_FS_SYMLINK_QUERY,
            StageRequirement::AtLeast(StageId::Beta),
            EFFECTS_FS_SYMLINK_QUERY,
        )
    }

    /// Checks the `fs.symlink.modify` capability.
    ///
    /// # Errors
    ///
    /// Returns `IoError` if the capability is invalid or fails to meet the stage requirement.
    pub fn ensure_symlink_modify(&self) -> IoResult<()> {
        self.ensure_stage(
            &FS_SYMLINK_MODIFY_STAGE,
            CAP_FS_SYMLINK_MODIFY,
            StageRequirement::Exact(StageId::Stable),
            EFFECTS_FS_SYMLINK_MODIFY,
        )
    }

    /// Checks the `security.fs.policy` capability.
    ///
    /// # Errors
    ///
    /// Returns `IoError` if the capability is invalid or fails to meet the stage requirement.
    pub fn ensure_security_policy(&self) -> IoResult<()> {
        self.ensure_stage(
            &FS_POLICY_STAGE,
            CAP_SECURITY_FS_POLICY,
            StageRequirement::Exact(StageId::Stable),
            EFFECTS_SECURITY_POLICY,
        )
    }

    /// Checks the `memory.buffered_io` capability.
    ///
    /// # Errors
    ///
    /// Returns `IoError` if the capability is invalid or fails to meet the stage requirement.
    pub fn ensure_buffered_io_capability(&self) -> IoResult<()> {
        self.ensure_stage(
            &MEMORY_BUFFERED_IO_STAGE,
            CAP_MEMORY_BUFFERED_IO,
            StageRequirement::AtLeast(StageId::Beta),
            EFFECTS_MEMORY_BUFFERED_IO,
        )
    }

    /// Validates a capability and caches the stage decision.
    fn ensure_stage(
        &self,
        cache: &OnceCell<StageId>,
        capability: &'static str,
        requirement: StageRequirement,
        required_effects: &[&str],
    ) -> IoResult<()> {
        if let Some(stage) = cache.get() {
            record_bridge_stage_probe(capability, requirement, *stage);
            return Ok(());
        }
        match guard_io_capability(capability, requirement, required_effects) {
            Ok(guard) => {
                let stage = guard.actual_stage();
                let _ = cache.set(stage);
                record_bridge_stage_probe(capability, requirement, stage);
                Ok(())
            }
            Err(err) => Err(capability_error_to_io(capability, err)),
        }
    }
}

/// Validates filesystem watch capabilities. This adapter handles stage checks.
///
/// # Examples
///
/// ```no_run
/// use reml_runtime::io::WatcherAdapter;
///
/// let adapter = WatcherAdapter::global();
/// adapter.ensure_native_capability()?;
/// # Ok::<(), reml_runtime::io::IoError>(())
/// ```
pub struct WatcherAdapter;

impl WatcherAdapter {
    /// Returns the global instance.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::io::WatcherAdapter;
    ///
    /// let adapter = WatcherAdapter::global();
    /// let _ = adapter;
    /// ```
    pub fn global() -> &'static Self {
        static INSTANCE: OnceCell<WatcherAdapter> = OnceCell::new();
        INSTANCE.get_or_init(|| WatcherAdapter)
    }

    /// Checks the `fs.watcher.native` capability.
    ///
    /// # Errors
    ///
    /// Returns `IoError` if the capability is invalid or fails to meet the stage requirement.
    pub fn ensure_native_capability(&self) -> IoResult<()> {
        self.ensure_stage(
            &FS_WATCH_NATIVE_STAGE,
            CAP_FS_WATCH_NATIVE,
            StageRequirement::AtLeast(StageId::Beta),
            EFFECTS_WATCHER,
        )
    }

    /// Checks the `fs.watcher.recursive` capability.
    ///
    /// # Errors
    ///
    /// Returns `IoError` if the capability is invalid or fails to meet the stage requirement.
    pub fn ensure_recursive_capability(&self) -> IoResult<()> {
        self.ensure_stage(
            &FS_WATCH_RECURSIVE_STAGE,
            CAP_FS_WATCH_RECURSIVE,
            StageRequirement::Exact(StageId::Stable),
            EFFECTS_WATCHER,
        )
    }

    /// Checks the `watcher.resource_limits` capability.
    ///
    /// # Errors
    ///
    /// Returns `IoError` if the capability is invalid or fails to meet the stage requirement.
    pub fn ensure_resource_limit_capability(&self) -> IoResult<()> {
        self.ensure_stage(
            &WATCH_RESOURCE_LIMITS_STAGE,
            CAP_WATCH_RESOURCE_LIMITS,
            StageRequirement::AtLeast(StageId::Beta),
            EFFECTS_WATCHER,
        )
    }

    /// Validates a capability and caches the stage decision.
    fn ensure_stage(
        &self,
        cache: &OnceCell<StageId>,
        capability: &'static str,
        requirement: StageRequirement,
        required_effects: &[&str],
    ) -> IoResult<()> {
        if let Some(stage) = cache.get() {
            record_bridge_stage_probe(capability, requirement, *stage);
            return Ok(());
        }
        match guard_io_capability(capability, requirement, required_effects) {
            Ok(guard) => {
                let stage = guard.actual_stage();
                let _ = cache.set(stage);
                record_bridge_stage_probe(capability, requirement, stage);
                Ok(())
            }
            Err(err) => Err(capability_error_to_io(capability, err)),
        }
    }
}

/// Converts a capability validation failure into an I/O error.
fn capability_error_to_io(capability: &'static str, err: CapabilityError) -> IoError {
    IoError::new(
        IoErrorKind::SecurityViolation,
        format!("capability `{capability}` is not available: {}", err),
    )
}

/// Caches the stage for `io.fs.read`.
static IO_FS_READ_STAGE: OnceCell<StageId> = OnceCell::new();
/// Caches the stage for `io.fs.write`.
static IO_FS_WRITE_STAGE: OnceCell<StageId> = OnceCell::new();
/// Caches the stage for `fs.permissions.read`.
static FS_PERMISSIONS_READ_STAGE: OnceCell<StageId> = OnceCell::new();
/// Caches the stage for `fs.permissions.modify`.
static FS_PERMISSIONS_MODIFY_STAGE: OnceCell<StageId> = OnceCell::new();
/// Caches the stage for `fs.symlink.query`.
static FS_SYMLINK_QUERY_STAGE: OnceCell<StageId> = OnceCell::new();
/// Caches the stage for `fs.symlink.modify`.
static FS_SYMLINK_MODIFY_STAGE: OnceCell<StageId> = OnceCell::new();
/// Caches the stage for `security.fs.policy`.
static FS_POLICY_STAGE: OnceCell<StageId> = OnceCell::new();
/// Caches the stage for `memory.buffered_io`.
static MEMORY_BUFFERED_IO_STAGE: OnceCell<StageId> = OnceCell::new();
/// Caches the stage for `fs.watcher.native`.
static FS_WATCH_NATIVE_STAGE: OnceCell<StageId> = OnceCell::new();
/// Caches the stage for `fs.watcher.recursive`.
static FS_WATCH_RECURSIVE_STAGE: OnceCell<StageId> = OnceCell::new();
/// Caches the stage for `watcher.resource_limits`.
static WATCH_RESOURCE_LIMITS_STAGE: OnceCell<StageId> = OnceCell::new();

#[cfg(test)]
mod tests {
    use super::{FsAdapter, WatcherAdapter};

    #[test]
    fn fs_adapter_ensures_capabilities() {
        let adapter = FsAdapter::global();
        adapter.ensure_read_capability().unwrap();
        adapter.ensure_write_capability().unwrap();
        adapter.ensure_permissions_read().unwrap();
        adapter.ensure_permissions_modify().unwrap();
        adapter.ensure_symlink_query().unwrap();
        adapter.ensure_symlink_modify().unwrap();
        adapter.ensure_security_policy().unwrap();
        adapter.ensure_buffered_io_capability().unwrap();
    }

    #[test]
    fn watcher_adapter_ensures_capabilities() {
        let adapter = WatcherAdapter::global();
        adapter.ensure_native_capability().unwrap();
        adapter.ensure_recursive_capability().unwrap();
    }
}
