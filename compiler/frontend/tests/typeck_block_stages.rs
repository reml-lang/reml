//! Compares block statement order, scope, tail expressions, and defer with the public artifacts from before the split.
use reml_frontend::parser::{
    ast::{DeclKind, ExprKind, PatternKind, StmtKind},
    ParserDriver,
};
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

#[test]
fn block_stages_keep_scope_tail_dictionary_and_diagnostic_order() {
    let sources = [
        ("fn mixed(value: Int64) -> Int64 { let local = value; let fixed: Int64 = 2; var current = local; current =  fixed; defer current =  current + 1; current }", true),
        ("fn empty() -> Unit {}\nfn declarations() -> Unit { let value = 1; let fixed: Int64 = 2; var current = value }\ntest assertions { expect true; require true }", true),
        ("fn scope(value: Int64) -> Int64 { let inside = { let value = 2; value }; value + inside }", true),
        ("fn stopped() -> Int64 { return 1; missing }\nfn immutable() { let value = 1; value =  true }\ntest assertions { expect 1; require 2 }", false),
    ];
    let mut actual = Vec::new();
    for (source, accepted) in sources {
        let parsed = ParserDriver::parse(source);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let mut module = parsed.value.unwrap();
        // Build the public AST directly to test existing const inference. The parser currently rejects const in a block.
        for function in &mut module.functions {
            if let ExprKind::Block { statements, .. } = &mut function.body.kind {
                for statement in statements {
                    if let StmtKind::Decl { decl } = &mut statement.kind {
                        if let DeclKind::Let {
                            pattern,
                            value,
                            type_annotation: Some(annotation),
                            ..
                        } = &decl.kind
                        {
                            if let PatternKind::Var(name) = &pattern.kind {
                                if name.name == "fixed" {
                                    decl.kind = DeclKind::Const {
                                        comptime: false,
                                        name: name.clone(),
                                        value: value.clone(),
                                        type_annotation: annotation.clone(),
                                    };
                                }
                            }
                        }
                    }
                }
            }
        }
        let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
        assert_eq!(
            report.can_publish_mir(),
            accepted,
            "{:?}",
            report.violations
        );
        actual.push(serde_json::json!({
            "functions": report.functions, "constraints": report.constraints,
            "violations": report.violations, "typed": report.typed_module, "mir": report.mir,
        }));
    }
    let actual = serde_json::to_value(actual).unwrap();
    let expected: serde_json::Value =
        serde_json::from_slice(include_bytes!("fixtures/typeck_block_stages.json")).unwrap();
    assert_eq!(actual, expected);
}
