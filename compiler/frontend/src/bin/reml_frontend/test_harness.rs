//! Selects a test harness, checks discovery, and converts the selection into an MIR profile and main entry point.
use reml_contracts::testing::TestDiscoveryArtifact;
use reml_frontend::{
    parser::ast::Module,
    semantics::{mir::MirModule, typed::TypedModule},
    testing::{build_test_discovery, TestDiscoveryContext},
    typeck::TypecheckReport,
};
use std::{io, path::Path};

pub(super) fn prepare_test_harness(
    identifier: &str,
    module: Option<&Module>,
    input_path: &Path,
    source: &str,
    typed_module: &TypedModule,
    report: &TypecheckReport,
    mir: &mut MirModule,
) -> Result<(), Box<dyn std::error::Error>> {
    let module_name = harness_module_name(module);
    let logical_path = input_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("main.reml");
    let typed_tests = select_typed_test(typed_module, identifier);
    let discovery = discover_harness_test(&typed_tests, &module_name, logical_path, source)?;
    if discovery.tests.len() != 1 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "test.harness.missing").into());
    }
    publish_test_harness(mir, report, &typed_tests, discovery)?;
    Ok(())
}

fn harness_module_name(module: Option<&Module>) -> String {
    module
        .and_then(|module| module.header.as_ref())
        .map(|header| header.path.render().trim_start_matches("::").to_string())
        .unwrap_or_else(|| "Main".to_string())
}

fn select_typed_test(typed_module: &TypedModule, identifier: &str) -> TypedModule {
    let mut typed_tests = typed_module.clone();
    typed_tests
        .tests
        .retain(|test| test.identifier == identifier);
    typed_tests
}

fn discover_harness_test(
    typed_tests: &TypedModule,
    module_name: &str,
    logical_path: &str,
    source: &str,
) -> Result<TestDiscoveryArtifact, Box<dyn std::error::Error>> {
    let discovery = build_test_discovery(
        typed_tests,
        &TestDiscoveryContext {
            package: None,
            module: module_name,
            logical_path,
            source,
            dependency_hash: None,
        },
    )
    .map_err(|code| io::Error::new(io::ErrorKind::InvalidData, code))?;
    Ok(discovery)
}

fn publish_test_harness(
    mir: &mut MirModule,
    report: &TypecheckReport,
    typed_tests: &TypedModule,
    mut discovery: TestDiscoveryArtifact,
) -> Result<(), Box<dyn std::error::Error>> {
    mir.attach_test_profile(typed_tests, &discovery)
        .map_err(|code| io::Error::new(io::ErrorKind::InvalidData, code))?;
    let harness = discovery.tests[0].harness_symbol.clone();
    mir.lower_test_harness_exit_status(&harness)
        .map_err(|code| io::Error::new(io::ErrorKind::InvalidData, code))?;
    report.detach_source_entry(mir, &discovery.tests[0].identifier, &harness);
    rename_harness_entry(mir, &harness)?;
    discovery.tests[0].harness_symbol = "main".to_string();
    mir.test_descriptors = discovery.tests;
    Ok(())
}

fn rename_harness_entry(
    mir: &mut MirModule,
    harness: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let function = mir
        .functions
        .iter_mut()
        .find(|function| function.name == harness)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "test.harness.missing"))?;
    function.name = "main".to_string();
    for requirement in &mut function.capability_requirements {
        requirement.target.clone_from(&function.name);
    }
    Ok(())
}
