//! Parses and owns artifact destination arguments. The caller handles I/O and generation.
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct OutputPaths {
    pub(super) parse_debug: Option<PathBuf>,
    pub(super) emit_ast: Option<PathBuf>,
    pub(super) emit_typed_ast: Option<PathBuf>,
    pub(super) emit_mir: Option<PathBuf>,
    pub(super) emit_trait_artifact: Option<PathBuf>,
    pub(super) emit_trait_code_artifact: Option<PathBuf>,
    pub(super) emit_constraints: Option<PathBuf>,
    pub(super) emit_typeck_debug: Option<PathBuf>,
    pub(super) emit_effects_metrics: Option<PathBuf>,
    pub(super) emit_impl_registry: Option<PathBuf>,
    pub(super) emit_tokens: Option<PathBuf>,
    pub(super) emit_lsp_config: Option<PathBuf>,
    pub(super) trace_output: Option<PathBuf>,
}

pub(super) fn parse_argument<I: Iterator<Item = String>>(
    flag: &str,
    args: &mut I,
    paths: &mut OutputPaths,
) -> Result<bool, Box<dyn std::error::Error>> {
    let Some((destination, missing_value)) = destination(flag, paths) else {
        return Ok(false);
    };
    let path = args.next().ok_or(missing_value)?;
    *destination = Some(PathBuf::from(path));
    Ok(true)
}

fn destination<'a>(
    flag: &str,
    paths: &'a mut OutputPaths,
) -> Option<(&'a mut Option<PathBuf>, &'static str)> {
    match flag {
        "--emit-parse-debug" => Some((
            &mut paths.parse_debug,
            "--emit-parse-debug は出力パスを伴う必要があります",
        )),
        "--emit-ast" => Some((
            &mut paths.emit_ast,
            "--emit-ast は出力パスを伴う必要があります",
        )),
        "--emit-typed-ast" => Some((
            &mut paths.emit_typed_ast,
            "--emit-typed-ast は出力パスを伴う必要があります",
        )),
        "--emit-mir" | "--debug-mir" => Some((
            &mut paths.emit_mir,
            "--emit-mir は出力パスを伴う必要があります",
        )),
        "--emit-trait-artifact" => Some((
            &mut paths.emit_trait_artifact,
            "--emit-trait-artifact は出力パスを伴う必要があります",
        )),
        "--emit-trait-code-artifact" => Some((
            &mut paths.emit_trait_code_artifact,
            "--emit-trait-code-artifact は出力パスを伴う必要があります",
        )),
        "--emit-constraints" => Some((
            &mut paths.emit_constraints,
            "--emit-constraints は出力パスを伴う必要があります",
        )),
        "--emit-typeck-debug" => Some((
            &mut paths.emit_typeck_debug,
            "--emit-typeck-debug は出力パスを伴う必要があります",
        )),
        "--emit-effects-metrics" => Some((
            &mut paths.emit_effects_metrics,
            "--emit-effects-metrics は出力パスを伴う必要があります",
        )),
        "--emit-impl-registry" => Some((
            &mut paths.emit_impl_registry,
            "--emit-impl-registry は出力パスを伴う必要があります",
        )),
        "--emit-tokens" => Some((
            &mut paths.emit_tokens,
            "--emit-tokens は出力パスを伴う必要があります",
        )),
        "--emit-lsp-config" => Some((
            &mut paths.emit_lsp_config,
            "--emit-lsp-config は出力パスを伴う必要があります",
        )),
        "--trace-output" => Some((
            &mut paths.trace_output,
            "--trace-output は出力パスを伴う必要があります",
        )),
        _ => None,
    }
}
