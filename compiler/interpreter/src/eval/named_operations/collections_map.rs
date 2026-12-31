//! Map value operations that borrow only the diagnostic location and allocator.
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
        "base.builtin.map.empty" | "base.builtin.map.empty_map" => {
            context.allocate(MirValue::Map(Vec::new()))
        }
        "base.builtin.map.insert" => match args.as_slice() {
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
                "base.builtin.map.insert argument mismatch",
            )),
        },
        "base.builtin.map.get" => match args.as_slice() {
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
                "base.builtin.map.get argument mismatch",
            )),
        },
        "base.builtin.map.contains" | "base.builtin.map.contains_key" => {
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
                    "base.builtin.map.contains_key argument mismatch",
                )),
            }
        }
        reml_contracts::stdlib::v3::MAP_LEN => match args.as_slice() {
            [MirValue::Map(entries)] => Ok(MirValue::Int(entries.len() as i128)),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "base.builtin.map.len argument mismatch",
            )),
        },
        "base.builtin.map.to_list" => match args.as_slice() {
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
                "base.builtin.map.to_list argument mismatch",
            )),
        },
        "base.builtin.map.keys" | "base.builtin.map.values" => match args.as_slice() {
            [MirValue::Map(entries)] => {
                let values = entries
                    .iter()
                    .map(|(key, value)| if name.ends_with("keys") { key } else { value })
                    .cloned()
                    .collect();
                context.allocate(MirValue::Iter(IterValue::from_values(values)))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                format!("{name} argument mismatch"),
            )),
        },
        "base.builtin.map.remove" => match args.as_slice() {
            [MirValue::Map(entries), key] => {
                let mut result = entries.clone();
                let removed = result
                    .iter()
                    .position(|(current, _)| mir_collection_value_eq(current, key))
                    .map(|index| result.remove(index).1);
                context.allocate(MirValue::Tuple(vec![
                    mir_option(removed),
                    MirValue::Map(result),
                ]))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "base.builtin.map.remove argument mismatch",
            )),
        },
        "base.builtin.map.from_list" => match args.as_slice() {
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
                "base.builtin.map.from_list argument mismatch",
            )),
        },
        "base.builtin.map.from_pairs" => match args.as_slice() {
            [MirValue::Array(values)] => {
                context.allocate(match map_entries_from_values(values, true) {
                    Ok(entries) => MirValue::Constructor {
                        name: "Ok".into(),
                        args: vec![MirValue::Map(entries)],
                    },
                    Err(MapEntriesError::Duplicate(key)) => {
                        collect_duplicate_key(key, "Map.from_pairs rejected duplicate key")
                    }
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
                "base.builtin.map.from_pairs argument mismatch",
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
