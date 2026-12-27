//! Emit streams/events/outcomes/metadata only after the prepared source is released.
use super::super::run_build_arguments::OutputArguments;
use super::super::{
    append_execution_event, audit_string, capture_from_audit, content_identity, fail, fs, io,
    json_identity, populate_resources_from_audit, ExecutionContentIdentity, ExecutionEngineId,
    ExecutionOutcome, ExecutionOutcomeV2, ExecutionProfileId, ExecutionTerminationKind, PathBuf,
    ProjectArtifactMetadata, ProjectBuildContext, RunArtifactMetadata, Write,
    RUN_ARTIFACT_METADATA_SCHEMA,
};
use super::{artifact::BuildPolicy, settings::ExecutionSettings};
use reml_contracts::build::RuntimeProfileSelection;
use reml_contracts::execution::{
    ExecutionAvailabilityProblem, ExecutionCompatibility, ExecutionDiagnostic, ExecutionSelection,
    ExecutionTargetContract,
};

use reml_contracts::target_profile::ResolvedTargetProfile;

const PREFLIGHT_STAGE: &str = "preflight";

pub(super) struct Provenance {
    pub(super) selection: ExecutionSelection,
    pub(super) target_contract: ExecutionTargetContract,
    pub(super) target_resolution: ResolvedTargetProfile,
    pub(super) source_identity: ExecutionContentIdentity,
    pub(super) request_identity: ExecutionContentIdentity,
    pub(super) profile_identity: ExecutionContentIdentity,
}

pub(super) struct BuildMetadata {
    pub(super) policy: BuildPolicy,
    pub(super) project_context: Option<ProjectBuildContext>,
    pub(super) stdlib_revision: String,
    pub(super) optimization: String,
    pub(super) project_inputs: Option<std::collections::BTreeMap<String, String>>,
}

pub(super) fn check_metadata(output: &OutputArguments, build_only: bool) {
    if !build_only && output.metadata_path.is_some() {
        fail("--emit-metadata is valid only with reml build".into());
    }
}

pub(super) fn start_events(output: &OutputArguments, selection: ExecutionSelection) {
    if let Some(path) = &output.event_stream_path {
        let _ = fs::remove_file(path);
        append_execution_event(
            path,
            0,
            selection.engine.value,
            selection.profile.value,
            "execute",
            "started",
            Some(serde_json::to_string(&selection).expect("execution selection must serialize")),
        );
    }
}

pub(super) fn unavailable(
    engine: ExecutionEngineId,
    profile: ExecutionProfileId,
    target: &str,
    problem: ExecutionAvailabilityProblem,
) -> ExecutionOutcome {
    let details = std::collections::BTreeMap::from([
        ("phase".into(), serde_json::json!(problem.phase)),
        ("component".into(), serde_json::json!(problem.component)),
    ]);
    preflight_outcome(
        engine,
        profile,
        target,
        ExecutionDiagnostic {
            code: problem.code,
            message: problem.message,
            stage: Some(PREFLIGHT_STAGE.into()),
            details,
        },
    )
}

fn preflight_outcome(
    engine: ExecutionEngineId,
    profile: ExecutionProfileId,
    target: &str,
    diagnostic: ExecutionDiagnostic,
) -> ExecutionOutcome {
    ExecutionOutcome {
        compatibility: ExecutionCompatibility::current("0.0.0"),
        engine,
        profile,
        target: target.into(),
        termination: ExecutionTerminationKind::Rejected,
        exit_status: None,
        signal: None,
        stdout: String::new(),
        stderr: String::new(),
        diagnostics: vec![diagnostic],
        audit: Vec::new(),
        timings: Vec::new(),
        artifact_directory: None,
        cache_key: None,
        cache_status: Default::default(),
    }
}

pub(super) fn reject_selection(
    output: &OutputArguments,
    engine: ExecutionEngineId,
    profile: ExecutionProfileId,
    target: &str,
    mut diagnostic: ExecutionDiagnostic,
    resolution: Option<&ResolvedTargetProfile>,
) -> ! {
    diagnostic
        .details
        .insert("target".into(), serde_json::json!(target));
    diagnostic
        .details
        .insert("engine".into(), serde_json::json!(engine));
    let mut outcome = preflight_outcome(engine, profile, target, diagnostic);
    if let Some(resolution) = resolution {
        outcome.audit.push(serde_json::json!({
            "event": "execution.target_resolution", "resolution": resolution,
        }));
    }
    if let Some(path) = &output.outcome_path {
        let encoded = encode_outcome(&outcome, output.outcome_contract_version, None);
        fs::write(path, encoded).unwrap_or_else(|error| fail(error.to_string()));
    }
    let stdout_failed = streams(&outcome).unwrap_or(false);
    exit(with_stdout_failure(outcome, stdout_failed))
}

/// 成功した実行で出力を書けなかった場合は、終了コードを 1 にする。
fn with_stdout_failure(mut outcome: ExecutionOutcome, failed: bool) -> ExecutionOutcome {
    if failed && outcome.exit_status == Some(0) {
        outcome.exit_status = Some(1);
    }
    outcome
}

pub(super) fn request_identity(
    event_engine: ExecutionEngineId,
    settings: &ExecutionSettings,
    target_contract: &ExecutionTargetContract,
    target_resolution: &ResolvedTargetProfile,
    source_identity: &ExecutionContentIdentity,
    resources: Option<&super::resources::ResourceArguments>,
) -> ExecutionContentIdentity {
    let mut request = serde_json::json!({
        "engine": event_engine,
        "profile": settings.profile,
        "target_contract": target_contract,
        "target_resolution": target_resolution,
        "capabilities": settings.capabilities,
        "required_features": settings.required_features,
        "timeout_ms": settings.timeout_ms,
        "stage_timeout_ms": settings.stage_timeout_ms,
        "source_sha256": source_identity.sha256,
    });
    if let Some(resources) = resources {
        request["resource_limits"] = serde_json::json!({
            "memory": resources.memory,
            "cpu": resources.cpu,
        });
    }
    json_identity("execution-request", &request)
}

pub(super) fn profile_identity(settings: &ExecutionSettings) -> ExecutionContentIdentity {
    json_identity(
        "execution-profile",
        &serde_json::json!({
            "profile": settings.profile,
            "capabilities": settings.capabilities,
            "inherit_environment": settings.inherit_environment,
            "environment_keys": settings.environment.keys().collect::<Vec<_>>(),
        }),
    )
}

pub(super) fn finish(
    mut outcome: ExecutionOutcome,
    output: OutputArguments,
    provenance: Provenance,
    build: BuildMetadata,
    event_engine: ExecutionEngineId,
    profile: ExecutionProfileId,
) -> ! {
    if !outcome
        .audit
        .iter()
        .any(|event| event["event"] == "execution.toolchain")
    {
        outcome
            .audit
            .push(reml_execution::inspection::toolchain_audit(
                Default::default(),
            ));
    }
    outcome.audit.push(serde_json::json!({
        "event": "execution.target_resolution",
        "resolution": provenance.target_resolution,
        "build_profile": build.policy.profile,
        "execution_profile": provenance.selection.profile.value,
    }));
    outcome.audit.push(serde_json::json!({
        "event": "execution.selection",
        "selection": provenance.selection,
    }));
    outcome
        .audit
        .extend(outcome.diagnostics.iter().filter_map(|diagnostic| {
            let dsl = diagnostic.details.get("dsl")?;
            Some(serde_json::json!({
                "event": "execution.dsl.diagnostic",
                "code": diagnostic.code,
                "stage": diagnostic.stage,
                "dsl": dsl,
                "request_identity": provenance.request_identity,
                "details": diagnostic.details,
            }))
        }));
    let stdout_failed = streams(&outcome).unwrap_or(false);
    let outcome = with_stdout_failure(outcome, stdout_failed);
    finish_events(
        &outcome,
        output.event_stream_path.as_deref(),
        event_engine,
        profile,
    );
    if build.policy.only
        && outcome.termination == ExecutionTerminationKind::Exited
        && outcome.exit_status == Some(0)
    {
        let runtime_profiles = reml_execution::inspection::read_audit(&outcome.audit);
        let kind = build.policy.artifact_kind.expect("build artifact kind");
        let artifact_kind = serde_json::to_value(kind).expect("artifact kind must serialize");
        for selection in &runtime_profiles {
            print!(
                "{}（提供元 {}、実行対象 {}、成果物 {}",
                selection.profile,
                selection.provider,
                selection.execution_target,
                artifact_kind.as_str().unwrap_or_default(),
            );
            if let Some(environment) = &selection.environment {
                print!(
                    "、OS {}、CPU {}、実行方式 {}、検証状況 {}",
                    environment.os,
                    environment.cpu,
                    environment.execution_mode,
                    environment.support.as_str(),
                );
            }
            println!("）");
        }
        metadata(
            &outcome,
            build,
            output.metadata_path.as_deref(),
            provenance.target_resolution.clone(),
            runtime_profiles,
        );
    }
    if let Some(path) = output.outcome_path {
        let encoded = encode_outcome(&outcome, output.outcome_contract_version, Some(&provenance));
        fs::write(path, encoded).unwrap_or_else(|error| fail(error.to_string()));
    }
    exit(outcome)
}

/// 標準出力への書き込みに失敗したかを返す。
fn streams(outcome: &ExecutionOutcome) -> io::Result<bool> {
    let mut stdout = io::stdout().lock();
    let written = stdout
        .write_all(outcome.stdout.as_bytes())
        .and_then(|()| stdout.flush());
    let mut stderr = io::stderr().lock();
    if let Err(error) = &written {
        // 読み手が閉じた場合（`| head` など）は、知らせるまでもない。
        if error.kind() != io::ErrorKind::BrokenPipe {
            writeln!(stderr, "reml: 標準出力への書き込みに失敗しました")?;
        }
    }
    stderr.write_all(outcome.stderr.as_bytes())?;
    for diagnostic in &outcome.diagnostics {
        let line = format!("{}: {}", diagnostic.code, diagnostic.message);
        if diagnostic.code != reml_mir::MODULE_INITIALIZATION_CYCLE
            || outcome.stderr.lines().last() != Some(line.as_str())
        {
            writeln!(stderr, "{line}")?;
        }
        if let Some(related) = diagnostic
            .details
            .get("related")
            .and_then(|value| value.as_array())
        {
            for position in related {
                if let (Some(file), Some(line), Some(column), Some(message)) = (
                    position["file"].as_str(),
                    position["line"].as_u64(),
                    position["column"].as_u64(),
                    position["message"].as_str(),
                ) {
                    writeln!(stderr, "  {file}:{line}:{column}: {message}")?;
                }
            }
        }
        if outcome.engine == ExecutionEngineId::Mir {
            if let Some(failures) = diagnostic
                .details
                .get("cleanup_failures")
                .and_then(|value| value.as_array())
            {
                for message in failures
                    .iter()
                    .filter_map(|failure| failure.get("message").and_then(|value| value.as_str()))
                {
                    writeln!(stderr, "Cleanup failure: {message}")?;
                }
            }
        }
    }
    Ok(written.is_err())
}

fn finish_events(
    outcome: &ExecutionOutcome,
    path: Option<&std::path::Path>,
    event_engine: ExecutionEngineId,
    profile: ExecutionProfileId,
) {
    if let Some(path) = path {
        for (index, timing) in outcome.timings.iter().enumerate() {
            append_execution_event(
                path,
                index as u64 + 1,
                event_engine,
                profile,
                &timing.stage,
                "completed",
                Some(format!("elapsed_ns={}", timing.elapsed_ns)),
            );
        }
        append_execution_event(
            path,
            outcome.timings.len() as u64 + 1,
            event_engine,
            profile,
            "execute",
            "completed",
            Some(format!(
                "termination={:?} exit_status={:?}",
                outcome.termination, outcome.exit_status
            )),
        );
    }
}

fn encode_outcome(
    outcome: &ExecutionOutcome,
    outcome_contract_version: u8,
    provenance: Option<&Provenance>,
) -> Vec<u8> {
    if outcome_contract_version == 2 {
        let mut v2 = ExecutionOutcomeV2::from_v1_unknown(outcome);
        if let Some(provenance) = provenance {
            v2.execution_host = provenance.target_contract.host_profile;
            v2.target_contract = Some(provenance.target_contract.clone());
            v2.selection = Some(provenance.selection);
            v2.provenance.source = provenance.source_identity.clone();
            v2.provenance.request = provenance.request_identity.clone();
            v2.provenance.profile = provenance.profile_identity.clone();
        }
        if let Some(capture) = capture_from_audit(&outcome.audit) {
            v2.output_capture = capture;
        }
        populate_resources_from_audit(&mut v2, &outcome.audit);
        if let Some(digest) = audit_string(&outcome.audit, "effective_grant_sha256") {
            v2.provenance.effective_grant = ExecutionContentIdentity {
                logical_id: Some("wasi-effective-grant".into()),
                sha256: Some(digest),
            };
        }
        if let Some(directory) = outcome.artifact_directory.as_deref().map(PathBuf::from) {
            let manifest = directory.join("manifest.json");
            if manifest.is_file() {
                v2.provenance.manifest = content_identity(&manifest);
            }
            for artifact_name in [
                "module.component.wasm",
                "module.wasm",
                "program",
                "program.exe",
            ] {
                let artifact = directory.join(artifact_name);
                if artifact.is_file() {
                    v2.provenance.artifact = content_identity(&artifact);
                    break;
                }
            }
        }
        serde_json::to_vec_pretty(&v2).expect("outcome v2 must serialize")
    } else {
        serde_json::to_vec_pretty(outcome).expect("outcome must serialize")
    }
}

fn metadata(
    outcome: &ExecutionOutcome,
    build: BuildMetadata,
    requested_path: Option<&std::path::Path>,
    resolution: ResolvedTargetProfile,
    runtime_profiles: Vec<RuntimeProfileSelection>,
) {
    let artifact_path = outcome
        .artifact_directory
        .clone()
        .unwrap_or_else(|| fail("build.metadata.artifact_missing".into()));
    let manifest_path = PathBuf::from(&artifact_path).join("manifest.json");
    let mut digests: std::collections::BTreeMap<String, String> = fs::read(&manifest_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|value| value.get("digests").cloned())
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default();
    let artifact_kind = build.policy.artifact_kind.expect("build artifact kind");
    let recorded = outcome
        .audit
        .iter()
        .find(|event| event["event"] == "build.artifact_identity")
        .and_then(|event| Some((event["name"].as_str()?, event["sha256"].as_str()?)));
    let (name, digest) = if let Some((name, digest)) = recorded {
        (name, digest.to_owned())
    } else {
        let root = std::path::Path::new(&artifact_path);
        let name = artifact_kind
            .file_names()
            .iter()
            .copied()
            .find(|name| root.join(name).is_file())
            .unwrap_or_else(|| fail("build.metadata.artifact_missing".into()));
        let digest = reml_execution::cache::sha256_file(&root.join(name))
            .unwrap_or_else(|error| fail(format!("build.metadata.artifact_unavailable: {error}")));
        (name, digest)
    };
    digests.insert(name.to_owned(), digest);
    let default_path = PathBuf::from(&artifact_path).join("build-metadata.json");
    let project = build
        .project_context
        .as_ref()
        .zip(build.project_inputs)
        .map(|(context, effective_inputs)| {
            let mut current = reml_execution::project::load_project_build_context(&context.root)
                .and_then(|context| reml_execution::project::capture_build_inputs(&context))
                .unwrap_or_else(|error| fail(error));
            reml_execution::project::recapture_external_files(&effective_inputs, &mut current);
            let changed =
                reml_execution::project::changed_build_inputs(&effective_inputs, &current);
            if !changed.is_empty() {
                fail(format!("build.inputs.changed: {}", changed.join(", ")));
            }
            ProjectArtifactMetadata {
                manifest_sha256: context.manifest_sha256.clone(),
                lock_sha256: context.lock_sha256.clone(),
                entry: context
                    .source
                    .strip_prefix(&context.root)
                    .unwrap_or(&context.source)
                    .to_string_lossy()
                    .into_owned(),
                stdlib_revision: build.stdlib_revision,
                optimization: Some(build.optimization),
                effective_inputs,
                distribution_inputs:
                    reml_execution::project::distribution::capture_distribution_inputs(
                        &context.root,
                    )
                    .unwrap_or_default(),
            }
        });
    let metadata = RunArtifactMetadata {
        schema: RUN_ARTIFACT_METADATA_SCHEMA.into(),
        compiler_version: env!("CARGO_PKG_VERSION").into(),
        profile: build.policy.profile,
        target: build.policy.canonical_target,
        artifact_kind,
        artifact_path,
        digests,
        target_resolution: Some(resolution),
        runtime_profiles,
        toolchain_versions: outcome
            .audit
            .iter()
            .find(|event| event["event"] == "execution.toolchain")
            .and_then(|event| serde_json::from_value(event["versions"].clone()).ok())
            .unwrap_or_default(),
        project,
    };
    metadata.validate().unwrap_or_else(|code| fail(code.into()));
    let json = serde_json::to_vec_pretty(&metadata).expect("build metadata must serialize");
    fs::write(&default_path, &json).unwrap_or_else(|error| fail(error.to_string()));
    if let Some(path) = requested_path.filter(|path| *path != default_path.as_path()) {
        fs::write(path, &json).unwrap_or_else(|error| fail(error.to_string()));
    }
}

fn exit(outcome: ExecutionOutcome) -> ! {
    let exit = match outcome.termination {
        ExecutionTerminationKind::Exited => outcome.exit_status.unwrap_or(1),
        ExecutionTerminationKind::Signaled => 128 + outcome.signal.unwrap_or(1),
        ExecutionTerminationKind::TimedOut => 124,
        ExecutionTerminationKind::Rejected
            if outcome
                .diagnostics
                .iter()
                .any(|item| item.stage.as_deref() == Some(PREFLIGHT_STAGE)) =>
        {
            2
        }
        ExecutionTerminationKind::Rejected | ExecutionTerminationKind::InternalFailure => 1,
    };
    std::process::exit(exit);
}
