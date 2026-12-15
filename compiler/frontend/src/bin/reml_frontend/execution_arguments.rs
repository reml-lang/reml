//! Execution control and LSP compatibility checks. Host settings and execution are handled elsewhere.
use super::configuration_values::parse_on_off;

pub(super) struct ExecutionOptions {
    pub(super) test_harness: Option<String>,
    pub(super) lsp_mode: bool,
    pub(super) lsp_stdio: bool,
    pub(super) runtime_phase_enabled: bool,
}

pub(super) fn parse_argument<I: Iterator<Item = String>>(
    flag: &str,
    args: &mut I,
    options: &mut ExecutionOptions,
) -> Result<bool, Box<dyn std::error::Error>> {
    match flag {
        "--runtime-phase" => {
            let value = args
                .next()
                .ok_or("--runtime-phase は on/off の値を伴う必要があります")?;
            options.runtime_phase_enabled = parse_on_off(&value)?;
        }
        "--no-runtime-phase" => options.runtime_phase_enabled = false,
        "--test-harness" => {
            options.test_harness = Some(
                args.next()
                    .ok_or("--test-harness はtest identifierを伴う必要があります")?,
            );
        }
        "--lsp" => options.lsp_mode = true,
        "--stdio" => options.lsp_stdio = true,
        _ => return Ok(false),
    }
    Ok(true)
}

impl Default for ExecutionOptions {
    fn default() -> Self {
        Self {
            test_harness: None,
            lsp_mode: false,
            lsp_stdio: false,
            runtime_phase_enabled: true,
        }
    }
}

impl ExecutionOptions {
    pub(super) fn validate_mode(
        &self,
        has_input: bool,
        has_source_label: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if self.lsp_mode && !self.lsp_stdio {
            return Err("--lsp を指定する場合は --stdio を併用してください".into());
        }
        if self.lsp_stdio && !self.lsp_mode {
            return Err("--stdio は --lsp と併用してください".into());
        }

        if self.lsp_mode && has_input {
            return Err("--lsp --stdio では入力ファイルを指定できません".into());
        }
        if self.lsp_mode && has_source_label {
            return Err("--source-label は batch frontend 専用です".into());
        }
        Ok(())
    }
}
