//! Preserves request field evaluation order and request and manifest ownership for install and update.
use super::super::{command_failed, fail};
use reml_execution::toolchain::{install_toolchain, ToolchainInstallRequest};
use std::path::PathBuf;

pub(super) fn run(
    manifest_source: Option<String>,
    home_required: &impl Fn() -> PathBuf,
    public_key: Option<String>,
    allowed_capabilities: Vec<String>,
    output: &str,
) {
    let request = ToolchainInstallRequest {
        manifest_source: manifest_source
            .unwrap_or_else(|| fail("toolchain.manifest.missing".into())),
        home: home_required(),
        public_key_hex: public_key.unwrap_or_else(|| fail("toolchain.public_key.missing".into())),
        allowed_capabilities,
    };
    let manifest = install_toolchain(&request).unwrap_or_else(|error| command_failed(error));
    if output == "json" {
        println!(
            "{}",
            serde_json::to_string_pretty(&manifest).expect("toolchain")
        );
    } else {
        println!("installed {}", manifest.profile_id);
    }
}
