//! Tests public source module linking and its allocation envelopes.
use reml_frontend::parser::{ast::Module, ParseResult, ParserDriver};
use reml_frontend::typeck::{
    SourceModuleInput, SourceModuleTypecheckError, TypecheckConfig, TypecheckDriver,
};

fn parse(source: &str) -> ParseResult<Module> {
    let report = ParserDriver::parse(source);
    assert!(report.diagnostics.is_empty(), "{:?}", report.diagnostics);
    report
}

#[test]
fn source_linking_keeps_entry_aliases_execution_and_allocation_seals_in_both_orders() {
    let helper = parse("module helper\npub fn answer() -> Int64 { 42 }");
    for use_decl in [
        "use package.helper as helper",
        "use package.helper.answer as result",
    ] {
        let call = if use_decl.ends_with("result") {
            "result()"
        } else {
            "helper.answer()"
        };
        let main = parse(&format!(
            "module main\n{use_decl}\nfn main() -> Int64 {{ {call} }}"
        ));
        for reverse in [false, true] {
            let mut modules = vec![
                SourceModuleInput {
                    module_path: "main",
                    module: main.value.as_ref().unwrap(),
                    source: None,
                },
                SourceModuleInput {
                    module_path: "helper",
                    module: helper.value.as_ref().unwrap(),
                    source: None,
                },
            ];
            let mut paths = [main.path_syntax.as_slice(), helper.path_syntax.as_slice()];
            if reverse {
                modules.reverse();
                paths.reverse();
            }
            let report = TypecheckDriver::infer_source_modules_with_path_syntax(
                &modules,
                usize::from(reverse),
                &TypecheckConfig::default(),
                &paths,
            )
            .unwrap();
            assert!(report.can_publish_mir(), "{:?}", report.violations);
            let value = serde_json::to_value(&report.mir).unwrap();
            for function in &report.mir.functions {
                let wire = serde_json::to_value(function).unwrap();
                let actual =
                    reml_mir::mir_function_allocation_body_sha256(&wire).unwrap();
                assert_eq!(
                    function.allocation_body_sha256.as_deref(),
                    Some(actual.as_str())
                );
            }
            let program = reml_interpreter::ExecutableMirProgram::load_json(
                &serde_json::to_vec(&value).unwrap(),
            )
            .unwrap();
            let result = program.run(
                "main",
                vec![],
                reml_interpreter::InterpreterOptions::default(),
            );
            assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
            assert_eq!(result.value.as_deref(), Some("42"));
        }
    }
}

#[test]
fn source_set_rejects_invalid_entry_and_duplicate_module_before_inference() {
    let config = TypecheckConfig::default();
    assert_eq!(
        TypecheckDriver::infer_source_modules(&[], 0, &config).unwrap_err(),
        SourceModuleTypecheckError::Empty
    );
    let main = parse("fn main() -> Int64 { 42 }");
    let source = SourceModuleInput {
        module_path: "main",
        module: main.value.as_ref().unwrap(),
        source: None,
    };
    assert_eq!(
        TypecheckDriver::infer_source_modules(&[source], 1, &config).unwrap_err(),
        SourceModuleTypecheckError::EntryOutOfBounds
    );
    assert_eq!(
        TypecheckDriver::infer_source_modules(&[source, source], 0, &config).unwrap_err(),
        SourceModuleTypecheckError::DuplicateModule("main".into())
    );
}

#[test]
fn source_set_rejects_duplicate_public_definition() {
    let module = parse("pub fn answer() -> Int64 { 1 }\npub fn answer() -> Int64 { 2 }");
    let error = TypecheckDriver::infer_source_modules(
        &[SourceModuleInput {
            module_path: "helper",
            module: module.value.as_ref().unwrap(),
            source: None,
        }],
        0,
        &TypecheckConfig::default(),
    )
    .unwrap_err();
    assert_eq!(
        error,
        SourceModuleTypecheckError::DuplicateDefinition("helper.answer".into())
    );
}
