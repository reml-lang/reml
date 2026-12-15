//! Existing semantic-query argument loop. The caller owns state and the iterator.
use reml_mir::{is_canonical_capability_id, CapabilityStage};
use reml_frontend::typeck::RuntimeCapability;
use std::path::PathBuf;
pub(super) fn parse_arguments(
    args: &mut impl Iterator<Item = String>,
    function: &mut Option<String>,
    input: &mut Option<PathBuf>,
    trait_lock: &mut Option<PathBuf>,
    trait_artifacts: &mut Vec<PathBuf>,
    capabilities: &mut Vec<RuntimeCapability>,
) -> Result<(), Box<dyn std::error::Error>> {
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--function" => {
                *function = Some(args.next().ok_or("--function には値が必要です")?);
            }
            "--trait-lock" => {
                *trait_lock = Some(PathBuf::from(
                    args.next().ok_or("--trait-lock には値が必要です")?,
                ));
            }
            "--trait-artifact" => {
                trait_artifacts.push(PathBuf::from(
                    args.next().ok_or("--trait-artifact には値が必要です")?,
                ));
            }
            "--capability" => {
                let value = args
                    .next()
                    .ok_or("--capability には ID または ID@STAGE が必要です")?;
                let (id, stage) = value.split_once('@').unwrap_or((&value, "stable"));
                if !is_canonical_capability_id(id) {
                    return Err(format!("正準の Capability ID ではありません `{id}`").into());
                }
                let stage = CapabilityStage::parse(stage)
                    .ok_or_else(|| format!("不明な Capability Stage です `{stage}`"))?;
                capabilities.push(RuntimeCapability::new(id, stage.as_str().parse()?));
            }
            value if value.starts_with('-') => {
                return Err(format!("semantic-query の未対応オプションです: {value}").into());
            }
            value if input.is_none() => *input = Some(PathBuf::from(value)),
            value => return Err(format!("入力ファイルが複数あります: {value}").into()),
        }
    }
    Ok(())
}
