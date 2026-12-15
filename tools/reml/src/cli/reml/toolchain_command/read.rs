//! Uses a borrowed home resolver for list and verify while the entry point owns allowed capabilities.
use super::super::{command_failed, fail};
use reml_execution::toolchain::{list_installed_toolchains, verify_installed_toolchain};
use std::path::PathBuf;

pub(super) fn list(home_required: &impl Fn() -> PathBuf, output: &str) {
    let ids =
        list_installed_toolchains(&home_required()).unwrap_or_else(|error| command_failed(error));
    if output == "json" {
        println!("{}", serde_json::json!({"toolchains":ids}));
    } else {
        for id in ids {
            println!("{id}");
        }
    }
}

pub(super) fn verify(
    value: Option<String>,
    home_required: &impl Fn() -> PathBuf,
    public_key: Option<String>,
    allowed_capabilities: &[String],
    output: &str,
) {
    let id = value.unwrap_or_else(|| fail("toolchain.profile.missing".into()));
    let manifest = verify_installed_toolchain(
        &home_required(),
        &id,
        &public_key.unwrap_or_else(|| fail("toolchain.public_key.missing".into())),
        allowed_capabilities,
    )
    .unwrap_or_else(|error| command_failed(error));
    if output == "json" {
        println!("{}", serde_json::json!({"valid":true,"manifest":manifest}));
    } else {
        println!("valid {id}");
    }
}
