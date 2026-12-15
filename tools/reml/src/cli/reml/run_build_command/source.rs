//! Own project resolution and the prepared source lifetime.
use super::super::run_build_arguments::SourceArguments;
use super::super::{
    fail, register_inline_temporary, CliSourceInput, ExecutionContentIdentity, PathBuf,
    PreparedExecutionSource, ProjectBuildContext,
};
use reml_execution::project::{load_project_with_diagnostics, FrontendManifest, ProjectLoadError};

pub(super) struct ProjectResolution {
    pub(super) invocation_workspace: PathBuf,
    pub(super) context: Option<ProjectBuildContext>,
}

pub(super) struct EngineSource {
    pub(super) source: PathBuf,
    pub(super) source_modules: Vec<PathBuf>,
    pub(super) source_label: Option<String>,
    pub(super) source_workspace: Option<PathBuf>,
    pub(super) manifest: Option<FrontendManifest>,
    pub(super) frontend_arguments: Vec<String>,
    pub(super) program_args: Vec<String>,
}

pub(super) struct PreparedSource {
    pub(super) input: EngineSource,
    pub(super) guard: PreparedExecutionSource,
    pub(super) identity: ExecutionContentIdentity,
}

pub(super) fn project(
    arguments: &mut SourceArguments,
    build_only: bool,
) -> Result<ProjectResolution, ProjectLoadError> {
    let invocation_workspace =
        std::env::current_dir().unwrap_or_else(|error| fail(error.to_string()));
    let project_context: Option<ProjectBuildContext> = if arguments
        .source
        .as_deref()
        .map(|path| path.is_dir())
        .unwrap_or(build_only)
    {
        let start = arguments.source.as_deref().unwrap_or(&invocation_workspace);
        let context = load_project_with_diagnostics(start)?;
        arguments.source = Some(context.source.clone());
        Some(context)
    } else {
        None
    };
    Ok(ProjectResolution {
        invocation_workspace,
        context: project_context,
    })
}

pub(super) fn prepare(
    arguments: SourceArguments,
    project: &ProjectResolution,
    workspace: &std::path::Path,
    build_only: bool,
) -> PreparedSource {
    let SourceArguments {
        source,
        inline_source,
        program_args,
        frontend_arguments,
    } = arguments;
    let project_context = &project.context;
    let source_input = match (source, inline_source) {
        (Some(path), None) => CliSourceInput::File(path),
        (None, Some(code)) => CliSourceInput::Inline(code),
        (None, None) => fail("source or -c/--code is required".into()),
        (Some(_), Some(_)) => fail("source and -c/--code are mutually exclusive".into()),
    };
    let prepared_source = PreparedExecutionSource::prepare(source_input, workspace.to_path_buf())
        .unwrap_or_else(|error| fail(format!("execution.source.unavailable: {error}")));
    register_inline_temporary(prepared_source.temporary_directory());
    let source = prepared_source.physical_path().to_path_buf();
    let source_label = prepared_source
        .is_inline()
        .then(|| prepared_source.display_name().to_owned());
    let source_workspace = project_context
        .as_ref()
        .map(|context| context.root.clone())
        .or_else(|| {
            prepared_source
                .is_inline()
                .then(|| prepared_source.workspace().to_path_buf())
        });
    let source_modules: Vec<PathBuf> = project_context
        .as_ref()
        .map(|context| context.sources.iter().skip(1).cloned().collect())
        .unwrap_or_default();
    let source_identity = prepared_source.identity().clone();
    PreparedSource {
        input: EngineSource {
            source,
            source_modules,
            source_label,
            source_workspace,
            frontend_arguments,
            manifest: project_context.as_ref().map(|context| FrontendManifest {
                path: context.root.join("reml.toml"),
                sha256: context.manifest_sha256.clone(),
                check_effective_capabilities: !build_only,
            }),
            program_args,
        },
        guard: prepared_source,
        identity: source_identity,
    }
}
