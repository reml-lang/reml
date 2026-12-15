//! Text pretty-printing value operations that borrow only the diagnostic location and allocator.
use super::super::*;
use super::ValueOperationContext;

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let function_name = context.function_name;
    let expr = context.expr;
    match name {
        "std.text.pretty.cst_printer" => match args.as_slice() {
            [] => context.allocate(MirValue::Constructor {
                name: "CstPrinter".into(),
                args: Vec::new(),
            }),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.pretty.cst_printer argument mismatch",
            )),
        },
        "std.text.pretty.cst_doc" => match args.as_slice() {
            [MirValue::Constructor { name, .. }, MirValue::Cst(tree)] if name == "CstPrinter" => {
                context.allocate(MirValue::Constructor {
                    name: "Doc".into(),
                    args: vec![MirValue::String(tree.source.to_string())],
                })
            }
            [MirValue::Constructor { name, .. }, MirValue::Record(cst)] if name == "CstPrinter" => {
                let Some(MirValue::String(source)) = cst.get("source") else {
                    return Err(at_expr(
                        function_name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "CST source slice is missing",
                    ));
                };
                context.allocate(MirValue::Constructor {
                    name: "Doc".into(),
                    args: vec![MirValue::String(source.clone())],
                })
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.pretty.cst_doc argument mismatch",
            )),
        },
        "std.text.pretty.render" => match args.as_slice() {
            [MirValue::Constructor { name, args }, MirValue::Int(_)] if name == "Doc" => match args
                .as_slice()
            {
                [MirValue::String(source)] => context.allocate(MirValue::String(source.clone())),
                _ => Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "pretty Doc payload mismatch",
                )),
            },
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.text.pretty.render argument mismatch",
            )),
        },
        _ => Err(at_expr(
            function_name,
            expr,
            "execution.mir.operation_unresolved",
            format!("operation is unsupported: {name}"),
        )),
    }
}
