use std::{borrow::Cow, env, panic};

use thiserror::Error;

/// Operation performed through the environment API.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EnvOperation {
    /// Reads an environment variable.
    Get,
    /// Sets an environment variable.
    Set,
    /// Removes an environment variable.
    Remove,
}

impl EnvOperation {
    /// Identifier used in audit records and logs.
    pub fn as_str(&self) -> &'static str {
        match self {
            EnvOperation::Get => "get",
            EnvOperation::Set => "set",
            EnvOperation::Remove => "remove",
        }
    }
}

/// Environment scope used in audit records.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EnvScope {
    /// Limited to the current process.
    Process,
    /// Applies to the current session.
    Session,
    /// Applies system-wide.
    System,
}

impl EnvScope {
    /// Identifier used in audit records and logs.
    pub fn as_str(&self) -> &'static str {
        match self {
            EnvScope::Process => "process",
            EnvScope::Session => "session",
            EnvScope::System => "system",
        }
    }
}

/// Basic platform information for the running process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformSnapshot {
    /// Operating system name from `std::env::consts::OS`.
    pub os: String,
    /// Operating system family, such as `unix` or `windows`.
    pub family: String,
    /// CPU architecture from `std::env::consts::ARCH`.
    pub arch: String,
    /// Target triple.
    pub triple: Option<String>,
    /// ID of the selected profile.
    pub profile_id: Option<String>,
    /// Standard library version.
    pub stdlib_version: Option<String>,
    /// Runtime revision identifier.
    pub runtime_revision: Option<String>,
}

impl PlatformSnapshot {
    /// Populates the fields available at runtime from `std::env::consts`.
    pub fn detect() -> Self {
        let os = env::consts::OS.to_string();
        let family = match os.as_str() {
            "linux" | "macos" | "freebsd" | "openbsd" | "android" | "ios" => "unix",
            "windows" => "windows",
            "wasm" => "wasm",
            _ => "other",
        }
        .to_string();
        Self {
            os,
            family,
            arch: env::consts::ARCH.to_string(),
            triple: None,
            profile_id: None,
            stdlib_version: None,
            runtime_revision: None,
        }
    }
}

/// Execution context associated with an `EnvError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnvContext {
    /// Operation that was performed.
    pub operation: EnvOperation,
    /// Snapshot of the execution environment.
    pub platform: PlatformSnapshot,
}

impl EnvContext {
    /// Creates an `EnvContext` from the current execution environment.
    pub fn detect(operation: EnvOperation) -> Self {
        Self {
            operation,
            platform: PlatformSnapshot::detect(),
        }
    }

    /// Attaches an explicit `PlatformSnapshot`.
    pub fn with_platform(mut self, platform: PlatformSnapshot) -> Self {
        self.platform = platform;
        self
    }
}

/// Error returned when an environment operation fails.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
#[error("{kind:?}: {message}")]
pub struct EnvError {
    /// Kind of failure.
    pub kind: EnvErrorKind,
    /// Human-readable message.
    pub message: String,
    /// Key involved in the operation.
    pub key: Option<String>,
    /// Execution context.
    pub context: Option<EnvContext>,
}

/// Categories of `EnvError`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EnvErrorKind {
    /// The requested entry was not found.
    NotFound,
    /// The operation requires additional permissions.
    PermissionDenied,
    /// Invalid encoding.
    InvalidEncoding,
    /// Unsupported platform.
    UnsupportedPlatform,
    /// I/O failure.
    IoFailure,
}

/// Errors shared by the adapter layer.
#[derive(Debug, Error)]
pub enum AdapterError {
    /// An environment operation failed.
    #[error(transparent)]
    Env(#[from] EnvError),
    /// An audit operation failed.
    #[error("audit failure: {0}")]
    Audit(#[source] Box<dyn std::error::Error + Send + Sync>),
}

/// Result type shared by the adapter layer.
pub type AdapterResult<T> = Result<T, AdapterError>;

/// Metadata passed to the auditor.
#[derive(Copy, Clone, Debug)]
pub struct EnvMutationArgs<'a> {
    /// Kind of operation.
    pub operation: EnvOperation,
    /// Scope of the audited operation.
    pub scope: EnvScope,
    /// Key targeted by the operation.
    pub key: &'a str,
    /// Identity of the requester.
    pub requested_by: &'a str,
}

/// Event outcome that an `EnvAuditor` can record.
#[derive(Clone, Debug)]
pub enum EnvMutationResult<'a> {
    /// The operation succeeded.
    Success,
    /// The operation failed with the given reason.
    Failure(Cow<'a, str>),
}

impl<'a> EnvMutationResult<'a> {
    /// Returns the status to include in audit metadata.
    pub fn status(&self) -> &'static str {
        match self {
            EnvMutationResult::Success => "success",
            EnvMutationResult::Failure(_) => "failure",
        }
    }

    /// Returns the reason for a failure, if present.
    pub fn failure_reason(&self) -> Option<&str> {
        if let EnvMutationResult::Failure(reason) = self {
            Some(reason.as_ref())
        } else {
            None
        }
    }
}

/// Audit trait implemented by types such as `AuditContext`.
pub trait EnvAuditor {
    /// Error type returned by audit operations.
    type AuditError: std::error::Error + Send + Sync + 'static;

    /// Audits an environment variable mutation.
    fn audit_env_mutation(
        &self,
        args: EnvMutationArgs<'_>,
        result: EnvMutationResult<'_>,
    ) -> Result<(), Self::AuditError>;
}

/// Handle that supplies audit information to `set_env` and `remove_env`.
#[derive(Copy, Clone, Debug)]
pub struct EnvAuditHandle<'a, A>
where
    A: EnvAuditor,
{
    /// Auditor implementation.
    pub auditor: &'a A,
    /// Audit metadata.
    pub args: EnvMutationArgs<'a>,
}

impl<'a, A> EnvAuditHandle<'a, A>
where
    A: EnvAuditor,
{
    /// Creates an audit handle.
    pub fn new(auditor: &'a A, args: EnvMutationArgs<'a>) -> Self {
        Self { auditor, args }
    }
}

/// Reads an environment variable and returns an `EnvError` on failure.
pub fn get_env(key: &str, context: EnvContext) -> Result<Option<String>, EnvError> {
    ensure_valid_key(key, &context)?;
    match env::var(key) {
        Ok(value) => Ok(Some(value)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(env::VarError::NotUnicode(_)) => Err(build_env_error(
            EnvErrorKind::InvalidEncoding,
            "環境変数の値が UTF-8 ではありません",
            Some(key.to_string()),
            &context,
        )),
    }
}

/// Sets an environment variable and reports the `EnvMutation` when given an audit handle.
pub fn set_env<A>(
    key: &str,
    value: &str,
    context: EnvContext,
    audit: Option<&EnvAuditHandle<'_, A>>,
) -> AdapterResult<()>
where
    A: EnvAuditor,
{
    if let Err(err) = ensure_valid_key(key, &context) {
        log_result(
            audit,
            EnvMutationResult::Failure(Cow::Owned(err.message.clone())),
        )?;
        return Err(err.into());
    }
    if let Err(err) = ensure_valid_value(value, &context) {
        log_result(
            audit,
            EnvMutationResult::Failure(Cow::Owned(err.message.clone())),
        )?;
        return Err(err.into());
    }

    if let Err(panic_err) = panic::catch_unwind(|| env::set_var(key, value)) {
        let message = format!("set_var が panic しました: {:?}", panic_err);
        log_result(
            audit,
            EnvMutationResult::Failure(Cow::Owned(message.clone())),
        )?;
        return Err(EnvError {
            kind: EnvErrorKind::IoFailure,
            message,
            key: Some(key.to_string()),
            context: Some(context.clone()),
        }
        .into());
    }

    log_result(audit, EnvMutationResult::Success)?;
    Ok(())
}

/// Removes an environment variable. An absent variable counts as success.
pub fn remove_env<A>(
    key: &str,
    context: EnvContext,
    audit: Option<&EnvAuditHandle<'_, A>>,
) -> AdapterResult<()>
where
    A: EnvAuditor,
{
    if let Err(err) = ensure_valid_key(key, &context) {
        log_result(
            audit,
            EnvMutationResult::Failure(Cow::Owned(err.message.clone())),
        )?;
        return Err(err.into());
    }

    if let Err(panic_err) = panic::catch_unwind(|| env::remove_var(key)) {
        let message = format!("remove_var が panic しました: {:?}", panic_err);
        log_result(
            audit,
            EnvMutationResult::Failure(Cow::Owned(message.clone())),
        )?;
        return Err(EnvError {
            kind: EnvErrorKind::IoFailure,
            message,
            key: Some(key.to_string()),
            context: Some(context.clone()),
        }
        .into());
    }

    log_result(audit, EnvMutationResult::Success)?;
    Ok(())
}

fn log_result<A>(
    audit: Option<&EnvAuditHandle<'_, A>>,
    result: EnvMutationResult<'_>,
) -> AdapterResult<()>
where
    A: EnvAuditor,
{
    if let Some(handle) = audit {
        handle
            .auditor
            .audit_env_mutation(handle.args, result)
            .map_err(|err| AdapterError::Audit(Box::new(err)))?;
    }
    Ok(())
}

fn ensure_valid_key(key: &str, context: &EnvContext) -> Result<(), EnvError> {
    if key.is_empty() {
        return Err(build_env_error(
            EnvErrorKind::InvalidEncoding,
            "キーは空にできません",
            None,
            context,
        ));
    }
    if key.contains('\0') {
        return Err(build_env_error(
            EnvErrorKind::InvalidEncoding,
            "キーに NULL バイトを含めることはできません",
            Some(key.to_string()),
            context,
        ));
    }
    Ok(())
}

fn ensure_valid_value(value: &str, context: &EnvContext) -> Result<(), EnvError> {
    if value.contains('\0') {
        return Err(build_env_error(
            EnvErrorKind::InvalidEncoding,
            "値に NULL バイトを含めることはできません",
            None,
            context,
        ));
    }
    Ok(())
}

fn build_env_error(
    kind: EnvErrorKind,
    message: impl Into<String>,
    key: Option<String>,
    context: &EnvContext,
) -> EnvError {
    EnvError {
        kind,
        message: message.into(),
        key,
        context: Some(context.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct RecordingAuditor {
        events: RefCell<Vec<Recorded>>,
    }

    struct Recorded {
        key: String,
        status: String,
    }

    impl RecordingAuditor {
        fn new() -> Self {
            Self {
                events: RefCell::new(Vec::new()),
            }
        }

        fn take(&self) -> Vec<Recorded> {
            self.events.replace(Vec::new())
        }
    }

    impl EnvAuditor for RecordingAuditor {
        type AuditError = std::convert::Infallible;

        fn audit_env_mutation(
            &self,
            args: EnvMutationArgs<'_>,
            result: EnvMutationResult<'_>,
        ) -> Result<(), Self::AuditError> {
            let status = match result {
                EnvMutationResult::Success => "success".to_string(),
                EnvMutationResult::Failure(message) => message.into_owned(),
            };
            self.events.borrow_mut().push(Recorded {
                key: args.key.to_string(),
                status,
            });
            Ok(())
        }
    }

    fn env_handle<'a, A: EnvAuditor>(
        auditor: &'a A,
        args: EnvMutationArgs<'a>,
    ) -> EnvAuditHandle<'a, A> {
        EnvAuditHandle::new(auditor, args)
    }

    #[test]
    fn set_env_audits_success() {
        let auditor = RecordingAuditor::new();
        let handle = env_handle(
            &auditor,
            EnvMutationArgs {
                operation: EnvOperation::Set,
                scope: EnvScope::Process,
                key: "REML_ADAPTER_TEST",
                requested_by: "test",
            },
        );
        let ctx = EnvContext::detect(EnvOperation::Set);
        set_env(handle.args.key, "value", ctx, Some(&handle)).unwrap();
        let events = auditor.take();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].status, "success");
        assert_eq!(events[0].key, "REML_ADAPTER_TEST");
        std::env::remove_var("REML_ADAPTER_TEST");
    }

    #[test]
    fn set_env_invalid_key_logs_failure() {
        let auditor = RecordingAuditor::new();
        let handle = env_handle(
            &auditor,
            EnvMutationArgs {
                operation: EnvOperation::Set,
                scope: EnvScope::Process,
                key: "has\0null",
                requested_by: "test",
            },
        );
        let ctx = EnvContext::detect(EnvOperation::Set);
        let result = set_env(handle.args.key, "value", ctx, Some(&handle));
        assert!(result.is_err());
        let events = auditor.take();
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0].status,
            "キーに NULL バイトを含めることはできません"
        );
    }
}
