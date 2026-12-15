//! Parses and owns host configuration arguments. The entry point performs configuration I/O later.
use super::capability_settings::push_runtime_capability;
use reml_contracts::target_profile::TargetProfileDocument;
use reml_frontend::typeck::RuntimeCapability;
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct HostInputs {
    pub(super) runtime_capabilities: Vec<RuntimeCapability>,
    pub(super) config_path: Option<PathBuf>,
    pub(super) manifest_path: Option<PathBuf>,
    pub(super) manifest_sha256: Option<String>,
    pub(super) validate_manifest_capabilities: bool,
    pub(super) target_profile: Option<TargetProfileDocument>,
}

pub(super) fn parse_argument<I: Iterator<Item = String>>(
    flag: &str,
    args: &mut I,
    options: &mut HostInputs,
) -> Result<bool, Box<dyn std::error::Error>> {
    match flag {
        "--runtime-capabilities" => {
            let value = args
                .next()
                .ok_or("--runtime-capabilities は値を伴う必要があります")?;
            for entry in value.split(',') {
                let trimmed = entry.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Some(capability) = RuntimeCapability::parse(trimmed) {
                    push_runtime_capability(&mut options.runtime_capabilities, capability);
                } else {
                    eprintln!(
                            "[CONFIG] `--runtime-capabilities {trimmed}` が Capability として解析できませんでした"
                        );
                }
            }
        }
        "--config" => {
            let path = args.next().ok_or("--config はパスを伴う必要があります")?;
            options.config_path = Some(PathBuf::from(&path));
        }
        "--manifest" => {
            let path = args.next().ok_or("--manifest はパスを伴う必要があります")?;
            options.manifest_path = Some(PathBuf::from(&path));
        }
        "--manifest-sha256" => {
            options.manifest_sha256 =
                Some(args.next().ok_or("--manifest-sha256 requires a value")?);
        }
        "--validate-manifest-capabilities" => options.validate_manifest_capabilities = true,
        "--resolved-target-profile" => {
            let body = args
                .next()
                .ok_or("--resolved-target-profile には定義を指定してください")?;
            let profile: TargetProfileDocument = serde_json::from_str(&body)?;
            profile.validate()?;
            options.target_profile = Some(profile);
        }
        _ => return Ok(false),
    }
    Ok(true)
}
