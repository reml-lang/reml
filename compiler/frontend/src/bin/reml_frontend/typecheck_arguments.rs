//! CLI arguments for type checking. Borrows only row, stage, recovery, and profile settings.
use super::configuration_values::parse_on_off;
use reml_frontend::typeck::StageId;
use reml_frontend::typeck::StageRequirement;
use reml_frontend::typeck::TypeRowMode;
use std::path::PathBuf;
use std::str::FromStr;

#[derive(Default)]
pub(super) struct TypecheckOptions {
    pub(super) row_mode: Option<TypeRowMode>,
    pub(super) runtime_stage: Option<StageRequirement>,
    pub(super) runtime_stage_source: Option<&'static str>,
    pub(super) capability_stage: Option<StageRequirement>,
    pub(super) capability_stage_source: Option<&'static str>,
    pub(super) cli_stage_override: Option<StageId>,
    pub(super) recover_expected_tokens: Option<bool>,
    pub(super) recover_context: Option<bool>,
    pub(super) recover_max_suggestions: Option<usize>,
    pub(super) production_lints: bool,
    pub(super) comptime_cache_directory: Option<PathBuf>,
    pub(super) comptime_target: Option<String>,
    pub(super) incremental_cache_directory: Option<PathBuf>,
}

pub(super) fn parse_argument<I: Iterator<Item = String>>(
    flag: &str,
    args: &mut I,
    options: &mut TypecheckOptions,
) -> Result<bool, Box<dyn std::error::Error>> {
    match flag {
        "--type-row-mode" => {
            let value = args
                .next()
                .ok_or("--type-row-mode は値を伴う必要があります")?;
            options.row_mode = Some(
                TypeRowMode::from_str(&value)
                    .map_err(|err| format!("--type-row-mode の値 `{value}` が不正です: {err}"))?,
            );
        }
        "--comptime-cache-dir" => {
            options.comptime_cache_directory = Some(
                args.next()
                    .ok_or("--comptime-cache-dir には保存先を指定してください")?
                    .into(),
            );
        }
        "--comptime-target" => {
            options.comptime_target = Some(
                args.next()
                    .ok_or("--comptime-target には対象ターゲットを指定してください")?,
            );
        }
        "--incremental-cache-dir" => {
            options.incremental_cache_directory = Some(
                args.next()
                    .ok_or("--incremental-cache-dir には保存先を指定してください")?
                    .into(),
            );
        }
        "--effect-stage-runtime" => {
            let value = args
                .next()
                .ok_or("--effect-stage-runtime は stage 名を伴う必要があります")?;
            options.runtime_stage = Some(StageId::from_str(&value).map(StageRequirement::AtLeast)?);
            options.runtime_stage_source = Some("--effect-stage-runtime");
        }
        "--effect-stage-capability" => {
            let value = args
                .next()
                .ok_or("--effect-stage-capability は stage 名を伴う必要があります")?;
            options.capability_stage =
                Some(StageId::from_str(&value).map(StageRequirement::AtLeast)?);
            options.capability_stage_source = Some("--effect-stage-capability");
        }
        "--effect-stage" => {
            let value = args
                .next()
                .ok_or("--effect-stage は stage 名を伴う必要があります")?;
            let stage = StageId::from_str(&value)?;
            options.cli_stage_override = Some(stage.clone());
            let requirement = StageRequirement::Exact(stage);
            options.runtime_stage = Some(requirement.clone());
            options.runtime_stage_source = Some("--effect-stage");
            options.capability_stage = Some(requirement);
            options.capability_stage_source = Some("--effect-stage");
        }
        "--recover-expected-tokens" => {
            let value = args
                .next()
                .ok_or("--recover-expected-tokens は on/off の値を伴う必要があります")?;
            options.recover_expected_tokens = Some(parse_on_off(&value)?);
        }
        "--recover-context" => {
            let value = args
                .next()
                .ok_or("--recover-context は on/off の値を伴う必要があります")?;
            options.recover_context = Some(parse_on_off(&value)?);
        }
        "--recover-max-suggestions" => {
            let value = args
                .next()
                .ok_or("--recover-max-suggestions は数値を伴う必要があります")?;
            options.recover_max_suggestions = Some(value.parse::<usize>().map_err(|_| {
                format!("--recover-max-suggestions の値 `{value}` は整数ではありません")
            })?);
        }
        "--build-profile" => {
            let value = args
                .next()
                .ok_or("--build-profile は dev|test|release|production を伴う必要があります")?;
            options.production_lints = match value.as_str() {
                    "dev" | "test" => false,
                    "release" | "production" => true,
                    _ => {
                        return Err(format!(
                            "--build-profile の値 `{value}` は dev|test|release|production のいずれかである必要があります"
                        )
                        .into())
                    }
                };
        }
        _ => return Ok(false),
    }
    Ok(true)
}
