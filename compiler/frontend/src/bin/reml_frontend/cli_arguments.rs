//! Collects CLI arguments in order, validates inputs, and assembles the final configuration.
use super::artifact_arguments;
use super::cli_state::CliArgs;
use super::configuration_assembly;
use super::dualwrite_arguments;
use super::execution_arguments;
use super::host_arguments;
use super::host_settings;
use super::output_arguments;
use super::parse_driver_arguments;
use super::run_arguments;
use super::run_settings::RunSettings;
use super::source_arguments;
use super::stream_arguments;
use super::stream_settings::StreamSettings;
use super::trait_arguments;
use super::typecheck_arguments;
use reml_contracts::cache_root;
use reml_frontend::output::cli::CliCommandKind;
use reml_frontend::output::cli::CliPhaseKind;
use uuid::Uuid;
pub(super) fn parse_args_from_cli(
    program_name: String,
    raw_cli_args: Vec<String>,
) -> Result<CliArgs, Box<dyn std::error::Error>> {
    let mut args = raw_cli_args.clone().into_iter();
    let mut source_inputs = source_arguments::SourceInputs::default();
    let mut output_paths = artifact_arguments::OutputPaths::default();
    let mut typecheck_options = typecheck_arguments::TypecheckOptions::default();
    let mut dualwrite_options = dualwrite_arguments::DualwriteOptions::default();
    let mut execution_options = execution_arguments::ExecutionOptions::default();
    let mut trait_inputs = trait_arguments::TraitInputs::default();
    let mut output_options = output_arguments::OutputOptions::default();
    let mut parse_driver = parse_driver_arguments::ParseDriverOptions::default();
    let mut run_config = RunSettings::default();
    let mut stream_config = StreamSettings::default();
    let mut host_inputs = host_arguments::HostInputs::default();
    let mut run_overrides = run_arguments::RunOverrides::default();
    collect_arguments(
        &mut args,
        ArgumentTargets {
            source_inputs: &mut source_inputs,
            output_paths: &mut output_paths,
            typecheck_options: &mut typecheck_options,
            dualwrite_options: &mut dualwrite_options,
            execution_options: &mut execution_options,
            trait_inputs: &mut trait_inputs,
            output_options: &mut output_options,
            parse_driver: &mut parse_driver,
            run_config: &mut run_config,
            stream_config: &mut stream_config,
            host_inputs: &mut host_inputs,
            run_overrides: &mut run_overrides,
        },
    )?;

    validate_arguments(
        &source_inputs,
        &execution_options,
        &trait_inputs,
        &output_paths,
    )?;

    let mut input =
        source_arguments::resolve_input(source_inputs.input, execution_options.lsp_mode)?;
    let project_root = input.is_dir().then(|| input.clone());
    if let Some(project_root) = &project_root {
        host_inputs
            .manifest_path
            .get_or_insert_with(|| project_root.join("reml.toml"));
    }
    let manifest = host_inputs
        .manifest_path
        .as_deref()
        .map(|path| {
            host_settings::read_manifest(
                path,
                host_inputs.manifest_sha256.as_deref(),
                output_options.output_format,
            )
        })
        .transpose()?;
    if let Some(root) = project_root {
        let (body, validated) = manifest.as_ref().expect("project manifest has been read");
        let document = body.parse::<toml_edit::DocumentMut>()?;
        if let Some(ffi) = &validated.as_manifest().ffi {
            reml_frontend::project_sources::generate_native_bindings(&root, ffi)?;
        }
        let project = reml_frontend::project_sources::ProjectSources::resolve(&root, &document)?;
        input = project.entry;
        for path in project.sources.into_iter().skip(1) {
            if !source_inputs.source_modules.contains(&path) {
                source_inputs.source_modules.push(path);
            }
        }
    }
    let audit_args = source_arguments::audit_arguments(
        &raw_cli_args,
        &input,
        source_inputs.source_label.as_deref(),
    );

    dualwrite_options.validate()?;

    super::compatibility_arguments::apply(&mut run_config, output_options.output_format)?;
    host_settings::apply_configuration(host_settings::HostSettingsRequest {
        host_inputs: &mut host_inputs,
        run_config: &mut run_config,
        stream_config: &mut stream_config,
        typecheck_options: &mut typecheck_options,
        output_paths: &mut output_paths,
        output_format: output_options.output_format,
        run_overrides: &run_overrides,
        manifest: manifest.as_ref().map(|(_, validated)| validated),
    });

    let dualwrite = dualwrite_options.into_cli();
    let run_id = Uuid::new_v4();

    let (mut target_inference, target_errors) = configuration_assembly::infer_target();
    if let Some(profile) = host_inputs.target_profile {
        target_inference.profile.id = profile.id;
        target_inference.profile.stdlib_version = profile.stdlib_version;
        target_inference.profile.runtime_revision = profile.runtime_revision;
        target_inference.profile.capabilities = profile.capabilities;
    }
    let target_extension_value = target_inference.inferred_payload();
    run_config.config = run_config
        .config
        .with_extension("target", |_| target_extension_value.clone());
    let target_cfg_extension = target_inference.cfg_extension(target_errors);

    let builder = configuration_assembly::prepare_typecheck(
        &typecheck_options,
        &mut run_config,
        &host_inputs.runtime_capabilities,
        &target_inference,
    );

    let mut typecheck_config = builder.build();
    typecheck_config.publishes_package = output_paths.emit_trait_artifact.is_some();
    if let Some(directory) = typecheck_options.comptime_cache_directory {
        typecheck_config.comptime_cache = Some(reml_frontend::typeck::ComptimeCacheOptions {
            directory,
            target: serde_json::to_string(&(
                typecheck_options.comptime_target,
                target_extension_value,
            ))?,
        });
    }

    typecheck_config.incremental_cache_dir = typecheck_options
        .incremental_cache_directory
        .or_else(|| cache_root::default_cache_root().map(cache_root::checked_modules));

    Ok(CliArgs {
        program_name,
        raw_args: audit_args,
        input,
        source_modules: source_inputs.source_modules,
        source_label: source_inputs.source_label,
        parse_debug_output: output_paths.parse_debug,
        output_format: output_options.output_format,
        lsp_mode: execution_options.lsp_mode,
        lsp_stdio: execution_options.lsp_stdio,
        command: CliCommandKind::default(),
        phase: CliPhaseKind::default(),
        run_id,
        typecheck_config,
        dualwrite,
        emit_ast: output_paths.emit_ast,
        emit_typed_ast: output_paths.emit_typed_ast,
        emit_mir: output_paths.emit_mir,
        test_harness: execution_options.test_harness,
        trait_lock: trait_inputs.trait_lock,
        trait_artifacts: trait_inputs.trait_artifacts,
        trait_code_artifacts: trait_inputs.trait_code_artifacts,
        emit_trait_artifact: output_paths.emit_trait_artifact,
        emit_trait_code_artifact: output_paths.emit_trait_code_artifact,
        package_identity: trait_inputs.package_identity,
        fail_on_warning: output_options.fail_on_warning,
        emit_constraints: output_paths.emit_constraints,
        emit_typeck_debug: output_paths.emit_typeck_debug,
        emit_effects_metrics: output_paths.emit_effects_metrics,
        emit_impl_registry: output_paths.emit_impl_registry,
        emit_tokens: output_paths.emit_tokens,
        trace_output: output_paths.trace_output,
        emit_effects: output_options.emit_effects,
        emit_diagnostics: output_options.emit_diagnostics,
        parse_driver: parse_driver.enabled,
        parse_driver_label: parse_driver.label,
        parse_driver_profile_output: parse_driver.profile_output,
        parse_driver_left_recursion: parse_driver.left_recursion,
        parse_driver_packrat: parse_driver.packrat,
        parse_driver_left_recursion_parser: parse_driver.left_recursion_parser,
        emit_audit: output_options.emit_audit,
        show_stage_context: output_options.show_stage_context,
        diagnostics_stream: output_options.diagnostics_stream,
        target_cfg_extension,
        run_config,
        stream_config,
        runtime_capabilities: host_inputs.runtime_capabilities,
        config_path: host_inputs.config_path,
        manifest: manifest.map(|(_, validated)| validated),
        validate_manifest_capabilities: host_inputs.validate_manifest_capabilities,
        telemetry_requests: output_options.telemetry_requests,
        runtime_phase_enabled: execution_options.runtime_phase_enabled,
    })
}

struct ArgumentTargets<'a> {
    source_inputs: &'a mut source_arguments::SourceInputs,
    output_paths: &'a mut artifact_arguments::OutputPaths,
    typecheck_options: &'a mut typecheck_arguments::TypecheckOptions,
    dualwrite_options: &'a mut dualwrite_arguments::DualwriteOptions,
    execution_options: &'a mut execution_arguments::ExecutionOptions,
    trait_inputs: &'a mut trait_arguments::TraitInputs,
    output_options: &'a mut output_arguments::OutputOptions,
    parse_driver: &'a mut parse_driver_arguments::ParseDriverOptions,
    run_config: &'a mut RunSettings,
    stream_config: &'a mut StreamSettings,
    host_inputs: &'a mut host_arguments::HostInputs,
    run_overrides: &'a mut run_arguments::RunOverrides,
}

fn collect_arguments(
    args: &mut std::vec::IntoIter<String>,
    targets: ArgumentTargets<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    while let Some(arg) = args.next() {
        match arg.as_str() {
            value if source_arguments::parse_argument(value, args, targets.source_inputs)? => {}

            value if artifact_arguments::parse_argument(value, args, targets.output_paths)? => {}
            value if output_arguments::parse_argument(value, args, targets.output_options)? => {}

            value if parse_driver_arguments::parse_argument(value, args, targets.parse_driver)? => {
            }

            value
                if execution_arguments::parse_argument(value, args, targets.execution_options)? => {
            }

            value
                if typecheck_arguments::parse_argument(value, args, targets.typecheck_options)? => {
            }
            value
                if dualwrite_arguments::parse_argument(value, args, targets.dualwrite_options)? => {
            }

            value if trait_arguments::parse_argument(value, args, targets.trait_inputs)? => {}

            value
                if run_arguments::parse_argument(
                    value,
                    args,
                    targets.run_config,
                    targets.run_overrides,
                )? => {}
            value if stream_arguments::parse_argument(value, args, targets.stream_config)? => {}
            value if host_arguments::parse_argument(value, args, targets.host_inputs)? => {}

            _ if arg.starts_with("--") => {
                return Err(format!("未知のオプション: {arg}").into());
            }
            _ => source_arguments::set_input(arg, &mut targets.source_inputs.input)?,
        }
    }

    Ok(())
}

fn validate_arguments(
    source_inputs: &source_arguments::SourceInputs,
    execution_options: &execution_arguments::ExecutionOptions,
    trait_inputs: &trait_arguments::TraitInputs,
    output_paths: &artifact_arguments::OutputPaths,
) -> Result<(), Box<dyn std::error::Error>> {
    execution_options.validate_mode(
        source_inputs.input.is_some(),
        source_inputs.source_label.is_some(),
    )?;
    trait_arguments::validate_options(
        trait_inputs,
        execution_options.lsp_mode,
        output_paths.emit_trait_artifact.is_some(),
        output_paths.emit_trait_code_artifact.is_some(),
    )?;

    Ok(())
}

#[cfg(test)]
#[path = "cli_arguments_tests.rs"]
mod tests;
