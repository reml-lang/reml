//! Locates tools, checks that they exist, and reports infrastructure issues for each descriptor.
use super::super::{
    compile_toolchain_problem, CompileRunToolchain, FirstClassTestOutcome, TestStatus,
};
use reml_contracts::testing::TestDescriptor;

pub(super) fn prepare(require_io_fixture: bool) -> Result<CompileRunToolchain, String> {
    let toolchain = CompileRunToolchain::discover()?;
    if let Some(problem) = compile_toolchain_problem(&toolchain, true) {
        return Err(problem);
    }
    if require_io_fixture && !runtime_has_io_fixture(&toolchain.runtime_rust)? {
        return Err("選択したネイティブランタイムはI/Oフィクスチャに対応していません".into());
    }
    Ok(toolchain)
}

fn runtime_has_io_fixture(path: &std::path::Path) -> Result<bool, String> {
    use object::read::{archive::ArchiveFile, ReadCache};
    let input =
        std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let bytes = ReadCache::new(input);
    let archive =
        ArchiveFile::parse(&bytes).map_err(|error| format!("{}: {error}", path.display()))?;
    if let Some(symbols) = archive.symbols().map_err(|error| error.to_string())? {
        for symbol in symbols {
            let symbol = symbol.map_err(|error| error.to_string())?;
            if symbol.name() == b"_reml_test_io_active_v1" {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

pub(super) fn unavailable(
    descriptors: &[TestDescriptor],
    selector: &super::TestSelector,
    message: &str,
) -> Vec<FirstClassTestOutcome> {
    descriptors
        .iter()
        .map(|descriptor| FirstClassTestOutcome {
            test_id: selector.result_id(descriptor).into(),
            status: TestStatus::Infrastructure,
            reason: None,
            harness_symbol: descriptor.harness_symbol.clone(),
            assertions: Vec::new(),
            attachments: Vec::new(),
            child_cases: Vec::new(),
            stdout: String::new(),
            stderr: message.to_owned(),
            diagnostic_code: Some("execution.aot.toolchain_unavailable".into()),
        })
        .collect()
}
