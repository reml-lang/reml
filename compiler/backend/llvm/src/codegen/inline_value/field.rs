//! Handles inline field syntax, special constructors, aggregates, records, and the dynamic ABI.
use crate::codegen::{
    emit_array_element_expr, emit_inline_builtin_call, emit_string_literal_ptr,
    ensure_array_element_pointer, extract_inline_ident_name, parse_result_llvm_type,
    register_field_access_decl, standard_enum_ctor_tag, BuiltinCallKind, EmittedValue, LlvmBuilder,
    LlvmInstr, INTRINSIC_FIELD_ACCESS,
};

pub(in crate::codegen) fn emit(node: &serde_json::Value, ssa: &mut LlvmBuilder) -> EmittedValue {
    let target = node.get("target");
    let field = field_name(node);
    if let (Some(target), Some(field)) = (target, field) {
        if let Some(value) = standard_constructor(target, field, ssa) {
            return value;
        }
        if let Some(value) = ffi_constructor(target, field, ssa) {
            return value;
        }
        if let Some(value) = lsp_constructor(target, field, ssa) {
            return value;
        }
        let target_value = emit_array_element_expr(target, ssa);
        if field == "value" && target_value.ty == parse_result_llvm_type(ssa) {
            return parse_result_value(target_value, ssa);
        }
        let target_value = ensure_array_element_pointer(target_value, ssa);
        if let Some(index) = record_index(target, field, ssa) {
            return record_value(target_value, index, ssa);
        }
        return dynamic_value(target_value, field, ssa);
    }
    ssa.record_recovery_error(
        "backend.lowering.invalid_inline_field_access",
        "inline field access",
        "malformed",
        "inline field access is malformed; recovered with null",
    );
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: "null".into(),
        instrs: vec![LlvmInstr::Comment(
            "field_access element unsupported -> null".into(),
        )],
    }
}

fn field_name(node: &serde_json::Value) -> Option<&str> {
    node.get("field")
        .and_then(|value| value.as_str())
        .or_else(|| {
            node.get("field")
                .and_then(|value| value.get("name"))
                .and_then(|value| value.as_str())
        })
        .or_else(|| node.get("name").and_then(|value| value.as_str()))
}

fn standard_constructor(
    target: &serde_json::Value,
    field: &str,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if let Some(tag) =
        extract_inline_ident_name(target).and_then(|owner| standard_enum_ctor_tag(owner, field))
    {
        ssa.register_decl(format!(
            "declare {} @reml_adt_new(i32, {})",
            ssa.pointer_type(),
            ssa.pointer_type()
        ));
        let result = ssa.new_tmp("inline_standard_ctor");
        return Some(EmittedValue {
            ty: ssa.pointer_type(),
            operand: result.clone(),
            instrs: vec![LlvmInstr::Call {
                result: Some(result),
                ret_ty: ssa.pointer_type(),
                callee: "@reml_adt_new".into(),
                args: vec![
                    ("i32".into(), tag.to_string()),
                    (ssa.pointer_type(), "null".into()),
                ],
            }],
        });
    }
    None
}

fn ffi_constructor(
    target: &serde_json::Value,
    field: &str,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if extract_inline_ident_name(target)
        .map(|name| name == "ffi" || name.ends_with(".dsl"))
        .unwrap_or(false)
    {
        let kind = match field {
            "double" => Some(BuiltinCallKind::FfiDslDouble),
            "int" => Some(BuiltinCallKind::FfiDslInt),
            _ => None,
        };
        if let Some(value) = kind.and_then(|kind| emit_inline_builtin_call(kind, &[], ssa)) {
            return Some(value);
        }
    }
    None
}

fn lsp_constructor(
    target: &serde_json::Value,
    field: &str,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if field == "server"
        && extract_inline_ident_name(target)
            .map(|name| name == "Lsp")
            .unwrap_or(false)
    {
        if let Some(value) = emit_inline_builtin_call(BuiltinCallKind::LspServer, &[], ssa) {
            return Some(value);
        }
    }
    let inline_severity_kind = match field {
        "Error" => Some(BuiltinCallKind::LspDiagnosticSeverityError),
        "Warning" => Some(BuiltinCallKind::LspDiagnosticSeverityWarning),
        "Information" => Some(BuiltinCallKind::LspDiagnosticSeverityInformation),
        "Hint" => Some(BuiltinCallKind::LspDiagnosticSeverityHint),
        _ => None,
    };
    if let Some(kind) = inline_severity_kind {
        if let Some(parent_field) = target
            .get("field")
            .and_then(|value| value.as_str())
            .or_else(|| {
                target
                    .get("field")
                    .and_then(|value| value.get("name"))
                    .and_then(|value| value.as_str())
            })
        {
            if parent_field == "DiagnosticSeverity"
                && extract_inline_ident_name(
                    target.get("target").unwrap_or(&serde_json::Value::Null),
                )
                .map(|name| name == "Lsp")
                .unwrap_or(false)
            {
                if let Some(value) = emit_inline_builtin_call(kind, &[], ssa) {
                    return Some(value);
                }
            }
        }
    }
    None
}

fn parse_result_value(target_value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let mut instrs = target_value.instrs;
    let result = ssa.new_tmp("parse_result_value");
    instrs.push(LlvmInstr::ExtractValue {
        result: result.clone(),
        aggregate_ty: parse_result_llvm_type(ssa),
        aggregate: target_value.operand,
        index: 0,
    });
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

fn record_index(target: &serde_json::Value, field: &str, ssa: &LlvmBuilder) -> Option<usize> {
    let target_ty = extract_inline_ident_name(target).and_then(|name| {
        ssa.resolve_local(name)
            .and_then(|binding| binding.source_ty)
            .or_else(|| ssa.resolve_param(name).cloned())
    });
    if target_ty.as_deref().is_some_and(super::super::needs_named_field_lookup) {
        return None;
    }
    target_ty
        .as_ref()
        .and_then(|ty| ssa.record_field_index(ty, field))
        .or_else(|| ssa.record_field_index("Record<unknown>", field))
}

fn record_value(target_value: EmittedValue, index: usize, ssa: &mut LlvmBuilder) -> EmittedValue {
    let mut instrs = target_value.instrs;
    if target_value.operand == "null" {
        ssa.record_recovery_error(
            "backend.lowering.invalid_inline_field_access",
            &ssa.pointer_type(),
            "null",
            "inline field access target is null; recovered with null",
        );
        instrs.push(LlvmInstr::Comment(
            "field_access target is null -> null".into(),
        ));
        return EmittedValue {
            ty: ssa.pointer_type(),
            operand: "null".into(),
            instrs,
        };
    }
    instrs.push(LlvmInstr::Comment(format!(
        "record_field_access {}[{}]",
        target_value.operand, index
    )));
    let record_ty = format!(
        "{{ {}, {} }}",
        ssa.target_sized_integer_type(),
        ssa.pointer_type()
    );
    let values_ptr_ptr = ssa.new_tmp("record_values_ptr");
    instrs.push(LlvmInstr::Raw(format!(
        "{values_ptr_ptr} = getelementptr inbounds {record_ty}, ptr {}, i32 0, i32 1",
        target_value.operand
    )));
    let values_ptr = ssa.new_tmp("record_values");
    instrs.push(LlvmInstr::Load {
        result: values_ptr.clone(),
        ty: ssa.pointer_type(),
        ptr: values_ptr_ptr,
    });
    let elem_ptr = ssa.new_tmp("record_elem");
    instrs.push(LlvmInstr::Raw(format!(
        "{elem_ptr} = getelementptr inbounds ptr, ptr {values_ptr}, i64 {index}"
    )));
    let result = ssa.new_tmp("record_field");
    instrs.push(LlvmInstr::Load {
        result: result.clone(),
        ty: ssa.pointer_type(),
        ptr: elem_ptr,
    });
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

fn dynamic_value(target_value: EmittedValue, field: &str, ssa: &mut LlvmBuilder) -> EmittedValue {
    let mut instrs = target_value.instrs;
    let (field_ptr, field_instrs) = emit_string_literal_ptr(field, ssa);
    instrs.extend(field_instrs);
    register_field_access_decl(ssa);
    let result = ssa.new_tmp("field");
    instrs.push(LlvmInstr::Comment(format!(
        "field_access {}.{}",
        target_value.operand, field
    )));
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_FIELD_ACCESS.into(),
        args: vec![
            (ssa.pointer_type(), target_value.operand),
            (ssa.pointer_type(), field_ptr),
        ],
    });
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}
