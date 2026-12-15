//! Validates package trait input and export arguments. The caller loads and validates the artifacts before accepting them.
use std::path::PathBuf;

#[derive(Default)]
pub(super) struct TraitInputs {
    pub(super) trait_lock: Option<PathBuf>,
    pub(super) trait_artifacts: Vec<PathBuf>,
    pub(super) trait_code_artifacts: Vec<PathBuf>,
    pub(super) package_identity: Option<PathBuf>,
}

pub(super) fn parse_argument<I: Iterator<Item = String>>(
    flag: &str,
    args: &mut I,
    inputs: &mut TraitInputs,
) -> Result<bool, Box<dyn std::error::Error>> {
    match flag {
        "--trait-lock" => {
            let path = args
                .next()
                .ok_or("--trait-lock は package resolution lock のパスを伴う必要があります")?;
            inputs.trait_lock = Some(PathBuf::from(path));
        }
        "--trait-artifact" => {
            let path = args.next().ok_or(
                "--trait-artifact は trait environment artifact のパスを伴う必要があります",
            )?;
            inputs.trait_artifacts.push(PathBuf::from(path));
        }
        "--trait-code-artifact" => {
            let path = args
                .next()
                .ok_or("--trait-code-artifact は trait code artifact のパスを伴う必要があります")?;
            inputs.trait_code_artifacts.push(PathBuf::from(path));
        }

        "--package-identity" => {
            let path = args
                .next()
                .ok_or("--package-identity は PackageIdentity JSON のパスを伴う必要があります")?;
            inputs.package_identity = Some(PathBuf::from(path));
        }
        _ => return Ok(false),
    }
    Ok(true)
}

pub(super) fn validate_options(
    inputs: &TraitInputs,
    lsp_mode: bool,
    emit_trait_artifact: bool,
    emit_trait_code_artifact: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    if inputs.trait_lock.is_none() && !inputs.trait_artifacts.is_empty() {
        return Err("--trait-artifact は --trait-lock と併用してください".into());
    }
    if inputs.trait_lock.is_none() && !inputs.trait_code_artifacts.is_empty() {
        return Err("--trait-code-artifact は --trait-lock と併用してください".into());
    }
    if lsp_mode && inputs.trait_lock.is_some() {
        return Err("package trait artifact 入力は --lsp --stdio では指定できません".into());
    }
    if emit_trait_artifact != inputs.package_identity.is_some() {
        return Err(
            "--emit-trait-artifact と --package-identity はセットで指定してください".into(),
        );
    }
    if emit_trait_code_artifact && !emit_trait_artifact {
        return Err(
            "--emit-trait-code-artifact は --emit-trait-artifact と併用してください".into(),
        );
    }
    Ok(())
}
