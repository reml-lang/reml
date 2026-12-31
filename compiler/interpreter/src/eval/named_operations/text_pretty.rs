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
