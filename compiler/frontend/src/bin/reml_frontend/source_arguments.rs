//! Parses and selects input sources and projects arguments for auditing. Retains ownership of physical paths and display names.
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct SourceInputs {
    pub(super) input: Option<PathBuf>,
    pub(super) source_label: Option<String>,
    pub(super) source_modules: Vec<PathBuf>,
}

pub(super) fn parse_argument<I: Iterator<Item = String>>(
    flag: &str,
    args: &mut I,
    inputs: &mut SourceInputs,
) -> Result<bool, Box<dyn std::error::Error>> {
    match flag {
        "--source-label" => {
            inputs.source_label = Some(
                args.next()
                    .ok_or("--source-label は表示名を伴う必要があります")?,
            );
        }
        "--source-module" => {
            inputs.source_modules.push(PathBuf::from(
                args.next()
                    .ok_or("--source-module はpathを伴う必要があります")?,
            ));
        }
        _ => return Ok(false),
    }
    Ok(true)
}

pub(super) fn set_input(
    arg: String,
    input: &mut Option<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    if input.is_some() {
        return Err("入力ファイルは 1 つのみ指定できます".into());
    }
    *input = Some(PathBuf::from(arg));
    Ok(())
}

pub(super) fn resolve_input(
    input: Option<PathBuf>,
    lsp_mode: bool,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(match input {
        Some(path) => path,
        None if lsp_mode => PathBuf::from("<lsp-stdio>"),
        None => {
            return Err(
                "入力ファイルが指定されていません。使用方法: reml_frontend [options] <input.reml>"
                    .into(),
            )
        }
    })
}

pub(super) fn audit_arguments(
    raw_cli_args: &[String],
    input: &Path,
    source_label: Option<&str>,
) -> Vec<String> {
    if let Some(label) = source_label {
        let physical = input.to_string_lossy();
        raw_cli_args
            .iter()
            .map(|arg| {
                if arg == physical.as_ref() {
                    label.to_owned()
                } else {
                    arg.clone()
                }
            })
            .collect()
    } else {
        raw_cli_args.to_vec()
    }
}
