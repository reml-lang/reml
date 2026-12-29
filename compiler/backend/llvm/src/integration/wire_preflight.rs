//! Checks pilot variants and remaining wire payloads before acceptance.
use super::{MirPilotSubsetError, MirResidualWireError};
use reml_mir::{MirPilotExprKind, MirScalarLiteral, MirWireExprKind};
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) fn validate_pilot_subset_variants(root: &Value) -> Result<(), MirPilotSubsetError> {
    let owners = ["functions", "active_patterns"]
        .into_iter()
        .flat_map(|key| {
            root.get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
        });
    for owner in owners {
        let exprs = owner
            .get("exprs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        for expr in exprs {
            validate_pilot_expr(expr)?;
        }
    }
    Ok(())
}

fn validate_literal_pilot_value(kind_value: &Value) -> Result<(), ()> {
    let Some(payload) = kind_value.get("value") else {
        return Err(());
    };
    let normalized = payload;
    if is_deferred_composite_literal(normalized) {
        return Ok(());
    }
    serde_json::from_value::<MirScalarLiteral>(normalized.clone())
        .map(|_| ())
        .map_err(|_| ())
}

pub(super) fn validate_residual_wire_payloads(root: &Value) -> Result<(), MirResidualWireError> {
    for owner_key in ["functions", "active_patterns"] {
        for owner in root
            .get(owner_key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            validate_owner_payloads(owner)?;
        }
    }

    validate_module_bindings(root.get("module_bindings"))?;
    Ok(())
}

fn validate_identifier_payload(value: Option<&Value>) -> Result<(), ()> {
    let value = value.and_then(Value::as_object).ok_or(())?;
    value
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .ok_or(())?;
    let span = value.get("span").and_then(Value::as_object).ok_or(())?;
    span.get("start").and_then(Value::as_u64).ok_or(())?;
    span.get("end").and_then(Value::as_u64).ok_or(())?;
    Ok(())
}

fn validate_wire_literal(value: Option<&Value>) -> Result<(), ()> {
    let value = value.and_then(Value::as_object).ok_or(())?;
    match value.get("kind").and_then(Value::as_str).ok_or(())? {
        "int" | "float" | "char" | "string" | "bool" | "unit" => {
            serde_json::from_value::<MirScalarLiteral>(Value::Object(value.clone()))
                .map(|_| ())
                .map_err(|_| ())
        }
        "bytes" => value
            .get("value")
            .and_then(reml_mir::byte_literal_value)
            .map(|_| ())
            .ok_or(()),
        "tuple" | "array" | "set" => value
            .get("elements")
            .and_then(Value::as_array)
            .ok_or(())?
            .iter()
            .try_for_each(validate_literal_expr),
        "record" => {
            // Structural records have no nominal type name. Validate the named payload only if
            // `type_name` is present, so anonymous records emitted by the frontend remain valid.
            if let Some(type_name) = value.get("type_name") {
                extract_wire_name(type_name).ok_or(())?;
            }
            value
                .get("fields")
                .and_then(Value::as_array)
                .ok_or(())?
                .iter()
                .try_for_each(|field| {
                    field
                        .get("key")
                        .and_then(|key| key.get("name"))
                        .and_then(Value::as_str)
                        .filter(|name| !name.is_empty())
                        .ok_or(())?;
                    validate_literal_expr(field.get("value").ok_or(())?)
                })
        }
        _ => Err(()),
    }
}

fn validate_literal_expr(value: &Value) -> Result<(), ()> {
    let node = match value.get("kind") {
        Some(kind) if kind.is_object() => kind,
        _ => value,
    };
    match node.get("kind").and_then(Value::as_str) {
        Some("literal") => validate_wire_literal(node.get("value")),
        Some("identifier") => {
            if node.get("ident").is_some() {
                validate_identifier_payload(node.get("ident"))
            } else {
                validate_identifier_payload(Some(node))
            }
        }
        Some("call") => {
            validate_literal_expr(node.get("callee").ok_or(())?)?;
            node.get("args")
                .and_then(Value::as_array)
                .ok_or(())?
                .iter()
                .try_for_each(validate_literal_expr)
        }
        Some("field_access") => {
            validate_literal_expr(node.get("target").ok_or(())?)?;
            extract_wire_name(node.get("field").ok_or(())?)
                .map(|_| ())
                .ok_or(())
        }
        Some("binary") => {
            node.get("operator")
                .and_then(Value::as_str)
                .filter(|operator| !operator.is_empty())
                .ok_or(())?;
            validate_literal_expr(node.get("left").ok_or(())?)?;
            validate_literal_expr(node.get("right").ok_or(())?)
        }
        Some("as_cast") => {
            validate_literal_expr(node.get("expr").ok_or(())?)?;
            node.get("target")
                .and_then(|target| target.get("kind"))
                .and_then(|kind| kind.get("name"))
                .and_then(extract_wire_name)
                .map(|_| ())
                .ok_or(())
        }
        _ => Err(()),
    }
}

fn extract_wire_name(value: &Value) -> Option<&str> {
    match value {
        Value::String(name) => (!name.is_empty()).then_some(name.as_str()),
        Value::Object(value) => value
            .get("name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty()),
        _ => None,
    }
}

fn pilot_variant_label(expr: &Value, outer_kind: &str) -> String {
    expr.get("kind")
        .and_then(|kind| kind.get("value"))
        .and_then(|value| value.get("kind"))
        .and_then(Value::as_str)
        .map(|inner| format!("{outer_kind}.{inner}"))
        .unwrap_or_else(|| outer_kind.to_string())
}

pub(super) fn is_deferred_composite_literal(value: &Value) -> bool {
    matches!(
        value.get("kind").and_then(Value::as_str),
        Some("bytes" | "tuple" | "array" | "set" | "record")
    )
}

fn is_known_legacy_expr_kind(kind: &str) -> bool {
    matches!(
        kind,
        "as_cast"
            | "format_call"
            | "block"
            | "return"
            | "propagate"
            | "panic"
            | "lambda"
            | "rec"
            | "match"
            | "binary"
            | "if_else"
            | "while"
            | "perform_call"
            | "handle"
            | "resume"
            | "effect_block"
            | "async"
            | "await"
            | "unsafe"
            | "asm"
            | "llvm_ir"
            | "field_access"
            | "tuple_access"
            | "tuple"
            | "array"
            | "array_repeat"
            | "record"
            | "index"
            | "identifier"
            | "extern_address"
            | "function_address"
            | "unknown"
    )
}

fn validate_pilot_expr(expr: &Value) -> Result<(), MirPilotSubsetError> {
    let Some(kind) = expr
        .get("kind")
        .and_then(|kind| kind.get("kind"))
        .and_then(Value::as_str)
    else {
        return Ok(());
    };
    match kind {
        "literal" => {
            let kind_value = expr.get("kind").cloned().unwrap_or(Value::Null);
            validate_literal_pilot_value(&kind_value).map_err(|_| {
                MirPilotSubsetError::UnsupportedVariant {
                    kind: pilot_variant_label(expr, kind),
                }
            })?;
        }
        "call" | "match" => {
            let kind_value = expr.get("kind").cloned().unwrap_or(Value::Null);
            serde_json::from_value::<MirPilotExprKind>(kind_value).map_err(|_| {
                MirPilotSubsetError::UnsupportedVariant {
                    kind: kind.to_string(),
                }
            })?;
        }
        "loop" | "loop_control" | "break_value" | "while_match" | "iter_open" | "iter_next"
        | "array_length" | "for" => {
            let kind_value = expr.get("kind").cloned().unwrap_or(Value::Null);
            let parsed = serde_json::from_value::<MirWireExprKind>(kind_value);
            if !matches!(
                parsed,
                Ok(MirWireExprKind::LoopControl { .. }
                    | MirWireExprKind::Loop { .. }
                    | MirWireExprKind::BreakValue { .. }
                    | MirWireExprKind::WhileMatch { .. }
                    | MirWireExprKind::IterOpen { .. }
                    | MirWireExprKind::IterNext { .. }
                    | MirWireExprKind::ArrayLength { .. }
                    | MirWireExprKind::For {
                        lowered: Some(_),
                        ..
                    })
            ) {
                return Err(MirPilotSubsetError::UnsupportedVariant {
                    kind: kind.to_string(),
                });
            }
        }
        known if is_known_legacy_expr_kind(known) => {}
        unknown => {
            return Err(MirPilotSubsetError::UnsupportedVariant {
                kind: unknown.to_string(),
            });
        }
    }
    Ok(())
}

fn validate_owner_payloads(owner: &Value) -> Result<(), MirResidualWireError> {
    let owner_name = owner
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("<unknown>");
    let exprs = owner
        .get("exprs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    for expr in exprs {
        validate_expr_payload(expr, owner_name)?;
    }
    Ok(())
}

fn validate_expr_payload(expr: &Value, owner_name: &str) -> Result<(), MirResidualWireError> {
    let expr_id = expr.get("id").and_then(Value::as_u64).unwrap_or(u64::MAX);
    let Some(kind) = expr.get("kind") else {
        return Ok(());
    };
    match kind.get("kind").and_then(Value::as_str) {
        Some("identifier") => validate_identifier_payload(kind.get("ident")).map_err(|_| {
            MirResidualWireError::new(
                "backend.mir.identifier.invalid",
                format!("owner={owner_name} expr_id={expr_id}"),
            )
        })?,
        Some("extern_address")
            if kind
                .get("binding")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty) =>
        {
            return Err(MirResidualWireError::new(
                "backend.mir.extern.address_binding_missing",
                format!("owner={owner_name} expr_id={expr_id}"),
            ));
        }
        Some("literal") => validate_wire_literal(kind.get("value")).map_err(|_| {
            MirResidualWireError::new(
                "backend.mir.literal.invalid",
                format!("owner={owner_name} expr_id={expr_id}"),
            )
        })?,
        _ => {}
    }
    Ok(())
}

fn validate_module_bindings(bindings: Option<&Value>) -> Result<(), MirResidualWireError> {
    let mut binding_names = BTreeSet::new();
    for (index, binding) in bindings
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .enumerate()
    {
        let name = read_module_binding_name(binding, index)?;
        if !binding_names.insert(name) {
            return Err(MirResidualWireError::new(
                "backend.mir.module_binding.duplicate",
                format!("binding={index}"),
            ));
        }
    }
    Ok(())
}

fn read_module_binding_name(binding: &Value, index: usize) -> Result<&str, MirResidualWireError> {
    let name = binding
        .get("name")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty());
    let ty = binding
        .get("ty")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty());
    let function = binding
        .get("function")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty());
    if name.is_none() || ty.is_none() || function.is_none() || binding.get("span").is_none() {
        return Err(MirResidualWireError::new(
            "backend.mir.module_binding.invalid",
            format!("binding={index}"),
        ));
    }
    Ok(name.expect("checked above"))
}
