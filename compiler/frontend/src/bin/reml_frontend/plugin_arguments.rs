//! Parses plugin input sources, policies, signatures, modes, and formats, and resolves paths.
use super::plugin_fixture::resolve_plugin_registry_fixture;
use super::plugin_models::{PluginCliStage, PluginCommandInput, PluginInputRoute};
use super::remote_registry::resolve_remote_plugin_registry;
use reml_frontend::output::cli::OutputFormat;
use reml_runtime::runtime::plugin_contract::{
    PluginArtifactKind, PluginVerificationPolicyContract,
};

#[derive(Default)]
struct SourceArguments {
    bundle_path: Option<String>,
    registry_ref: Option<String>,
    registry_fixture_path: Option<String>,
}

#[derive(Default)]
struct SecurityArguments {
    policy: Option<PluginVerificationPolicyContract>,
    stage: Option<PluginCliStage>,
    approval_token: Option<String>,
    trust_store_path: Option<String>,
}

#[derive(Default)]
struct ModeArguments {
    dev_mode: bool,
    offline_mode: bool,
    locked_sha256: Option<String>,
    legacy_module_path: bool,
    artifact_kind: Option<PluginArtifactKind>,
}

/// Parses the common inputs for plugin install, verify, and dry-run.
pub(super) fn parse_plugin_command_input<'a, I>(
    subcommand: &str,
    mut iter: I,
) -> Result<(PluginCommandInput, Option<String>), Box<dyn std::error::Error>>
where
    I: Iterator<Item = &'a String>,
{
    let mut source = SourceArguments::default();
    let mut security = SecurityArguments::default();
    let mut mode = ModeArguments::default();
    let mut output = OutputFormat::Human;
    collect_arguments(
        subcommand,
        &mut iter,
        &mut source,
        &mut security,
        &mut mode,
        &mut output,
    )?;
    validate_source(subcommand, &source)?;
    let SourceArguments {
        bundle_path,
        registry_ref,
        registry_fixture_path,
    } = source;
    let SecurityArguments {
        policy,
        stage,
        approval_token,
        trust_store_path,
    } = security;
    let ModeArguments {
        dev_mode,
        offline_mode,
        locked_sha256,
        legacy_module_path,
        artifact_kind,
    } = mode;
    let (plugin_ref, route) = match registry_ref {
        Some(reference) => (reference, PluginInputRoute::Registry),
        None => (
            bundle_path.clone().ok_or_else(|| format!(
                "plugin {subcommand} には --bundle <path> または registry 参照（reml:...）が必要です"
            ))?,
            PluginInputRoute::Bundle,
        ),
    };
    if locked_sha256.is_some()
        && (route != PluginInputRoute::Registry || registry_fixture_path.is_some())
    {
        return Err("--locked-sha256 はリモートレジストリ参照に指定してください".into());
    }
    let input = PluginCommandInput {
        plugin_ref,
        bundle_path,
        registry_metadata: None,
        registry_remote_metadata: None,
        registry_fetch_evidence: None,
        route,
        policy,
        stage,
        approval_token,
        trust_store_path,
        artifact_kind,
        dev_mode,
        offline_mode,
        locked_sha256,
        legacy_module_path,
        output,
    };
    Ok((input, registry_fixture_path))
}

fn collect_arguments<'a, I>(
    subcommand: &str,
    iter: &mut I,
    source: &mut SourceArguments,
    security: &mut SecurityArguments,
    mode: &mut ModeArguments,
    output: &mut OutputFormat,
) -> Result<(), Box<dyn std::error::Error>>
where
    I: Iterator<Item = &'a String>,
{
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--bundle" | "--registry-fixture" => parse_source_option(arg, iter, source)?,
            "--policy" | "--stage" | "--approval-token" | "--trust-store" => {
                parse_security_option(arg, iter, security)?
            }
            "--dev" => {
                mode.dev_mode = true;
            }
            "--offline" => {
                mode.offline_mode = true;
            }
            "--locked-sha256" => {
                let hash = iter.next().ok_or("--locked-sha256 にSHA-256が必要です")?;
                if super::remote_snapshot::decode::<32>(hash).is_none() {
                    return Err("--locked-sha256 に16進64桁のSHA-256を指定してください".into());
                }
                mode.locked_sha256 = Some(hash.to_ascii_lowercase());
            }
            "--artifact" => {
                mode.artifact_kind = Some(match iter.next().map(String::as_str) {
                    Some("wasm") => PluginArtifactKind::Wasm,
                    Some("native") => PluginArtifactKind::Native,
                    _ => return Err("--artifact は wasm|native を指定してください".into()),
                });
            }
            "--legacy-module-path" => {
                mode.legacy_module_path = true;
            }
            "--output" | "--human" | "--json" => parse_output_option(arg, iter, output)?,
            other => parse_registry_reference(subcommand, other, &mut source.registry_ref)?,
        }
    }
    Ok(())
}

fn parse_source_option<'a, I>(
    arg: &str,
    iter: &mut I,
    source: &mut SourceArguments,
) -> Result<(), Box<dyn std::error::Error>>
where
    I: Iterator<Item = &'a String>,
{
    match arg {
        "--bundle" => {
            source.bundle_path = iter.next().cloned();
        }
        "--registry-fixture" => {
            source.registry_fixture_path = Some(
                iter.next()
                    .ok_or("--registry-fixture には fixture JSON path が必要です")?
                    .clone(),
            );
        }
        _ => unreachable!("source optionはcollect_argumentsで分類済み"),
    }
    Ok(())
}

fn parse_security_option<'a, I>(
    arg: &str,
    iter: &mut I,
    security: &mut SecurityArguments,
) -> Result<(), Box<dyn std::error::Error>>
where
    I: Iterator<Item = &'a String>,
{
    match arg {
        "--policy" => {
            let value = iter
                .next()
                .ok_or("--policy は strict|balanced|permissive を指定してください")?;
            security.policy = Some(parse_plugin_verification_policy(value)?);
        }
        "--stage" => {
            let value = iter
                .next()
                .ok_or("--stage は dev|staging|prod を指定してください")?;
            security.stage = Some(parse_plugin_cli_stage(value)?);
        }
        "--approval-token" => {
            let value = iter
                .next()
                .ok_or("--approval-token は非空の値を指定してください")?;
            let normalized = value.trim();
            if normalized.is_empty() {
                return Err("--approval-token は非空の値を指定してください".into());
            }
            security.approval_token = Some(normalized.to_string());
        }
        "--trust-store" => {
            let value = iter
                .next()
                .ok_or("--trust-store には local JSON path が必要です")?;
            if value.trim().is_empty() {
                return Err("--trust-store には local JSON path が必要です".into());
            }
            security.trust_store_path = Some(value.to_string());
        }
        _ => unreachable!("security optionはcollect_argumentsで分類済み"),
    }
    Ok(())
}

fn parse_output_option<'a, I>(
    arg: &str,
    iter: &mut I,
    output: &mut OutputFormat,
) -> Result<(), Box<dyn std::error::Error>>
where
    I: Iterator<Item = &'a String>,
{
    match arg {
        "--output" => {
            let value = iter
                .next()
                .ok_or("--output は human|json を指定してください")?;
            *output = OutputFormat::parse(value)?;
            if matches!(*output, OutputFormat::Lsp | OutputFormat::LspDerive) {
                return Err("--output は human|json のみ対応しています".into());
            }
        }
        "--human" => *output = OutputFormat::Human,
        "--json" => *output = OutputFormat::Json,
        _ => unreachable!("output optionはcollect_argumentsで分類済み"),
    }
    Ok(())
}

fn parse_registry_reference(
    subcommand: &str,
    other: &str,
    registry_ref: &mut Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    if other.starts_with("reml:") {
        if registry_ref.is_some() {
            return Err("registry 参照は 1 つだけ指定してください".into());
        }
        *registry_ref = Some(other.to_string());
    } else if !other.starts_with('-') {
        return Err(format!(
                        "plugin {subcommand} では package 依存の追加はできません: `{other}`（依存追加は `reml add {other}`、導入判定は `reml plugin {subcommand}`）"
                    )
                    .into());
    } else {
        return Err(format!("plugin {subcommand} の未知のオプション: {other}").into());
    }
    Ok(())
}

fn validate_source(
    subcommand: &str,
    source: &SourceArguments,
) -> Result<(), Box<dyn std::error::Error>> {
    if source.bundle_path.is_some() && source.registry_ref.is_some() {
        return Err(format!(
            "plugin {subcommand} では --bundle <path> と registry 参照（reml:...）は排他的です"
        )
        .into());
    }
    if source.registry_fixture_path.is_some() && source.registry_ref.is_none() {
        return Err(format!(
            "plugin {subcommand} の --registry-fixture は registry 参照（reml:...）とだけ併用できます"
        )
        .into());
    }
    Ok(())
}

pub(super) fn resolve_plugin_command_source(
    input: &mut PluginCommandInput,
    registry_fixture_path: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    if input.route == PluginInputRoute::Bundle {
        let path = std::env::current_dir()?.join(&input.plugin_ref);
        input.bundle_path = Some(path.to_string_lossy().into_owned());
        return Ok(());
    }
    if let Some(fixture_path) = registry_fixture_path {
        let fixture = resolve_plugin_registry_fixture(fixture_path, &input.plugin_ref)?;
        input.bundle_path = Some(fixture.bundle_path);
        input.registry_metadata = Some(fixture.metadata);
    } else {
        let remote = resolve_remote_plugin_registry(input)?;
        input.bundle_path = Some(remote.bundle_path);
        input.registry_metadata = Some(remote.metadata);
        input.registry_remote_metadata = Some(remote.remote_metadata);
        input.registry_fetch_evidence = Some(remote.fetch_evidence);
    }
    Ok(())
}

fn parse_plugin_verification_policy(
    value: &str,
) -> Result<PluginVerificationPolicyContract, Box<dyn std::error::Error>> {
    match value {
        "strict" => Ok(PluginVerificationPolicyContract::Strict),
        "balanced" => Ok(PluginVerificationPolicyContract::Balanced),
        "permissive" => Ok(PluginVerificationPolicyContract::Permissive),
        other => Err(format!("--policy の未知の値: {other}").into()),
    }
}

fn parse_plugin_cli_stage(value: &str) -> Result<PluginCliStage, Box<dyn std::error::Error>> {
    match value {
        "dev" => Ok(PluginCliStage::Dev),
        "staging" => Ok(PluginCliStage::Staging),
        "prod" => Ok(PluginCliStage::Prod),
        other => Err(format!("--stage の未知の値: {other}").into()),
    }
}
