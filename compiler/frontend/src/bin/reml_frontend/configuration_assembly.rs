//! Infers the target and assembles type-checking settings. The entry point controls I/O order and consumes the builder.
use super::configuration_values::convert_stage_id;
use super::run_settings::RunSettings;
use super::typecheck_arguments::TypecheckOptions;
use reml_adapter::target;
use reml_adapter::target::TargetInference;
use reml_frontend::typeck::NativeTargetContext;
use reml_frontend::typeck::RecoverConfig;
use reml_frontend::typeck::RuntimeCapability;
use reml_frontend::typeck::StageContext;
use reml_frontend::typeck::TypecheckConfig;
use reml_frontend::typeck::TypecheckConfigBuilder;
use reml_runtime_core::stage::StageId as RuntimeStageId;

pub(super) fn infer_target() -> (TargetInference, usize) {
    match target::infer_target_from_env() {
        Ok(inference) => (inference, 0),
        Err(err) => {
            eprintln!("[TARGET] 環境からのターゲット推論に失敗しました: {err}");
            (TargetInference::host_default(), 1)
        }
    }
}

pub(super) fn prepare_typecheck(
    options: &TypecheckOptions,
    run_config: &mut RunSettings,
    runtime_capabilities: &[RuntimeCapability],
    target_inference: &TargetInference,
) -> TypecheckConfigBuilder {
    let stage_context =
        resolve_stage_settings(options, run_config, runtime_capabilities, target_inference);
    let recover = RecoverConfig {
        emit_expected_tokens: options.recover_expected_tokens.unwrap_or(true),
        emit_context: options.recover_context.unwrap_or(true),
        max_suggestions: options.recover_max_suggestions.unwrap_or(3),
    };
    let mut builder = TypecheckConfig::builder()
        .effect_context(stage_context)
        .recover(recover)
        .experimental_effects(run_config.experimental_effects)
        .runtime_capabilities(runtime_capabilities.to_vec())
        .native_target(NativeTargetContext {
            triple: target_inference.profile.triple.clone(),
            os: target_inference.profile.os.clone(),
            family: target_inference.profile.family.clone(),
            arch: target_inference.profile.arch.clone(),
        })
        .production_lints(options.production_lints)
        .trace_enabled(run_config.trace);
    if let Some(requirement) = &options.capability_stage {
        builder = builder.attribute_capability_grant_from(
            requirement.base_stage().clone(),
            options
                .capability_stage_source
                .unwrap_or("typecheck.attribute_capability_grant"),
        );
    }
    if let Some(mode) = options.row_mode {
        builder = builder.type_row_mode(mode);
    }

    builder
}

fn resolve_stage_settings(
    options: &TypecheckOptions,
    run_config: &mut RunSettings,
    runtime_capabilities: &[RuntimeCapability],
    target_inference: &TargetInference,
) -> StageContext {
    let mut stage_context = StageContext::resolve(
        options.cli_stage_override.clone(),
        options.runtime_stage.clone(),
        options.capability_stage.clone(),
        runtime_capabilities,
        target_inference.profile.triple.as_deref(),
    );
    if let Some(source) = options.runtime_stage_source {
        stage_context.set_runtime_stage_source(source);
    }
    let compat_stage = options
        .cli_stage_override
        .as_ref()
        .or_else(|| options.runtime_stage.as_ref().map(|req| req.base_stage()))
        .map(convert_stage_id)
        .unwrap_or(RuntimeStageId::Stable);
    run_config.set_config_stage(compat_stage);
    stage_context
}
