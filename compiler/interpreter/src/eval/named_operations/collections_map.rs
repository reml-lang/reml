//! Map value operations that borrow only the diagnostic location and allocator.
use super::super::*;
use super::ValueOperationContext;
use reml_contracts::stdlib::PairCollectorKind;

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let function_name = context.function_name;
    let expr = context.expr;
    match name {
        "std.collections.map.empty" | "std.collections.map.empty_map" => {
            context.allocate(MirValue::Map(Vec::new()))
        }
        "std.collections.map.insert" => match args.as_slice() {
            [MirValue::Map(entries), key, value] => {
                let mut result = entries.clone();
                if let Some((_, current)) = result
                    .iter_mut()
                    .find(|(current, _)| mir_collection_value_eq(current, key))
                {
                    *current = value.clone();
                } else {
                    result.push((key.clone(), value.clone()));
                }
                result.sort_by(|(left, _), (right, _)| mir_collection_value_cmp(left, right));
                context.allocate(MirValue::Map(result))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.collections.map.insert argument mismatch",
            )),
        },
        "std.collections.map.get" => match args.as_slice() {
            [MirValue::Map(entries), key] => context.allocate(
                entries
                    .iter()
                    .find(|(current, _)| mir_collection_value_eq(current, key))
                    .map(|(_, value)| MirValue::Constructor {
                        name: "Some".into(),
                        args: vec![value.clone()],
                    })
                    .unwrap_or_else(|| MirValue::Constructor {
                        name: "None".into(),
                        args: Vec::new(),
                    }),
            ),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.collections.map.get argument mismatch",
            )),
        },
        "std.collections.map.contains" | "std.collections.map.contains_key" => {
            match args.as_slice() {
                [MirValue::Map(entries), key] => Ok(MirValue::Bool(
                    entries
                        .iter()
                        .any(|(current, _)| mir_collection_value_eq(current, key)),
                )),
                _ => Err(at_expr(
                    function_name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.map.contains_key argument mismatch",
                )),
            }
        }
        "std.collections.map.to_list" => match args.as_slice() {
            [MirValue::Map(entries)] => context.allocate(MirValue::Array(
                entries
                    .iter()
                    .map(|(key, value)| MirValue::Tuple(vec![key.clone(), value.clone()]))
                    .collect(),
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.collections.map.to_list argument mismatch",
            )),
        },
        "std.collections.map.from_list" => match args.as_slice() {
            [MirValue::Array(values)] => {
                let entries = map_entries_from_values(values, false).map_err(|error| {
                    let message = match error {
                        MapEntriesError::InvalidTuple(message) => message,
                        MapEntriesError::Duplicate(_) => "duplicate map key",
                    };
                    at_expr(
                        function_name,
                        expr,
                        "execution.mir.type_contract_missing",
                        message,
                    )
                })?;
                context.allocate(MirValue::Map(entries))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.collections.map.from_list argument mismatch",
            )),
        },
        "std.collections.map.from_pairs" => match args.as_slice() {
            [MirValue::Array(values)] => {
                context.allocate(match map_entries_from_values(values, true) {
                    Ok(entries) => MirValue::Constructor {
                        name: "Ok".into(),
                        args: vec![MirValue::Map(entries)],
                    },
                    Err(MapEntriesError::Duplicate(key)) => collect_duplicate_key(
                        key,
                        PairCollectorKind::Map,
                        "Map.from_pairs rejected duplicate key",
                    ),
                    Err(MapEntriesError::InvalidTuple(_)) => adt(
                        "Err",
                        vec![collect_error_record(
                            "IteratorFailure",
                            "collections.map.from_pairs.expected_tuple",
                            mir_none(),
                        )],
                    ),
                })
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.collections.map.from_pairs argument mismatch",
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
