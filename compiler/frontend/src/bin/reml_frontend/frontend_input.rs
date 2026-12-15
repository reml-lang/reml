//! Handles physical and logical CLI input and dual-write preparation.
use reml_frontend::typeck::DualWriteGuards;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
#[derive(Clone)]
/// CLI options for dual-write output.
pub(super) struct DualwriteCliOpts {
    pub(super) run_label: String,
    pub(super) case_label: String,
    pub(super) root: Option<PathBuf>,
}
pub(super) struct FrontendInput {
    pub(super) physical_input_path: PathBuf,
    pub(super) input_path: PathBuf,
    pub(super) shared_source: Arc<str>,
}
impl FrontendInput {
    pub(super) fn read(
        input: &Path,
        source_label: Option<&str>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let physical_input_path = input.to_path_buf();
        let input_path = source_label
            .map(PathBuf::from)
            .unwrap_or_else(|| physical_input_path.clone());
        let source_text = fs::read_to_string(&physical_input_path)?;
        let shared_source: Arc<str> = source_text.into_boxed_str().into();
        Ok(Self {
            physical_input_path,
            input_path,
            shared_source,
        })
    }
}

pub(super) fn prepare_dualwrite(
    options: Option<DualwriteCliOpts>,
) -> Result<Option<DualWriteGuards>, Box<dyn std::error::Error>> {
    Ok(if let Some(opts) = options {
        Some(if let Some(root) = opts.root {
            DualWriteGuards::with_root(root, &opts.run_label, &opts.case_label)?
        } else {
            DualWriteGuards::new(&opts.run_label, &opts.case_label)?
        })
    } else {
        None
    })
}
