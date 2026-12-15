use crate::capability::PluginCapabilityClass;
use crate::config::manifest::Manifest;
use crate::runtime::plugin::PluginError;
use crate::stage::{StageId, StageRequirement};
use std::path::Path;

/// Identifier for a running plugin.
///
/// Holds the information the runtime needs to refer to a loaded plugin.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin_bridge::PluginInstance;
/// let instance = PluginInstance {
///     plugin_id: "example".to_string(),
/// };
/// assert_eq!(instance.plugin_id, "example");
/// ```
#[derive(Debug, Clone)]
pub struct PluginInstance {
    /// Plugin ID.
    pub plugin_id: String,
}

/// Input to a plugin call.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin_bridge::PluginInvokeRequest;
/// let request = PluginInvokeRequest {
///     entrypoint: "plugin.echo".to_string(),
///     payload: vec![1, 2, 3],
/// };
/// assert_eq!(request.payload.len(), 3);
/// ```
#[derive(Debug, Clone)]
pub struct PluginInvokeRequest {
    /// Entry point name.
    pub entrypoint: String,
    /// Binary payload.
    pub payload: Vec<u8>,
}

/// Output of a plugin call.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin_bridge::PluginInvokeResponse;
/// let response = PluginInvokeResponse { payload: vec![42] };
/// assert_eq!(response.payload, vec![42]);
/// ```
#[derive(Debug, Clone)]
pub struct PluginInvokeResponse {
    /// Binary payload.
    pub payload: Vec<u8>,
}

/// Request to load a plugin.
///
/// Holds a manifest reference and Wasm runtime metadata.
pub struct PluginLoadRequest<'a> {
    /// Referenced manifest.
    pub manifest: &'a Manifest,
    /// Bundle hash.
    pub bundle_hash: Option<&'a str>,
    /// The module path.
    pub module_path: Option<&'a Path>,
    /// Optional expected module digest (`sha256:<hex>`).
    pub expected_module_digest: Option<&'a str>,
    /// Sandbox settings derived from the class's minimum requirements.
    pub sandbox_constraint: PluginSandboxConstraint,
}

/// Network access restrictions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PluginSandboxNetworkAccess {
    /// Denies network access.
    None,
    /// Allows restricted network access.
    Restricted,
    /// Allows unrestricted network access.
    Full,
}

/// File access restrictions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PluginSandboxFileAccess {
    /// Denies file access.
    None,
    /// Allows read-only access within the permitted scope.
    ReadOnlyScoped,
    /// Allows restricted access.
    Restricted,
    /// Allows unrestricted access.
    Full,
}

/// Sandbox configuration resolved against the class's minimum requirements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginSandboxConstraint {
    /// Plugin capability class.
    pub capability_class: PluginCapabilityClass,
    /// Network access restrictions.
    pub network_access: PluginSandboxNetworkAccess,
    /// File access restrictions.
    pub file_access: PluginSandboxFileAccess,
    /// Memory limit in MB.
    pub memory_limit_mb: Option<u64>,
    /// CPU time limit in milliseconds.
    pub cpu_limit_millis: Option<u64>,
    /// Whether audit metadata is present.
    pub audit_required_satisfied: bool,
    /// Whether an explicit approval token is present.
    pub approval_token_present: bool,
}

impl PluginSandboxConstraint {
    /// Validates the class's minimum requirements.
    pub fn validate_for_plugin(self, plugin_id: &str) -> Result<(), PluginError> {
        match self.capability_class {
            PluginCapabilityClass::Safe => {
                if self.network_access > PluginSandboxNetworkAccess::None {
                    return Err(PluginError::PolicyViolation {
                        message: format!(
                            "plugin `{plugin_id}`: safe class では network_access=none が必要です"
                        ),
                    });
                }
                if self.file_access > PluginSandboxFileAccess::ReadOnlyScoped {
                    return Err(PluginError::PolicyViolation {
                        message: format!(
                            "plugin `{plugin_id}`: safe class では file_access=read_only_scoped 以下が必要です"
                        ),
                    });
                }
                if self.memory_limit_mb.is_none() || self.cpu_limit_millis.is_none() {
                    return Err(PluginError::PolicyViolation {
                        message: format!(
                            "plugin `{plugin_id}`: safe class では memory/cpu 上限が必須です"
                        ),
                    });
                }
            }
            PluginCapabilityClass::Privileged => {
                if self.network_access > PluginSandboxNetworkAccess::Restricted {
                    return Err(PluginError::PolicyViolation {
                        message: format!(
                            "plugin `{plugin_id}`: privileged class では network_access=restricted 以下が必要です"
                        ),
                    });
                }
                if self.file_access > PluginSandboxFileAccess::Restricted {
                    return Err(PluginError::PolicyViolation {
                        message: format!(
                            "plugin `{plugin_id}`: privileged class では file_access=restricted 以下が必要です"
                        ),
                    });
                }
                if !self.audit_required_satisfied {
                    return Err(PluginError::PolicyViolation {
                        message: format!(
                            "plugin `{plugin_id}`: privileged class では監査情報が必須です"
                        ),
                    });
                }
            }
            PluginCapabilityClass::Unsafe => {
                if !self.audit_required_satisfied {
                    return Err(PluginError::PolicyViolation {
                        message: format!(
                            "plugin `{plugin_id}`: unsafe class では監査情報が必須です"
                        ),
                    });
                }
                if !self.approval_token_present {
                    return Err(PluginError::PolicyViolation {
                        message: format!(
                            "plugin `{plugin_id}`: unsafe class では approval token が必須です"
                        ),
                    });
                }
            }
        }
        Ok(())
    }
}

/// Common interface for plugin execution bridges.
///
/// Abstracts loading, calling, and unloading across execution environments.
///
/// # Examples
///
/// ```
/// use reml_runtime::runtime::plugin::PluginError;
/// use reml_runtime::runtime::plugin_bridge::{
///     PluginExecutionBridge, PluginInstance, PluginInvokeRequest, PluginInvokeResponse,
///     PluginLoadRequest,
/// };
///
/// struct NoopBridge;
///
/// impl PluginExecutionBridge for NoopBridge {
///     fn load(&self, _request: PluginLoadRequest) -> Result<PluginInstance, PluginError> {
///         Ok(PluginInstance {
///             plugin_id: "noop".to_string(),
///         })
///     }
///
///     fn invoke(
///         &self,
///         _instance: &PluginInstance,
///         request: PluginInvokeRequest,
///     ) -> Result<PluginInvokeResponse, PluginError> {
///         Ok(PluginInvokeResponse {
///             payload: request.payload,
///         })
///     }
///
///     fn unload(&self, _instance: PluginInstance) -> Result<(), PluginError> {
///         Ok(())
///     }
/// }
/// ```
pub trait PluginExecutionBridge: Send + Sync {
    /// Loads a plugin.
    fn load(&self, request: PluginLoadRequest) -> Result<PluginInstance, PluginError>;

    /// Invokes a plugin.
    fn invoke(
        &self,
        instance: &PluginInstance,
        request: PluginInvokeRequest,
    ) -> Result<PluginInvokeResponse, PluginError>;

    /// Unloads a plugin.
    fn unload(&self, instance: PluginInstance) -> Result<(), PluginError>;
}

pub(crate) fn stage_from_requirement(requirement: StageRequirement) -> StageId {
    match requirement {
        StageRequirement::Exact(stage) | StageRequirement::AtLeast(stage) => stage,
    }
}
