//! Resolves standard APIs, native function values, and fields of ParseResult and other records.
use super::super::{
    append_native_launch_id, box_unless_pointer, builtin_api_routes,
    coerce_emitted_value_to_llvm_type, coerce_numeric_scalar, emit_builtin_call,
    emit_enum_tag_argument, emit_interop_resource_layout_bundle,
    emit_io_diagnostic_result_conversion, emit_io_metadata_field_access,
    emit_native_callback_layout, emit_native_io_result_conversion, emit_native_service_handler,
    emit_official_parse_descriptor_bundle, emit_parse_result_owner_call,
    emit_profile_net_descriptor_bundle, emit_profile_platform_descriptor_bundle,
    emit_string_literal_ptr, emit_url_field_access, emit_value_expr, ensure_record_field_pointer,
    extract_local_name_from_summary, infer_expr_source_type, instantiated_function_type,
    intrinsic_unbox_for_type, is_official_parse_generic_symbol, is_profile_net_generic_symbol,
    is_profile_platform_generic_symbol, map_type_token_to_llvm, native_callback_context_record,
    native_closure_signature, native_function_arity, native_io_diagnostic_result,
    native_io_error_result, native_record_boundary_plan, native_result_callback_error,
    native_service_handler_index, native_source_callback_symbol, panic_flow,
    parse_result_llvm_type, platform_resource_consumes_first_argument, propagating_io_symbol,
    register_closure_new_decl, register_direct_call_decl, register_field_access_decl,
    register_foreign_owner_decls, register_refcount_decls, register_unbox_decl,
    release_borrowed_call_temporary, release_inline_arc, release_native_record_result,
    requires_numeric_unboxing, resolve_builtin_call_kind, resolve_special_field_access_builtin,
    sanitize_llvm_global, sanitize_llvm_ident, standard_enum_ctor_tag, uses_native_launch_id,
    EmittedValue, LlvmBlock, LlvmBuilder, LlvmFunction, LlvmInstr, LlvmTerminator, MirExpr,
    MirExprId, MirExprKind, NativeRecordBoundaryPlan, StdApiId, INTRINSIC_CLOSURE_NEW,
    INTRINSIC_FIELD_ACCESS, INTRINSIC_FOREIGN_OWNER_PAYLOAD, INTRINSIC_INC_REF,
    INTRINSIC_PARSE_RESULT_RELEASE,
};
use std::collections::HashMap;

pub(in crate::codegen) fn emit(
    expr_id: MirExprId,
    ty: &str,
    std_api_id: Option<StdApiId>,
    target: &MirExprId,
    field: &str,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if let Some(value) = try_standard_constructor(target, field, expr_map, ssa) {
        return value;
    }
    if let Some(kind) = resolve_builtin_call_kind(expr_id, expr_map) {
        if let Some(value) = emit_builtin_call(kind, &[], expr_map, ssa) {
            return value;
        }
    }
    // A direct-native parser value such as `std.parse.token_any` is a
    // nullary ABI constructor even though the Reml surface exposes it
    // as a value (without `()`).  Do not lower the namespace spelling
    // as a runtime record field access.
    if let Some(value) = try_native_value(expr_id, ty, std_api_id, ssa) {
        return value;
    }
    if let Some(kind) = resolve_special_field_access_builtin(*target, field, expr_map) {
        if let Some(value) = emit_builtin_call(kind, &[], expr_map, ssa) {
            return value;
        }
    }
    if let Some(value) = emit_io_metadata_field_access(*target, field, expr_map, ssa) {
        return value;
    }
    if let Some(value) = emit_url_field_access(*target, field, ty, expr_map, ssa) {
        return value;
    }
    let target_value = emit_value_expr(*target, expr_map, ssa);
    if let Some(target_expr) = expr_map.get(target) {
        // Only the historical native ABI for `run` and `run_with_cst` returns a two-pointer aggregate by value.
        // ParseResult obtained through a public record carrier, such as `run_partial.result`,
        // is a pointer, so use the ordinary nominal record field path below.
        if ssa.is_parse_result(&target_expr.ty)
            && (target_value.ty == parse_result_llvm_type(ssa) || target_value.operand == "null")
        {
            return parse_result_field(
                field,
                target_value,
                matches!(target_expr.kind, MirExprKind::Call { .. }),
                ssa,
            );
        }
    }
    if let Some(value) = super::super::inline_aggregate::field(&target_value, field, ssa) {
        return value;
    }
    let mut target_value = target_value;
    if let Some((operand, field_ty)) = expr_map.get(target).and_then(|expression| {
        // 共有参照は値と同じ実体を指すため、参照先の配置から読む。
        let owner = expression.ty.trim();
        let owner = owner
            .strip_prefix('&')
            .filter(|target| !target.starts_with("write "))
            .map_or(owner, str::trim);
        super::super::c_structs::read_field(
            owner,
            field,
            &target_value.operand,
            &mut target_value.instrs,
            ssa,
        )
    }) {
        target_value.instrs.extend(release_borrowed_call_temporary(
            *target,
            &target_value.operand,
            expr_map,
            ssa,
        ));
        let value = EmittedValue {
            ty: field_ty,
            operand,
            instrs: target_value.instrs,
        };
        if let Some(aggregate) =
            super::super::inline_aggregate::from_type_token(ty, &ssa.type_mapping)
                .filter(|_| value.ty == ssa.pointer_type())
        {
            let owner = value.operand.clone();
            let mut value = aggregate.unbox_value(value, ssa);
            value.instrs.push(super::super::release_inline_arc(owner, ssa));
            return value;
        }
        return value;
    }
    let owns_record_projection = std_api_id.is_none()
        && expr_map
            .get(target)
            .is_some_and(|target| {
                ssa.is_user_record(&target.ty)
                    || target.ty == reml_contracts::float_math::complex::TYPE_NAME
            });
    let target_owner = target_value.operand.clone();
    let value = record_field(target, field, ty, target_value, expr_map, ssa);
    if owns_record_projection {
        super::projection::finish_aggregate_projection(
            value,
            ty,
            *target,
            &target_owner,
            expr_map,
            ssa,
        )
    } else {
        value
    }
}

fn try_standard_constructor(
    target: &MirExprId,
    field: &str,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if let Some(target_expr) = expr_map.get(target) {
        if let MirExprKind::Identifier { summary } = &target_expr.kind {
            if let Some(owner) = extract_local_name_from_summary(summary) {
                if let Some(tag) = standard_enum_ctor_tag(&owner, field) {
                    ssa.register_decl(format!(
                        "declare {} @reml_adt_new(i32, {})",
                        ssa.pointer_type(),
                        ssa.pointer_type()
                    ));
                    let result = ssa.new_tmp("standard_ctor");
                    return Some(EmittedValue {
                        ty: ssa.pointer_type(),
                        operand: result.clone(),
                        instrs: vec![
                            LlvmInstr::Comment(format!(
                                "standard enum ctor {owner}::{field} -> tag {tag}"
                            )),
                            LlvmInstr::Call {
                                result: Some(result),
                                ret_ty: ssa.pointer_type(),
                                callee: "@reml_adt_new".into(),
                                args: vec![
                                    ("i32".into(), tag.to_string()),
                                    (ssa.pointer_type(), "null".into()),
                                ],
                            },
                        ],
                    });
                }
            }
        }
    }
    None
}

pub(in crate::codegen) fn try_native_value(
    expr_id: MirExprId,
    ty: &str,
    std_api_id: Option<StdApiId>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if let Some(symbol) = std_api_id.and_then(builtin_api_routes::resolve_direct_symbol) {
        if let Some(arity) = native_function_arity(ty) {
            let signature =
                native_closure_signature(symbol, ssa).filter(|(params, _)| params.len() == arity);
            let Some((param_types, ret_ty)) = signature else {
                ssa.record_recovery_error(
                    "backend.lowering.native_function_value_abi_unsupported",
                    "verified explicit closure ABI",
                    symbol,
                    "native関数値のABIまたは所有権の接続が未対応",
                );
                return Some(EmittedValue {
                    ty: ssa.pointer_type(),
                    operand: "null".into(),
                    instrs: Vec::new(),
                });
            };
            return Some(native_factory(
                expr_id,
                symbol,
                ty,
                param_types,
                ret_ty,
                ssa,
            ));
        }
        return Some(direct_nullary_value(symbol, ty, ssa));
    }
    None
}

/// Lowers a direct-native standard value that is not a function, such as a resolved
/// `std.parse.token_any` identifier, to its nullary ABI constructor.
pub(in crate::codegen) fn try_native_nullary_value(
    ty: &str,
    std_api_id: Option<StdApiId>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if native_function_arity(ty).is_some() {
        return None;
    }
    let symbol = std_api_id.and_then(builtin_api_routes::resolve_direct_symbol)?;
    Some(direct_nullary_value(symbol, ty, ssa))
}

fn direct_nullary_value(symbol: &str, ty: &str, ssa: &mut LlvmBuilder) -> EmittedValue {
    let ret_ty = map_type_token_to_llvm(ty, ssa).unwrap_or_else(|| ssa.pointer_type());
    register_direct_call_decl(ssa, symbol, &ret_ty, &[]);
    let result = ssa.new_tmp("direct_value");
    EmittedValue {
        ty: ret_ty.clone(),
        operand: result.clone(),
        instrs: vec![LlvmInstr::Call {
            result: Some(result),
            ret_ty,
            callee: format!("@{}", sanitize_llvm_ident(symbol)),
            args: Vec::new(),
        }],
    }
}

fn parse_result_field(
    field: &str,
    target_value: EmittedValue,
    consumes_temporary: bool,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let result = ssa.new_tmp("field");
    let mut instrs = target_value.instrs;
    if field == "recovered" {
        return parse_recovered(target_value.operand, instrs, consumes_temporary, ssa);
    }
    if field == "span" {
        return parse_span(
            target_value.operand,
            result,
            instrs,
            consumes_temporary,
            ssa,
        );
    }
    if field != "value" {
        ssa.record_recovery_error(
            "backend.lowering.unsupported_parse_result_field",
            "value",
            field,
            "ParseResult field is unsupported; recovered with null",
        );
        instrs.push(LlvmInstr::Comment(format!(
            "parse_result field_access {} unsupported -> null",
            field
        )));
        return EmittedValue {
            ty: ssa.pointer_type(),
            operand: "null".into(),
            instrs,
        };
    }
    if target_value.operand == "null" {
        ssa.record_recovery_error(
            "backend.lowering.invalid_parse_result_target",
            &parse_result_llvm_type(ssa),
            "null",
            "ParseResult field target is null; recovered with null",
        );
        instrs.push(LlvmInstr::Comment(
            "parse_result field_access target is null -> null".into(),
        ));
        return EmittedValue {
            ty: ssa.pointer_type(),
            operand: "null".into(),
            instrs,
        };
    }
    instrs.push(LlvmInstr::ExtractValue {
        result: result.clone(),
        aggregate_ty: parse_result_llvm_type(ssa),
        aggregate: target_value.operand.clone(),
        index: 0,
    });
    if consumes_temporary {
        register_refcount_decls(ssa);
        instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: INTRINSIC_INC_REF.into(),
            args: vec![(ssa.pointer_type(), result.clone())],
        });
        instrs.extend(emit_parse_result_owner_call(
            &target_value.operand,
            INTRINSIC_PARSE_RESULT_RELEASE,
            ssa,
        ));
    }
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

fn record_field(
    target: &MirExprId,
    field: &str,
    ty: &str,
    target_value: EmittedValue,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let target_value = ensure_record_field_pointer(target_value, ssa);
    let result = ssa.new_tmp("field");
    let mut instrs = target_value.instrs;
    let mut target_operand = target_value.operand;
    if instrs.is_empty() && target_operand.starts_with('%') {
        let resolved = record_target_is_resolved(target, expr_map, ssa);
        if !resolved {
            ssa.record_recovery_error(
                "backend.lowering.invalid_field_access_target",
                &ssa.pointer_type(),
                "unresolved SSA operand",
                "record field target is unresolved; recovered with null",
            );
            instrs.push(LlvmInstr::Comment(format!(
                "field_access unresolved target {} -> null",
                target_operand
            )));
            target_operand = "null".into();
        }
    }
    let field_label = record_field_label(target, field, expr_map, ssa);
    if field_label.chars().all(|ch| ch.is_ascii_digit()) {
        return indexed_record_field(&field_label, target_operand, ty, instrs, ssa);
    }
    let (field_ptr, field_instrs) = emit_string_literal_ptr(&field_label, ssa);
    instrs.extend(field_instrs);
    instrs.push(LlvmInstr::Comment(format!(
        "field_access {}.{}",
        target_operand, field
    )));
    let mut args = vec![
        (ssa.pointer_type(), target_operand),
        (ssa.pointer_type(), field_ptr),
    ];
    // 型名から並びが分からないレコードは、値が持つ項目の名前で読む。ほかのレコードの並びから
    // 推測した位置は、値が名前を持たないときにだけ使う。
    let guessed = ssa
        .record_field_index("Record<unknown>", field)
        .filter(|_| !ssa.is_wasm_target());
    let callee = match guessed {
        Some(index) => {
            let (index, setup) = emit_string_literal_ptr(&index.to_string(), ssa);
            instrs.extend(setup);
            args.push((ssa.pointer_type(), index));
            let callee = "@reml_record_pattern_field";
            let pointer = ssa.pointer_type();
            ssa.register_decl(format!(
                "declare {pointer} {callee}({pointer}, {pointer}, {pointer})"
            ));
            callee
        }
        None => {
            register_field_access_decl(ssa);
            INTRINSIC_FIELD_ACCESS
        }
    };
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: callee.into(),
        args,
    });
    let result_ty = ssa.pointer_type();
    let result_operand = unwrap_parser_field(result, ty, &mut instrs, ssa);
    if let Some(expected_ty) = map_type_token_to_llvm(ty, ssa) {
        let field_value = EmittedValue {
            ty: result_ty,
            operand: result_operand,
            instrs,
        };
        return coerce_emitted_value_to_llvm_type(
            field_value,
            &expected_ty,
            Some(ty),
            ssa,
            "field access",
        );
    }
    EmittedValue {
        ty: result_ty,
        operand: result_operand,
        instrs,
    }
}

struct FactoryArguments {
    instrs: Vec<LlvmInstr>,
    call_args: Vec<(String, String)>,
    temporary_args: Vec<String>,
}
fn prepare_factory_arguments(
    symbol: &str,
    param_types: &[String],
    logical_types: &[String],
    boundary_plan: &Option<NativeRecordBoundaryPlan>,
    propagate: bool,
    wrapper: &mut LlvmBuilder,
) -> FactoryArguments {
    let mut instrs = Vec::new();
    let mut call_args = Vec::new();
    let mut temporary_args = Vec::new();
    for (index, arg_ty) in param_types.iter().enumerate() {
        let address = wrapper.new_tmp("native_arg_address");
        instrs.push(LlvmInstr::Raw(format!(
            "{address} = getelementptr inbounds ptr, ptr %argv, i64 {index}"
        )));
        let value = wrapper.new_tmp("native_arg");
        instrs.push(LlvmInstr::Load {
            result: value.clone(),
            ty: wrapper.pointer_type(),
            ptr: address,
        });
        let log_argument = super::observe::converts_argument(symbol, index);
        let converted_log_argument = if log_argument {
            logical_types.get(index).and_then(|ty| {
                super::observe::convert_argument(symbol, ty, &value, &mut instrs, wrapper)
            })
        } else {
            None
        };
        let callback_context = native_callback_context_record(symbol, index);
        let callback_error = native_result_callback_error(symbol, index);
        let operand = if let Some(converted) = converted_log_argument {
            temporary_args.push(converted.clone());
            converted
        } else if let Some(plan) = boundary_plan
            .as_ref()
            .and_then(|plan| plan.parameters.get(index))
            .and_then(Option::as_ref)
        {
            let converted = plan.emit(&value, true, wrapper);
            instrs.extend(converted.instrs);
            temporary_args.push(converted.operand.clone());
            converted.operand
        } else if native_service_handler_index(symbol) == Some(index) {
            let converted = emit_native_service_handler(&value, wrapper);
            instrs.extend(converted.instrs);
            converted.operand
        } else if callback_context.is_some() || callback_error.is_some() {
            let converted = emit_native_callback_layout(
                &value,
                callback_context,
                callback_error,
                propagate || callback_error == Some("TestFailure"),
                wrapper,
            );
            instrs.extend(converted.instrs);
            temporary_args.push(converted.operand.clone());
            converted.operand
        } else if let Some(tag) = emit_enum_tag_argument(symbol, index, &value, wrapper) {
            instrs.extend(tag.instrs);
            tag.operand
        } else if requires_numeric_unboxing(arg_ty, logical_types.get(index).map(String::as_str)) {
            let boxed = EmittedValue {
                ty: wrapper.pointer_type(),
                operand: value,
                instrs: Vec::new(),
            };
            let unboxed = coerce_numeric_scalar(boxed, arg_ty, false, wrapper, "native argument");
            instrs.extend(unboxed.instrs);
            unboxed.operand
        } else if arg_ty != &wrapper.pointer_type() {
            let source_ty = logical_types.get(index).map(String::as_str);
            let unbox = intrinsic_unbox_for_type(arg_ty, source_ty, wrapper)
                .expect("explicit closure scalar ABI");
            register_unbox_decl(wrapper, unbox, arg_ty);
            let result = wrapper.new_tmp("native_unbox");
            instrs.push(LlvmInstr::Call {
                result: Some(result.clone()),
                ret_ty: arg_ty.clone(),
                callee: unbox.into(),
                args: vec![(wrapper.pointer_type(), value)],
            });
            result
        } else {
            value
        };
        if index == 0 && platform_resource_consumes_first_argument(symbol) {
            // クロージャの引数は借用されているため、移転ABIには新しい参照を一つ渡す。
            register_refcount_decls(wrapper);
            instrs.push(LlvmInstr::Call {
                result: None,
                ret_ty: "void".into(),
                callee: INTRINSIC_INC_REF.into(),
                args: vec![(arg_ty.clone(), operand.clone())],
            });
        }
        call_args.push((arg_ty.clone(), operand));
    }
    FactoryArguments {
        instrs,
        call_args,
        temporary_args,
    }
}

fn convert_factory_result(
    symbol: &str,
    ret_ty: String,
    result: String,
    boundary_plan: &Option<NativeRecordBoundaryPlan>,
    instrs: &mut Vec<LlvmInstr>,
    wrapper: &mut LlvmBuilder,
) -> EmittedValue {
    let result_plan = boundary_plan.as_ref().and_then(|plan| plan.result.as_ref());
    if let Some(plan) = result_plan.filter(|_| symbol != "reml_std_io_log_io") {
        let converted = plan.emit(&result, false, wrapper);
        instrs.extend(converted.instrs);
        instrs.push(release_native_record_result(symbol, result, wrapper));
        EmittedValue {
            ty: wrapper.pointer_type(),
            operand: converted.operand,
            instrs: Vec::new(),
        }
    } else if native_io_error_result(symbol) {
        let converted = emit_native_io_result_conversion(&result, symbol, false, wrapper);
        instrs.extend(converted.instrs);
        instrs.push(release_inline_arc(result, wrapper));
        EmittedValue {
            ty: ret_ty,
            operand: converted.operand,
            instrs: Vec::new(),
        }
    } else if native_io_diagnostic_result(symbol) {
        let converted = emit_io_diagnostic_result_conversion(&result, false, wrapper);
        instrs.extend(converted.instrs);
        instrs.push(release_inline_arc(result, wrapper));
        EmittedValue {
            ty: ret_ty,
            operand: converted.operand,
            instrs: Vec::new(),
        }
    } else {
        EmittedValue {
            ty: ret_ty,
            operand: result,
            instrs: Vec::new(),
        }
    }
}

fn install_native_factory(
    wrapper_name: String,
    wrapper: &LlvmBuilder,
    blocks: Vec<LlvmBlock>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    ssa.push_inline_lambda_function(LlvmFunction {
        name: wrapper_name.clone(),
        params: vec![
            format!("{} %env", wrapper.pointer_type()),
            "i64 %argc".into(),
            format!("{} %argv", wrapper.pointer_type()),
        ],
        ret: wrapper.pointer_type(),
        attributes: Vec::new(),
        blocks,
    });
    emit_native_callable_closure(sanitize_llvm_global(&wrapper_name), ssa)
}

fn emit_native_callable_closure(code: String, ssa: &mut LlvmBuilder) -> EmittedValue {
    register_closure_new_decl(ssa);
    let closure = ssa.new_tmp("native_factory_closure");
    ssa.owned_closure_temporaries.insert(closure.clone());
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: closure.clone(),
        instrs: vec![LlvmInstr::Call {
            result: Some(closure),
            ret_ty: ssa.pointer_type(),
            callee: INTRINSIC_CLOSURE_NEW.into(),
            args: vec![
                (ssa.pointer_type(), "null".into()),
                (ssa.pointer_type(), code),
            ],
        }],
    }
}

fn native_factory(
    expr_id: MirExprId,
    symbol: &str,
    ty: &str,
    mut param_types: Vec<String>,
    ret_ty: String,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if !ssa.is_wasm_target() {
        let entry = match symbol {
            "reml_std_platform_system_env_remove_env" => Some("@reml_platform_env_remove_callable"),
            "reml_std_platform_system_env_set_env_v1" => Some("@reml_platform_env_set_callable"),
            _ => None,
        };
        if let Some(entry) = entry {
            let ptr = ssa.pointer_type();
            ssa.register_decl(format!("declare {ptr} {entry}({ptr}, i64, {ptr})"));
            return emit_native_callable_closure(entry.into(), ssa);
        }
    }
    let wrapper_name = sanitize_llvm_ident(&format!(
        "__reml_native_factory_{}_{}",
        ssa.current_function_name(),
        expr_id
    ));
    let shared = ssa.shared_context();
    let mut wrapper = LlvmBuilder::new(&shared, &wrapper_name);
    if super::call::uses_wasm_log_host_unavailable(symbol, &wrapper) {
        let value = super::call::emit_wasm_log_host_unavailable(Vec::new(), &mut wrapper);
        let blocks = vec![LlvmBlock {
            label: "entry".into(),
            instrs: value.instrs,
            terminator: LlvmTerminator::Ret(Some(format!("{} {}", value.ty, value.operand))),
        }];
        return install_native_factory(wrapper_name, &wrapper, blocks, ssa);
    }
    let wasm_observe = super::call::wasm_log_builder_symbol(symbol, &wrapper);
    let boundary_plan = if wasm_observe.is_some() {
        let str_ty = wrapper.string_type();
        for ty in param_types.iter_mut().filter(|ty| **ty == str_ty) {
            *ty = wrapper.pointer_type();
        }
        None
    } else {
        native_record_boundary_plan(symbol)
    };
    let propagating = if ssa.panic_propagation {
        propagating_io_symbol(symbol)
    } else {
        None
    };
    let invalid_result_message =
        panic_flow::null_result_failure_message(symbol).filter(|_| ssa.panic_propagation);
    let (logical_types, logical_result) =
        super::super::instantiated_function_type(ty).unwrap_or_default();
    let FactoryArguments {
        mut instrs,
        mut call_args,
        mut temporary_args,
    } = prepare_factory_arguments(
        symbol,
        &param_types,
        &logical_types,
        &boundary_plan,
        propagating.is_some()
            || ssa.panic_propagation && panic_flow::resource_callback_can_panic(symbol),
        &mut wrapper,
    );
    if is_profile_platform_generic_symbol(symbol) {
        let descriptor = emit_profile_platform_descriptor_bundle(&mut wrapper);
        instrs.extend(descriptor.instrs);
        call_args.push((descriptor.ty, descriptor.operand));
    } else if is_profile_net_generic_symbol(symbol) {
        let descriptor = emit_profile_net_descriptor_bundle(&mut wrapper);
        instrs.extend(descriptor.instrs);
        call_args.push((descriptor.ty, descriptor.operand));
    } else if is_official_parse_generic_symbol(symbol) {
        let descriptor = emit_official_parse_descriptor_bundle(&mut wrapper);
        instrs.extend(descriptor.instrs);
        call_args.push((descriptor.ty, descriptor.operand));
    } else if symbol.starts_with("reml_std_interop_resource_") {
        let (params, result) = instantiated_function_type(ty).unwrap_or_default();
        let bundle = emit_interop_resource_layout_bundle(
            symbol,
            params.first().map(String::as_str),
            result,
            &mut wrapper,
        );
        instrs.extend(bundle.instrs);
        if bundle.operand != "null" {
            temporary_args.push(bundle.operand.clone());
        }
        call_args.push((bundle.ty, bundle.operand));
    } else if uses_native_launch_id(symbol) {
        append_native_launch_id(&mut instrs, &mut call_args, &mut wrapper);
    }
    let previous = (propagating.is_some()
        || invalid_result_message.is_some()
        || ssa.panic_propagation && panic_flow::resource_callback_can_panic(symbol))
    .then(|| panic_flow::generation(&mut wrapper, &mut instrs));
    let target = wasm_observe
        .or(propagating)
        .unwrap_or_else(|| native_source_callback_symbol(symbol));
    register_direct_call_decl(&mut wrapper, target, &ret_ty, &call_args);
    let result = wrapper.new_tmp("native_factory");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ret_ty.clone(),
        callee: sanitize_llvm_global(target),
        args: call_args,
    });
    if let Some(message) = invalid_result_message {
        panic_flow::raise_on_null_result(&result, message, &mut instrs, &mut wrapper);
    }
    for temporary in temporary_args {
        instrs.push(release_inline_arc(temporary, &mut wrapper));
    }
    let mut blocks = Vec::new();
    let label =
        panic_flow::check_boxed_callback(previous, &result, &mut wrapper, &mut instrs, &mut blocks);
    let value = convert_factory_result(
        symbol,
        ret_ty,
        result,
        &boundary_plan,
        &mut instrs,
        &mut wrapper,
    );
    let boxed = box_unless_pointer(value, Some(logical_result), &mut wrapper);
    instrs.extend(boxed.instrs);
    blocks.push(LlvmBlock {
        label: label.into(),
        instrs,
        terminator: LlvmTerminator::Ret(Some(format!("{} {}", boxed.ty, boxed.operand))),
    });
    install_native_factory(wrapper_name, &wrapper, blocks, ssa)
}

fn parse_recovered(
    operand: String,
    mut instrs: Vec<LlvmInstr>,
    consumes_temporary: bool,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if operand == "null" {
        ssa.record_recovery_error(
            "backend.lowering.invalid_parse_result_target",
            &parse_result_llvm_type(ssa),
            "null",
            "ParseResult field target is null; recovered with false",
        );
        instrs.push(LlvmInstr::Comment(
            "parse_result recovered target is null -> false".into(),
        ));
        return EmittedValue {
            ty: ssa.bool_type(),
            operand: "false".into(),
            instrs,
        };
    }
    let aggregate_ty = parse_result_llvm_type(ssa);
    let bool_ty = ssa.bool_type();
    let recovered = ssa.new_tmp("parse_recovered");
    if ssa.is_wasm_target() {
        let [has_value, has_diagnostics] = [0, 1].map(|index| {
            let field = ssa.new_tmp("parse_result_field");
            instrs.push(LlvmInstr::ExtractValue {
                result: field.clone(),
                aggregate_ty: aggregate_ty.clone(),
                aggregate: operand.clone(),
                index,
            });
            let present = ssa.new_tmp("parse_result_present");
            instrs.push(LlvmInstr::Icmp {
                result: present.clone(),
                pred: "ne".into(),
                ty: ssa.pointer_type(),
                lhs: field,
                rhs: "null".into(),
            });
            present
        });
        instrs.push(LlvmInstr::And {
            result: recovered.clone(),
            lhs: has_value,
            rhs: has_diagnostics,
        });
    } else {
        let callee = "@reml_private_parse_result_recovered_v1";
        ssa.register_decl(format!("declare {bool_ty} {callee}({aggregate_ty})"));
        instrs.push(LlvmInstr::Call {
            result: Some(recovered.clone()),
            ret_ty: bool_ty.clone(),
            callee: callee.into(),
            args: vec![(aggregate_ty, operand.clone())],
        });
    }
    if consumes_temporary {
        instrs.extend(emit_parse_result_owner_call(
            &operand,
            INTRINSIC_PARSE_RESULT_RELEASE,
            ssa,
        ));
    }
    EmittedValue {
        ty: bool_ty,
        operand: recovered,
        instrs,
    }
}

fn parse_span(
    operand: String,
    result: String,
    mut instrs: Vec<LlvmInstr>,
    consumes_temporary: bool,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let aggregate_ty = parse_result_llvm_type(ssa);
    ssa.register_decl(format!(
        "declare {} @reml_std_parse_result_span({aggregate_ty})",
        ssa.pointer_type()
    ));
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: "@reml_std_parse_result_span".into(),
        args: vec![(aggregate_ty, operand.clone())],
    });
    if consumes_temporary {
        register_refcount_decls(ssa);
        instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: INTRINSIC_INC_REF.into(),
            args: vec![(ssa.pointer_type(), result.clone())],
        });
        instrs.extend(emit_parse_result_owner_call(
            &operand,
            INTRINSIC_PARSE_RESULT_RELEASE,
            ssa,
        ));
    }
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

fn record_field_label(
    target: &MirExprId,
    field: &str,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> String {
    expr_map
        .get(target)
        .and_then(|target_expr| {
            // MediaFormatは利用者のレコードと提供元の返すレコードで物理順が異なる。
            // どちらにも登録済みのフィールド名で参照する。
            if super::super::needs_named_field_lookup(&target_expr.ty) {
                return None;
            }
            if target_expr.ty == "RunConfigBuilder" {
                return match field {
                    "finish" => Some("0".to_string()),
                    "with_extension" => Some("1".to_string()),
                    _ => None,
                };
            }
            if field == "finish" {
                if let MirExprKind::Call { callee, .. } = &target_expr.kind {
                    if let Some(callee_expr) = expr_map.get(callee) {
                        if let MirExprKind::FieldAccess { target, field } = &callee_expr.kind {
                            if field == "with_extension" {
                                if let Some(inner) = expr_map.get(target) {
                                    if inner.ty == "RunConfigBuilder" {
                                        return Some("0".to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // 構造型に展開した型があれば、同じ名前の標準のレコードと取り違えない。
            let structural =
                target_expr.ty.starts_with("&{") || target_expr.ty.starts_with("&write {");
            infer_expr_source_type(*target, expr_map, ssa)
                .as_deref()
                .filter(|_| !structural)
                .and_then(|source_ty| ssa.record_field_index(source_ty, field))
                .or_else(|| ssa.record_field_index(&target_expr.ty, field))
                .map(|index| index.to_string())
        })
        .unwrap_or_else(|| field.to_owned())
}

fn indexed_record_field(
    field_label: &str,
    target_operand: String,
    ty: &str,
    mut instrs: Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if target_operand == "null" {
        ssa.record_recovery_error(
            "backend.lowering.invalid_field_access_target",
            &ssa.pointer_type(),
            "null",
            "record field target is null; recovered with null",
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
    let index = field_label.parse::<i64>().unwrap_or(0);
    let record_ty = format!(
        "{{ {}, {} }}",
        ssa.target_sized_integer_type(),
        ssa.pointer_type()
    );
    instrs.push(LlvmInstr::Comment(format!(
        "record_field_access {}[{}]",
        target_operand, index
    )));
    let values_ptr_ptr = ssa.new_tmp("record_values_ptr");
    instrs.push(LlvmInstr::Raw(format!(
        "{values_ptr_ptr} = getelementptr inbounds {record_ty}, ptr {target_operand}, i32 0, i32 1"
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
    let result = unwrap_parser_field(result, ty, &mut instrs, ssa);
    let field_value = EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    };
    let expected_ty = map_type_token_to_llvm(ty, ssa).unwrap_or_else(|| ssa.pointer_type());
    coerce_emitted_value_to_llvm_type(field_value, &expected_ty, Some(ty), ssa, "record field")
}

fn unwrap_parser_field(
    field: String,
    ty: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    if !ssa.is_parse_parser(ty) {
        return field;
    }
    register_foreign_owner_decls(ssa);
    let parser = ssa.new_tmp("record_parser");
    instrs.push(LlvmInstr::Call {
        result: Some(parser.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_FOREIGN_OWNER_PAYLOAD.into(),
        args: vec![(ssa.pointer_type(), field)],
    });
    parser
}

fn record_target_is_resolved(
    target: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> bool {
    // For projections that check for a panic, evaluate the operand in the preceding block.
    if ssa.evaluated_operands.contains_key(target) {
        return true;
    }
    let Some(MirExprKind::Identifier { summary }) = expr_map.get(target).map(|expr| &expr.kind)
    else {
        return false;
    };
    summary.trim().starts_with('#')
        || extract_local_name_from_summary(summary).is_some_and(|name| {
            ssa.resolve_param(&name).is_some() || ssa.resolve_local(&name).is_some()
        })
}
