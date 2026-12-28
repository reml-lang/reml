//! Lowers inline composite values by borrowing JSON nodes and existing SSA values.
use super::{
    box_typed_scalar, build_inline_lambda_function, emit_array_element_expr,
    emit_literal_value_from_json, emit_memory_layout_query, emit_raw_string_owner_call,
    emit_string_concat, ensure_array_element_pointer, ensure_i64_value, ensure_string_value,
    extract_inline_ident_name, inline_creates_arc_value, inline_lambda_symbol,
    map_type_token_to_llvm, normalize_boxed_number, normalize_llvm_type_name,
    register_closure_new_decl, register_tuple_get_decl, release_inline_arc,
    resolve_inline_identifier_operand, sanitize_llvm_ident, EmittedValue, LlvmBuilder, LlvmInstr,
    INTRINSIC_CLOSURE_NEW, INTRINSIC_TUPLE_GET,
};

pub(super) fn literal(node: &serde_json::Value, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    if let Some(literal) = node.get("value") {
        if let Some(value) = emit_literal_value_from_json(literal, ssa) {
            return Some(ensure_array_element_pointer(value, ssa));
        }
    }
    None
}

pub(super) fn rec(node: &serde_json::Value, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    if let Some(expr) = node.get("expr").or_else(|| node.get("target")) {
        let prev_override = ssa.rec_inline_override().map(|value| value.to_string());
        if let Some(binding) = ssa.rec_binding_name() {
            ssa.set_rec_inline_override(Some(binding.to_string()));
        }
        let mut value = emit_array_element_expr(expr, ssa);
        ssa.set_rec_inline_override(prev_override);
        if let Some(name) = extract_inline_ident_name(expr) {
            value
                .instrs
                .push(LlvmInstr::Comment(format!("rec marker: {name}")));
        } else {
            value.instrs.push(LlvmInstr::Comment("rec marker".into()));
        }
        return Some(value);
    }
    None
}

pub(super) fn identifier(node: &serde_json::Value, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    if let Some(name) = node
        .get("name")
        .and_then(|value| value.as_str())
        .or_else(|| {
            node.get("ident")
                .and_then(|ident| ident.get("name"))
                .and_then(|value| value.as_str())
        })
    {
        if let Some(value) = emit_memory_layout_query(name, ssa) {
            return Some(ensure_array_element_pointer(value, ssa));
        }
        let (operand, mut instrs) = resolve_inline_identifier_operand(name, ssa);
        if let Some(operand) = operand {
            let resolved_ty = ssa
                .resolve_local(name)
                .map(|binding| binding.ty)
                .or_else(|| ssa.resolve_param(name).cloned())
                .or_else(|| {
                    ssa.resolve_module_binding(name).map(|binding| {
                        map_type_token_to_llvm(&binding.ty, ssa)
                            .unwrap_or_else(|| normalize_llvm_type_name(&binding.ty, ssa))
                    })
                })
                .unwrap_or_else(|| ssa.pointer_type());
            if resolved_ty == ssa.string_type() {
                instrs.extend(emit_raw_string_owner_call(&operand, true, ssa));
            }
            let source_ty = ssa.named_source_type(name);
            let value = EmittedValue {
                ty: resolved_ty,
                operand,
                instrs,
            };
            let value = if value.ty == ssa.pointer_type() {
                value
            } else {
                let value = normalize_boxed_number(value, source_ty.as_deref(), ssa);
                box_typed_scalar(value, source_ty.as_deref(), ssa)
            };
            return Some(ensure_array_element_pointer(value, ssa));
        }
        if name == "None" {
            return Some(EmittedValue {
                ty: ssa.pointer_type(),
                operand: "null".into(),
                instrs: vec![LlvmInstr::Comment("array element None -> null".into())],
            });
        }
        if ssa.is_user_ctor(name) {
            let result = ssa.new_tmp("ctor");
            let mut instrs = vec![LlvmInstr::Comment(format!(
                "array element ctor {name} -> value"
            ))];
            instrs.push(LlvmInstr::Call {
                result: Some(result.clone()),
                ret_ty: ssa.pointer_type(),
                callee: format!("@{}", sanitize_llvm_ident(name)),
                args: vec![(ssa.pointer_type(), "null".into())],
            });
            return Some(EmittedValue {
                ty: ssa.pointer_type(),
                operand: result,
                instrs,
            });
        }
        return Some(EmittedValue {
            ty: ssa.pointer_type(),
            operand: format!("%{}", sanitize_llvm_ident(name)),
            instrs: vec![LlvmInstr::Comment(format!(
                "array element ident {name} -> unresolved"
            ))],
        });
    }
    None
}

pub(super) fn cast(node: &serde_json::Value, ssa: &mut LlvmBuilder) -> EmittedValue {
    let target = node
        .get("target")
        .and_then(|target| target.get("kind"))
        .and_then(|kind| kind.get("name"))
        .and_then(|name| name.get("name"))
        .and_then(|name| name.as_str());
    if matches!(target, Some("Int" | "UInt" | "USize")) {
        if let Some(inner) = node.get("expr") {
            // Int, UInt, and USize are all boxed i64 values in the current native representation.
            // An inline composite cast passes on the type-checked value with the same representation.
            return emit_array_element_expr(inner, ssa);
        }
    }
    ssa.record_recovery_error(
        "backend.lowering.unsupported_inline_cast",
        "Int/UInt/USize inline cast",
        target.unwrap_or("missing"),
        "inline composite cast is unsupported; recovered with null",
    );
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: "null".into(),
        instrs: vec![LlvmInstr::Comment("inline cast unsupported -> null".into())],
    }
}

pub(super) fn binary(node: &serde_json::Value, ssa: &mut LlvmBuilder) -> EmittedValue {
    let operator = node.get("operator").and_then(|value| value.as_str());
    let left = node.get("left");
    let right = node.get("right");
    if let (Some("Add" | "+"), Some(left), Some(right)) = (operator, left, right) {
        let lhs = emit_array_element_expr(left, ssa);
        let rhs = emit_array_element_expr(right, ssa);
        let string_ty = ssa.string_type();
        let wants_string = lhs.ty == string_ty
            || rhs.ty == string_ty
            || lhs.ty == ssa.pointer_type()
            || rhs.ty == ssa.pointer_type();
        if wants_string {
            let left_owner = inline_creates_arc_value(left, ssa).then(|| lhs.operand.clone());
            let right_owner = inline_creates_arc_value(right, ssa).then(|| rhs.operand.clone());
            let lhs = ensure_string_value(lhs, ssa, "inline binary add lhs");
            let rhs = ensure_string_value(rhs, ssa, "inline binary add rhs");
            let mut value = emit_string_concat(lhs, rhs, ssa);
            for owner in [left_owner, right_owner].into_iter().flatten() {
                value.instrs.push(release_inline_arc(owner, ssa));
            }
            return ensure_array_element_pointer(value, ssa);
        }
        let lhs = ensure_i64_value(lhs, ssa, "inline binary add lhs");
        let rhs = ensure_i64_value(rhs, ssa, "inline binary add rhs");
        let mut instrs = lhs.instrs;
        instrs.extend(rhs.instrs);
        let result = ssa.new_tmp("add");
        instrs.push(LlvmInstr::BinOp {
            result: result.clone(),
            op: "add".into(),
            ty: "i64".into(),
            lhs: lhs.operand,
            rhs: rhs.operand,
        });
        return ensure_array_element_pointer(
            EmittedValue {
                ty: "i64".into(),
                operand: result,
                instrs,
            },
            ssa,
        );
    }
    ssa.record_recovery_error(
        "backend.lowering.unsupported_inline_binary_operator",
        "inline addition",
        operator.unwrap_or("missing"),
        "inline collection binary expression is unsupported; recovered with null",
    );
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: "null".into(),
        instrs: vec![LlvmInstr::Comment(
            "binary element unsupported -> null".into(),
        )],
    }
}

pub(super) fn lambda(node: &serde_json::Value, ssa: &mut LlvmBuilder) -> EmittedValue {
    let body = node.get("body");
    if let Some(body) = body {
        let params = node
            .get("params")
            .and_then(|value| value.as_array())
            .map(|value| value.as_slice())
            .unwrap_or(&[]);
        let symbol = inline_lambda_symbol(ssa.current_function_name());
        let llvm_fn = build_inline_lambda_function(symbol.clone(), params, body, ssa);
        ssa.push_inline_lambda_function(llvm_fn);
        register_closure_new_decl(ssa);
        let mut instrs = vec![LlvmInstr::Comment(format!("inline lambda -> {symbol}"))];
        let result = ssa.new_tmp("inline_lambda");
        instrs.push(LlvmInstr::Call {
            result: Some(result.clone()),
            ret_ty: ssa.pointer_type(),
            callee: INTRINSIC_CLOSURE_NEW.into(),
            args: vec![
                (ssa.pointer_type(), "null".into()),
                (ssa.pointer_type(), symbol),
            ],
        });
        ssa.owned_closure_temporaries.insert(result.clone());
        return EmittedValue {
            ty: ssa.pointer_type(),
            operand: result,
            instrs,
        };
    }
    ssa.record_recovery_error(
        "backend.lowering.missing_inline_lambda_body",
        "inline lambda body",
        "missing",
        "inline lambda body is missing; recovered with null",
    );
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: "null".into(),
        instrs: vec![LlvmInstr::Comment(
            "inline lambda missing body -> null".into(),
        )],
    }
}

pub(super) fn tuple_access(node: &serde_json::Value, ssa: &mut LlvmBuilder) -> EmittedValue {
    let index = node.get("index").and_then(|value| value.as_i64());
    let target = node.get("target").and_then(|value| value.get("kind"));
    let name = target.and_then(extract_inline_ident_name);
    if let (Some(index), Some(name)) = (index, name) {
        let (target_operand, mut instrs) = resolve_inline_identifier_operand(name, ssa);
        if target_operand.is_none() {
            instrs.push(LlvmInstr::Comment(format!(
                "tuple_access target {name} -> unresolved"
            )));
        }

        if let Some(target_operand) = target_operand {
            register_tuple_get_decl(ssa);
            let result = ssa.new_tmp("tuple_elem");
            instrs.push(LlvmInstr::Call {
                result: Some(result.clone()),
                ret_ty: ssa.pointer_type(),
                callee: INTRINSIC_TUPLE_GET.into(),
                args: vec![
                    (ssa.pointer_type(), target_operand),
                    (ssa.target_sized_integer_type(), index.to_string()),
                ],
            });
            return EmittedValue {
                ty: ssa.pointer_type(),
                operand: result,
                instrs,
            };
        }
    }
    ssa.record_recovery_error(
        "backend.lowering.unsupported_inline_tuple_access",
        "resolvable tuple access",
        "unresolved or malformed",
        "inline tuple access is unsupported; recovered with null",
    );
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: "null".into(),
        instrs: vec![LlvmInstr::Comment(
            "tuple_access element unsupported -> null".into(),
        )],
    }
}

pub(super) mod field;

pub(super) mod call;

pub(super) mod common;
