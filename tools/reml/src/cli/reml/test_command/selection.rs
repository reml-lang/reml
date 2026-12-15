//! Validates selection conflicts, discovers sources, and resolves the target in order.
use super::super::{
    discover_source_with_effects, load_failed_test_ids, resolve_target_selector, test_error,
    TargetSelector, TestSelector,
};
use super::arguments::{ExecutionArguments, ModeArguments, SelectionArguments};
use reml_contracts::testing::summary::TestRunErrorStage::{Selection, Setup};
use reml_driver::target_resolver::ResolvedTarget;
pub(super) struct Selected {
    pub(super) first_class_requested: bool,
    pub(super) target: Option<ResolvedTarget>,
    pub(super) selector: TestSelector,
}
pub(super) fn prepare(
    mode: &mut ModeArguments,
    selection: SelectionArguments,
    execution: &mut ExecutionArguments,
    retry: u32,
) -> Selected {
    let SelectionArguments {
        filter,
        exact_id,
        failed_only,
        tags,
        allow_empty,
        include_ignored,
        shuffle,
        seed,
        shard,
    } = selection;
    let errors = test_error::Context {
        report: &mode.report,
        inputs: &mode.inputs,
        test_id: exact_id.as_deref(),
        compat_main: mode.compat_main,
    };
    if failed_only && exact_id.is_some() {
        errors.abort(
            Selection,
            "test.selection.ambiguous",
            "--id and --failed cannot be combined",
        );
    }
    let has_first_class_only_selector = exact_id.is_some()
        || failed_only
        || !tags.is_empty()
        || allow_empty
        || include_ignored
        || shuffle
        || shard.is_some()
        || retry > 0;
    if mode.compat_main && has_first_class_only_selector {
        errors.abort(
            Selection,
            "test.compat_main.selector_conflict",
            "first-class selectors cannot be combined with --compat-main",
        );
    }
    let environment_empty = execution.environment.is_empty()
        && execution.io_fixture.is_none()
        && !execution.effects.experimental
        && execution.effects.stage.is_none();
    let mut first_class_requested = !mode.compat_main
        && (has_first_class_only_selector || filter.is_some() || !environment_empty);
    if !mode.list && !first_class_requested && !mode.compat_main {
        for input in &mode.inputs {
            let artifact = discover_source_with_effects(
                std::path::Path::new(input),
                &execution.capabilities,
                &execution.effects,
            )
            .unwrap_or_else(|error| errors.discovery(error));
            first_class_requested |= !artifact.tests.is_empty();
        }
        if !first_class_requested {
            errors.abort(
                Selection,
                "test.compat_main.required",
                "source-main smoke requires --compat-main",
            );
        }
    }
    if !mode.list && !first_class_requested {
        if let Some(pattern) = filter.as_deref() {
            mode.inputs.retain(|input| input.contains(pattern));
        }
    }
    let errors = test_error::Context {
        report: &mode.report,
        inputs: &mode.inputs,
        test_id: exact_id.as_deref(),
        compat_main: mode.compat_main,
    };
    if mode.inputs.is_empty() {
        errors.abort(Selection, "test.input.missing", "no source matched");
    }
    if mode.update_snapshots && std::env::var_os("CI").is_some() {
        errors.abort(
            Setup,
            "snapshot.update_ci_denied",
            "snapshot updates are forbidden when CI is set",
        );
    }
    let resolved_target = execution.target_option.take().map(|target| {
        let selector = TargetSelector::from_options(Some(&target), None)
            .unwrap_or_else(|code| errors.abort(Setup, code, ""));
        let workspace = std::env::current_dir().unwrap_or_else(|error| {
            errors.abort(Setup, "test.workspace.unavailable", error.to_string())
        });
        let workspace = reml_driver::target_resolver::profile_workspace(&workspace);
        resolve_target_selector(&selector, &workspace).unwrap_or_else(|error| {
            let diagnostic = error.diagnostic("setup", Some(&selector));
            errors.abort(Setup, &diagnostic.code, diagnostic.message)
        })
    });
    if failed_only && mode.inputs.len() != 1 {
        errors.abort(
            Selection,
            "test.selection.ambiguous",
            "--failed requires one source",
        );
    }
    let failed_ids = failed_only.then(|| {
        load_failed_test_ids(std::path::Path::new(&mode.inputs[0]))
            .unwrap_or_else(|(code, message)| errors.abort(Selection, code, message))
    });
    let selector = TestSelector {
        exact_id: exact_id.clone(),
        failed_ids,
        filter: filter.clone(),
        tags: tags.clone(),
        allow_empty,
        include_ignored,
        shuffle_seed: shuffle.then_some(seed),
        shard,
    };
    Selected {
        first_class_requested,
        target: resolved_target,
        selector,
    }
}
