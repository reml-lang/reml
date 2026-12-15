//! Loads and parses additional source modules, checking diagnostics and headers before accepting them.
use reml_frontend::{
    diagnostic::{DiagnosticSeverity, FrontendDiagnostic},
    parser::{ast::Module, path_syntax::PathSyntaxNode, ParserOptions, RunConfig},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub(super) struct SourceModules<'a> {
    pub(super) modules: Vec<(String, Module)>,
    pub(super) texts: Vec<String>,
    pub(super) path_syntax: Vec<Vec<PathSyntaxNode>>,
    pub(super) diagnostics: Vec<SourceModuleDiagnostics<'a>>,
}

pub(super) struct SourceModuleDiagnostics<'a> {
    pub(super) path: &'a Path,
    pub(super) text: String,
    pub(super) entries: Vec<FrontendDiagnostic>,
}

pub(super) fn load_source_modules<'a>(
    paths: &'a [PathBuf],
    parser_options: &ParserOptions,
    run_config: &RunConfig,
) -> Result<SourceModules<'a>, Box<dyn std::error::Error>> {
    let mut modules = Vec::new();
    let mut texts = Vec::new();
    let mut path_syntax = Vec::new();
    let mut diagnostics = Vec::new();
    for path in paths {
        let text = fs::read_to_string(path)?;
        let parsed = reml_frontend::analysis::analyze_with_options(
            &text,
            parser_options.clone(),
            run_config.clone(),
            None,
        );
        validate_diagnostics(path, &parsed.diagnostics)?;
        let module = parsed.value.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("language.module.ast_unavailable: {}", path.display()),
            )
        })?;
        let module_path = declared_module_path(path, &module, "language.module.header_missing")?;
        modules.push((module_path.trim_start_matches("::").to_string(), module));
        path_syntax.push(parsed.path_syntax);
        if !parsed.diagnostics.is_empty() {
            diagnostics.push(SourceModuleDiagnostics {
                path,
                text: text.clone(),
                entries: parsed.diagnostics,
            });
        }
        texts.push(text);
    }
    Ok(SourceModules {
        modules,
        texts,
        path_syntax,
        diagnostics,
    })
}

fn validate_diagnostics(
    path: &Path,
    diagnostics: &[FrontendDiagnostic],
) -> Result<(), Box<dyn std::error::Error>> {
    let errors: Vec<_> = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity_or_default() == DiagnosticSeverity::Error)
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    if !errors.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "language.module.parse_failed: {}: {errors:?}",
                path.display()
            ),
        )
        .into());
    }
    Ok(())
}

pub(super) fn declared_module_path(path: &Path, module: &Module, code: &str) -> io::Result<String> {
    module
        .header
        .as_ref()
        .map(|header| header.path.render())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{code}: {} の先頭で `module app.math` のようにモジュール名を宣言してください",
                    path.display(),
                ),
            )
        })
}
