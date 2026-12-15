//! JSON value operations that borrow only the diagnostic location and allocator.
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
        "std.encode.json.null" => match args.as_slice() {
            [] => context.allocate(adt("@Json.Null", Vec::new())),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "Json.null requires no arguments",
            )),
        },
        "std.encode.json.string" => match args.as_slice() {
            [MirValue::String(value)] => {
                context.allocate(adt("@Json.String", vec![MirValue::String(value.clone())]))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "Json.string requires Str",
            )),
        },
        "std.encode.json.bool" => match args.as_slice() {
            [MirValue::Bool(value)] => {
                context.allocate(adt("@Json.Bool", vec![MirValue::Bool(*value)]))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "Json.bool requires Bool",
            )),
        },
        "std.encode.json.number" => match args.as_slice() {
            [value @ (MirValue::Int(_) | MirValue::UInt(_))] => {
                context.allocate(adt("@Json.Number", vec![value.clone()]))
            }
            [MirValue::Float(value)] if value.is_finite() => {
                context.allocate(adt("@Json.Number", vec![MirValue::Float(*value)]))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "Json.number requires a finite numeric value",
            )),
        },
        "std.encode.json.array" => match args.as_slice() {
            [MirValue::Array(values)] if values.iter().all(mir_json_value_valid) => {
                context.allocate(adt("@Json.Array", vec![MirValue::Array(values.clone())]))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "Json.array requires List<Json>",
            )),
        },
        "std.encode.json.object" => match args.as_slice() {
            [MirValue::Map(entries)]
                if entries.iter().all(|(key, value)| {
                    matches!(key, MirValue::String(_)) && mir_json_value_valid(value)
                }) =>
            {
                context.allocate(adt("@Json.Object", vec![MirValue::Map(entries.clone())]))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "Json.object requires Map<Str, Json>",
            )),
        },
        "std.encode.json.stringify" => match args.as_slice() {
            [option] => mir_json_option_to_serde(option)
                .map(|value| MirValue::String(value.to_string()))
                .map_err(|message| {
                    at_expr(
                        function_name,
                        expr,
                        "execution.mir.type_contract_missing",
                        message,
                    )
                }),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "Json.stringify requires Option<Json>",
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
