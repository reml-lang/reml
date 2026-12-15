//! Registers type-checking settings for CLI commands, preserving caller clone and registration order and the existing global state.
use reml_frontend::typeck::{self, InstallConfigError, TypecheckConfig};

/// Registers `TypecheckConfig` globally.
pub(super) fn install_typecheck_config(config: &TypecheckConfig) -> Result<(), InstallConfigError> {
    match typeck::install_config(config.clone()) {
        Ok(()) => Ok(()),
        Err(InstallConfigError::AlreadyInstalled) => Ok(()),
    }
}
