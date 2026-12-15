//! Set value operations that borrow only the diagnostic location and allocator.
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
        "std.collections.set.empty" | "std.collections.set.empty_set" => {
            context.allocate(MirValue::Set(Vec::new()))
        }
        "std.collections.set.insert" => match args.as_slice() {
            [MirValue::Set(values), value] => {
                let mut result = values.clone();
                if !result
                    .iter()
                    .any(|current| mir_collection_value_eq(current, value))
                {
                    result.push(value.clone());
                    result.sort_by(mir_collection_value_cmp);
                }
                context.allocate(MirValue::Set(result))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.collections.set.insert argument mismatch",
            )),
        },
        "std.collections.set.contains" => match args.as_slice() {
            [MirValue::Set(values), value] => Ok(MirValue::Bool(
                values
                    .iter()
                    .any(|current| mir_collection_value_eq(current, value)),
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.collections.set.contains argument mismatch",
            )),
        },
        "std.collections.set.len" => match args.as_slice() {
            [MirValue::Set(values)] => Ok(MirValue::Int(values.len() as i128)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.collections.set.len argument mismatch",
            )),
        },
        "std.collections.set.is_empty" => match args.as_slice() {
            [MirValue::Set(values)] => Ok(MirValue::Bool(values.is_empty())),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.collections.set.is_empty argument mismatch",
            )),
        },
        "std.collections.set.to_list" => match args.as_slice() {
            [MirValue::Set(values)] => context.allocate(MirValue::Array(values.clone())),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.collections.set.to_list argument mismatch",
            )),
        },
        "std.collections.set.from_list" => match args.as_slice() {
            [MirValue::Array(values)] => {
                context.allocate(MirValue::Set(mir_set_from_values(values.clone())))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.collections.set.from_list argument mismatch",
            )),
        },
        "std.collections.set.difference" => match args.as_slice() {
            [MirValue::Set(left), MirValue::Set(right)] => context.allocate(MirValue::Set(
                left.iter()
                    .filter(|value| {
                        !right
                            .iter()
                            .any(|current| mir_collection_value_eq(current, value))
                    })
                    .cloned()
                    .collect(),
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.collections.set.difference argument mismatch",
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
