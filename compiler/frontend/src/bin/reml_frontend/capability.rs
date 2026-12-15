//! Capability command arguments, registry access, output formats, and metadata and security display.
use super::cli_entry::validate_public_cli_protocol;
use reml_frontend::output::cli::OutputFormat;
use reml_runtime::CapabilityRegistry;
use reml_runtime_core::capability::{
    CapabilityDescriptor, CapabilityIsolationLevel, CapabilityMetadata, CapabilityPermission,
    CapabilityProvider, CapabilitySecurityMetadata, CapabilityTimestamp,
};
use std::env;

/// Detects and handles the capability subcommand.
pub(super) fn try_run_capability_command() -> Result<bool, Box<dyn std::error::Error>> {
    let mut argv = env::args();
    let _program_name = argv.next();
    let args: Vec<String> = argv.collect();
    if args.first().map(|arg| arg.as_str()) != Some("--capability") {
        return Ok(false);
    }
    validate_public_cli_protocol()?;
    let mut iter = args.iter().skip(1);
    let subcommand = iter
        .next()
        .ok_or("--capability には describe などのサブコマンドを指定してください")?;
    match subcommand.as_str() {
        "describe" => {
            let capability_id = iter
                .next()
                .ok_or("--capability describe には Capability ID が必要です")?
                .to_string();
            let mut format = OutputFormat::Json;
            parse_output(&mut iter, &mut format)?;
            run_capability_describe(&capability_id, format)?;
            Ok(true)
        }
        other => Err(format!("--capability {other} は未サポートです").into()),
    }
}

/// Runs capability describe and prints the result.
fn run_capability_describe(
    capability_id: &str,
    format: OutputFormat,
) -> Result<(), Box<dyn std::error::Error>> {
    let registry = CapabilityRegistry::registry();
    let descriptor = registry
        .describe(capability_id)
        .map_err(|err| format!("Capability `{capability_id}` の取得に失敗しました: {err}"))?;
    emit_descriptor(&descriptor, format)?;
    Ok(())
}

fn parse_output<'a, I: Iterator<Item = &'a String>>(
    iter: &mut I,
    format: &mut OutputFormat,
) -> Result<(), Box<dyn std::error::Error>> {
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--output" => {
                let value = iter.next().ok_or(
                            "--capability describe --output には human/json/lsp/lsp-derive を指定してください",
                        )?;
                *format = OutputFormat::parse(value)?;
            }
            "--human" => *format = OutputFormat::Human,
            "--json" => *format = OutputFormat::Json,
            other => {
                return Err(format!("--capability describe の未知のオプション: {other}").into())
            }
        }
    }
    Ok(())
}

fn emit_descriptor(
    descriptor: &CapabilityDescriptor,
    format: OutputFormat,
) -> Result<(), Box<dyn std::error::Error>> {
    match format {
        OutputFormat::Json => {
            let body = serde_json::to_string_pretty(descriptor)?;
            println!("{body}");
        }
        OutputFormat::Human => print_capability_descriptor_human(descriptor),
        OutputFormat::Lsp => {
            return Err("--capability describe では LSP 出力をサポートしていません".into())
        }
        OutputFormat::LspDerive => {
            return Err("--capability describe では lsp-derive 出力をサポートしていません".into())
        }
    }
    Ok(())
}

/// Displays a human-readable capability descriptor.
pub(super) fn print_capability_descriptor_human(descriptor: &CapabilityDescriptor) {
    let metadata = print_identity(descriptor);
    print_security(&metadata.security);
}

fn print_identity(descriptor: &CapabilityDescriptor) -> &CapabilityMetadata {
    println!("Capability: {}", descriptor.id);
    println!("  stage: {}", descriptor.stage().as_str());
    if descriptor.effect_scope().is_empty() {
        println!("  effect_scope: (none)");
    } else {
        println!(
            "  effect_scope: [{}]",
            descriptor
                .effect_scope()
                .iter()
                .map(|effect| effect.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let metadata = descriptor.metadata();
    println!(
        "  provider: {}",
        format_capability_provider(&metadata.provider)
    );
    if let Some(path) = metadata.manifest_path.as_ref() {
        println!("  manifest_path: {}", path.display());
    }
    if let Some(timestamp) = metadata.last_verified_at {
        println!(
            "  last_verified_at: {}",
            format_capability_timestamp(timestamp)
        );
    }
    metadata
}

fn print_security(security: &CapabilitySecurityMetadata) {
    println!(
        "  security.audit_required: {}",
        if security.audit_required {
            "true"
        } else {
            "false"
        }
    );
    println!(
        "  security.isolation_level: {}",
        format_isolation_level(&security.isolation_level)
    );
    if security.permissions.is_empty() {
        println!("  security.permissions: (none)");
    } else {
        println!("  security.permissions:");
        for permission in &security.permissions {
            println!("    - {}", format_permission(permission));
        }
    }
    if let Some(policy) = &security.policy {
        println!("  security.policy: {policy}");
    }
    if let Some(profile) = &security.sandbox_profile {
        println!(
            "  security.sandbox: {}{}",
            profile.name,
            profile
                .version
                .as_ref()
                .map(|version| format!(" v{version}"))
                .unwrap_or_default()
        );
    }
    if let Some(signature) = &security.signature {
        println!(
            "  security.signature: issuer={:?}, algorithm={:?}, digest={:?}",
            signature.issuer, signature.algorithm, signature.digest
        );
    }
}

/// Formats the capability provider for CLI output.
fn format_capability_provider(provider: &CapabilityProvider) -> String {
    match provider {
        CapabilityProvider::Core => "core".to_string(),
        CapabilityProvider::Plugin { package, version } => {
            let mut label = format!("plugin:{package}");
            if let Some(version) = version {
                label.push('@');
                label.push_str(version);
            }
            label
        }
        CapabilityProvider::ExternalBridge { name, version } => {
            let mut label = format!("bridge:{name}");
            if let Some(version) = version {
                label.push('@');
                label.push_str(version);
            }
            label
        }
        CapabilityProvider::RuntimeComponent { name } => {
            format!("runtime:{name}")
        }
    }
}

/// Formats the capability verification timestamp.
fn format_capability_timestamp(timestamp: CapabilityTimestamp) -> String {
    format!(
        "{}.{:09}s (unix)",
        timestamp.seconds,
        timestamp.nanos.max(0)
    )
}

/// Returns the string for the capability's isolation level.
fn format_isolation_level(level: &CapabilityIsolationLevel) -> &'static str {
    match level {
        CapabilityIsolationLevel::None => "none",
        CapabilityIsolationLevel::Sandboxed => "sandboxed",
        CapabilityIsolationLevel::FullIsolation => "full_isolation",
    }
}

/// Formats the capability allowlist for CLI output.
fn format_permission(permission: &CapabilityPermission) -> String {
    match permission {
        CapabilityPermission::ReadConfig => "read_config".to_string(),
        CapabilityPermission::WriteConfig => "write_config".to_string(),
        CapabilityPermission::FileSystem { pattern } => {
            format!("filesystem({pattern})")
        }
        CapabilityPermission::Network { pattern } => format!("network({pattern})"),
        CapabilityPermission::Runtime { operation } => {
            format!("runtime({operation})")
        }
    }
}

#[cfg(test)]
#[path = "capability_tests.rs"]
mod tests;
