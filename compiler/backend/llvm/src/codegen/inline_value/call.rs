//! Resolves inline calls and constructors and handles profile ABI and closure ownership.
use crate::codegen::{
    append_native_launch_id, builtin_api_routes, emit_array_element_expr, emit_call_args_ptr,
    emit_inline_builtin_call, emit_inline_map_namespace_call, emit_native_option_some,
    emit_official_parse_descriptor_bundle, emit_profile_net_descriptor_bundle,
    emit_profile_platform_descriptor_bundle, emit_raw_string_owner_call,
    emit_tuple_value_from_args, ensure_call_arg_pointer, ensure_string_value,
    ensure_tuple_element_pointer, extract_inline_ident_name, function_wrapper_symbol,
    inline_creates_arc_value, is_official_parse_generic_symbol, is_profile_net_generic_symbol,
    is_profile_platform_generic_symbol, is_runtime_closure_provider, native_closure_signature,
    register_call_decl, register_closure_new_decl, register_direct_call_decl,
    register_refcount_decls, release_inline_arc, resolve_inline_identifier_operand,
    resolve_inline_map_method_kind, resolve_inline_parse_method_kind, sanitize_llvm_global,
    sanitize_llvm_ident, unwrap_inline_node, uses_native_launch_id, EmittedValue, LlvmBuilder,
    LlvmInstr, StdApiId, INTRINSIC_CALL, INTRINSIC_CLOSURE_NEW, INTRINSIC_INC_REF,
};

pub(in crate::codegen) fn emit(node: &serde_json::Value, ssa: &mut LlvmBuilder) -> EmittedValue {
    let callee = node.get("callee");
    let args = node.get("args").and_then(serde_json::Value::as_array);
    let args_len = args.map(Vec::len).unwrap_or(0);
    if let Some(callee) = callee {
        if let Some(value) = namespace_call(callee, args, args_len, ssa) {
            return value;
        }
        if let Some(name) = extract_inline_ident_name(callee) {
            return named_call(name, args, args_len, ssa);
        }
        let (operand, instrs) = dynamic_callee(callee, ssa);
        return closure_call(operand, instrs, args, args_len, ssa);
    }
    ssa.record_recovery_error(
        "backend.lowering.malformed_inline_call",
        "inline call callee",
        "missing",
        "inline call callee is missing; recovered with null",
    );
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: "null".into(),
        instrs: vec![LlvmInstr::Comment(
            "call element unsupported -> null".into(),
        )],
    }
}

fn namespace_call(
    callee: &serde_json::Value,
    args: Option<&Vec<serde_json::Value>>,
    args_len: usize,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let callee_node = unwrap_inline_node(callee);
    if callee_node.get("kind").and_then(|value| value.as_str()) == Some("field_access") {
        let field = callee_node
            .get("field")
            .and_then(|value| value.as_str())
            .or_else(|| {
                callee_node
                    .get("field")
                    .and_then(|value| value.get("name"))
                    .and_then(|value| value.as_str())
            });
        let target = callee_node.get("target");
        if let (Some(field), Some(target)) = (field, target) {
            if let Some(value) = namespace_api(target, field, args, ssa) {
                return Some(value);
            }
            if let Some(value) = map_method(target, field, args, args_len, ssa) {
                return Some(value);
            }
            if let Some(value) = parse_method(target, field, args, args_len, ssa) {
                return Some(value);
            }
        }
    }

    None
}

fn named_call(
    name: &str,
    args: Option<&Vec<serde_json::Value>>,
    args_len: usize,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if name == "Some" {
        return some_constructor(args, ssa);
    }
    if let Some(value) = named_builtin(name, args, ssa) {
        return value;
    }
    if matches!(name, "Ok" | "Err") {
        return result_constructor(name, args, ssa);
    }
    if ssa.is_user_ctor(name) {
        return user_constructor(name, args, ssa);
    }
    if let Some(symbol) = profile_symbol(name) {
        return profile_call(symbol, args, ssa);
    }
    let (operand, instrs) = named_callee(name, ssa);
    closure_call(operand, instrs, args, args_len, ssa)
}

fn named_builtin(
    name: &str,
    args: Option<&Vec<serde_json::Value>>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if let Some(arguments) = args {
        if let Some(kind) = builtin_api_routes::resolve(StdApiId::from_canonical_path(name)) {
            if let Some(value) = emit_inline_builtin_call(kind, arguments, ssa) {
                return Some(value);
            }
        }
    }
    None
}

fn some_constructor(args: Option<&Vec<serde_json::Value>>, ssa: &mut LlvmBuilder) -> EmittedValue {
    if let Some(args) = args {
        if let Some(arg) = args.first() {
            let mut value = emit_array_element_expr(arg, ssa);
            if !inline_creates_arc_value(arg, ssa) {
                if value.ty == ssa.pointer_type() {
                    register_refcount_decls(ssa);
                    value.instrs.push(LlvmInstr::Call {
                        result: None,
                        ret_ty: "void".into(),
                        callee: INTRINSIC_INC_REF.into(),
                        args: vec![(ssa.pointer_type(), value.operand.clone())],
                    });
                } else if value.ty == ssa.string_type() {
                    value
                        .instrs
                        .extend(emit_raw_string_owner_call(&value.operand, true, ssa));
                }
            }
            if value.ty == ssa.string_type()
                && extract_inline_ident_name(arg).is_some_and(|name| {
                    ssa.resolve_local(name).is_some() || ssa.resolve_param(name).is_some()
                })
                && inline_creates_arc_value(arg, ssa)
            {
                value
                    .instrs
                    .extend(emit_raw_string_owner_call(&value.operand, true, ssa));
            }
            let boxed = ensure_call_arg_pointer(value, ssa);
            return emit_native_option_some(boxed, ssa);
        }
    }
    ssa.record_recovery_error(
        "backend.lowering.malformed_inline_call",
        "Some payload",
        "missing",
        "Some constructor argument is missing; recovered with null",
    );
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: "null".into(),
        instrs: vec![LlvmInstr::Comment(
            "inline call Some missing arg -> null".into(),
        )],
    }
}

fn result_payload(
    name: &str,
    args: Option<&Vec<serde_json::Value>>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    match args.map(|items| items.len()).unwrap_or(0) {
        0 => {
            ssa.record_recovery_error(
                "backend.lowering.missing_constructor_payload",
                &format!("{name} payload"),
                "missing",
                "Result constructor payload is missing; recovered with null",
            );
            EmittedValue {
                ty: ssa.pointer_type(),
                operand: "null".into(),
                instrs: vec![LlvmInstr::Comment(format!("ctor {name} payload -> null"))],
            }
        }
        1 => {
            let value = emit_array_element_expr(&args.unwrap()[0], ssa);
            ensure_tuple_element_pointer(value, ssa)
        }
        _ => {
            let mut values = Vec::new();
            if let Some(args) = args {
                for arg in args {
                    values.push(emit_array_element_expr(arg, ssa));
                }
            }
            emit_tuple_value_from_args(values, ssa)
        }
    }
}

fn result_constructor(
    name: &str,
    args: Option<&Vec<serde_json::Value>>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let payload = result_payload(name, args, ssa);
    let mut instrs = payload.instrs;
    let result = ssa.new_tmp("result_ctor");
    let tag = if name == "Err" { 1 } else { 0 };
    ssa.register_decl(format!(
        "declare {} @reml_adt_new(i32, {})",
        ssa.pointer_type(),
        ssa.pointer_type()
    ));
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: "@reml_adt_new".into(),
        args: vec![
            ("i32".into(), tag.to_string()),
            (ssa.pointer_type(), payload.operand.clone()),
        ],
    });
    if args.is_some_and(|items| {
        items.len() > 1
            || items
                .first()
                .is_some_and(|arg| inline_creates_arc_value(arg, ssa))
    }) {
        instrs.push(release_inline_arc(payload.operand, ssa));
    }
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

fn user_payload(
    name: &str,
    args: Option<&Vec<serde_json::Value>>,
    ssa: &mut LlvmBuilder,
) -> (EmittedValue, bool) {
    let mut release_payload = false;
    let payload = match args.map(|items| items.len()).unwrap_or(0) {
        0 => EmittedValue {
            ty: ssa.pointer_type(),
            operand: "null".into(),
            instrs: vec![LlvmInstr::Comment(format!("ctor {name} payload -> null"))],
        },
        1 => {
            let value = emit_array_element_expr(&args.unwrap()[0], ssa);
            release_payload = inline_creates_arc_value(&args.unwrap()[0], ssa);
            ensure_tuple_element_pointer(value, ssa)
        }
        _ => {
            let mut values = Vec::new();
            if let Some(args) = args {
                for arg in args {
                    values.push(emit_array_element_expr(arg, ssa));
                }
            }
            release_payload = true;
            emit_tuple_value_from_args(values, ssa)
        }
    };

    (payload, release_payload)
}

fn user_constructor(
    name: &str,
    args: Option<&Vec<serde_json::Value>>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let (payload, release_payload) = user_payload(name, args, ssa);
    let mut instrs = payload.instrs;
    let result = ssa.new_tmp("ctor_call");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: format!("@{}", sanitize_llvm_ident(name)),
        args: vec![(ssa.pointer_type(), payload.operand.clone())],
    });
    if release_payload {
        // Release caller-created temporary box and tuple owners after the constructor retains them.
        // Keep the caller's owner when passing a borrowed pointer.
        ssa.register_decl(format!("declare void @dec_ref({})", ssa.pointer_type()));
        instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: "@dec_ref".into(),
            args: vec![(ssa.pointer_type(), payload.operand)],
        });
    }
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

fn profile_symbol(name: &str) -> Option<&'static str> {
    reml_contracts::stdlib::v3::profile_host_direct_symbol(name)
        .or_else(|| reml_contracts::stdlib::v3::profile_gpu_gui_direct_symbol(name))
        .or_else(|| reml_contracts::stdlib::v3::profile_platform_direct_symbol(name))
        .or_else(|| reml_contracts::stdlib::v3::profile_net_direct_symbol(name))
        .or_else(|| reml_contracts::stdlib::v3::profile_service_direct_symbol(name))
        .or_else(|| reml_contracts::stdlib::v3::profile_system_direct_symbol(name))
        .or_else(|| reml_contracts::stdlib::v3::profile_web_direct_symbol(name))
}

fn profile_arguments(
    symbol: &str,
    arguments: &[serde_json::Value],
    parameter_types: &[String],
    ssa: &mut LlvmBuilder,
) -> (Vec<LlvmInstr>, Vec<(String, String)>) {
    let mut instrs = Vec::new();
    let mut call_args = Vec::new();
    for (argument, expected_type) in arguments.iter().zip(parameter_types) {
        let value = emit_array_element_expr(argument, ssa);
        let value = if expected_type == &ssa.string_type() {
            ensure_string_value(value, ssa, "profile host capability id")
        } else {
            ensure_call_arg_pointer(value, ssa)
        };
        instrs.extend(value.instrs);
        call_args.push((expected_type.clone(), value.operand));
    }
    if is_profile_platform_generic_symbol(symbol) {
        let descriptor = emit_profile_platform_descriptor_bundle(ssa);
        instrs.extend(descriptor.instrs);
        call_args.push((descriptor.ty, descriptor.operand));
    } else if is_profile_net_generic_symbol(symbol) {
        let descriptor = emit_profile_net_descriptor_bundle(ssa);
        instrs.extend(descriptor.instrs);
        call_args.push((descriptor.ty, descriptor.operand));
    } else if is_official_parse_generic_symbol(symbol) {
        let descriptor = emit_official_parse_descriptor_bundle(ssa);
        instrs.extend(descriptor.instrs);
        call_args.push((descriptor.ty, descriptor.operand));
    } else if uses_native_launch_id(symbol) {
        append_native_launch_id(&mut instrs, &mut call_args, ssa);
    }

    (instrs, call_args)
}

fn profile_call(
    symbol: &str,
    args: Option<&Vec<serde_json::Value>>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let Some((parameter_types, result_type)) = native_closure_signature(symbol, ssa) else {
        ssa.record_recovery_error(
            "backend.lowering.native_function_value_abi_unsupported",
            "profile host explicit ABI",
            symbol,
            "profile host inline callのABI接続がありません",
        );
        return EmittedValue {
            ty: ssa.pointer_type(),
            operand: "null".into(),
            instrs: Vec::new(),
        };
    };
    let arguments = args.map_or(&[][..], Vec::as_slice);
    if arguments.len() != parameter_types.len() {
        ssa.record_recovery_error(
            "backend.lowering.native_function_arity_mismatch",
            &parameter_types.len().to_string(),
            &arguments.len().to_string(),
            "profile host inline callの引数数がABIと一致しません",
        );
        return EmittedValue {
            ty: ssa.pointer_type(),
            operand: "null".into(),
            instrs: Vec::new(),
        };
    }
    let (mut instrs, call_args) = profile_arguments(symbol, arguments, &parameter_types, ssa);
    register_direct_call_decl(ssa, symbol, &result_type, &call_args);
    let result = ssa.new_tmp("runtime_profile_call");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: result_type.clone(),
        callee: sanitize_llvm_global(symbol),
        args: call_args,
    });
    EmittedValue {
        ty: result_type,
        operand: result,
        instrs,
    }
}

fn named_callee(name: &str, ssa: &mut LlvmBuilder) -> (String, Vec<LlvmInstr>) {
    let mut instrs = Vec::new();
    let (operand, operand_instrs) = resolve_inline_identifier_operand(name, ssa);
    instrs.extend(operand_instrs);
    let callee_operand = if let Some(operand) = operand {
        operand
    } else {
        register_closure_new_decl(ssa);
        let result = ssa.new_tmp("closure");
        let symbol = function_wrapper_symbol(name);
        if is_runtime_closure_provider(name) {
            ssa.register_decl(format!(
                "declare {} {}({}, i64, {})",
                ssa.pointer_type(),
                symbol,
                ssa.pointer_type(),
                ssa.pointer_type()
            ));
        }
        instrs.push(LlvmInstr::Comment(format!("inline call {name} -> closure")));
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
        result
    };

    (callee_operand, instrs)
}

fn dynamic_callee(callee: &serde_json::Value, ssa: &mut LlvmBuilder) -> (String, Vec<LlvmInstr>) {
    let mut instrs = Vec::new();
    let callee_value = emit_array_element_expr(callee, ssa);
    let callee_value = ensure_call_arg_pointer(callee_value, ssa);
    instrs.extend(callee_value.instrs);
    let callee_operand = callee_value.operand;

    (callee_operand, instrs)
}

fn closure_arguments(
    args: Option<&Vec<serde_json::Value>>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> (Vec<EmittedValue>, Vec<String>) {
    let mut arg_values = Vec::new();
    let mut temporary_args = Vec::new();
    if let Some(args) = args {
        for arg in args {
            let value = emit_array_element_expr(arg, ssa);
            let owns_box = value.ty != ssa.pointer_type() || inline_creates_arc_value(arg, ssa);
            let value = ensure_call_arg_pointer(value, ssa);
            if owns_box {
                temporary_args.push(value.operand.clone());
            }
            let EmittedValue {
                ty,
                operand,
                instrs: arg_instrs,
            } = value;
            instrs.extend(arg_instrs);
            arg_values.push(EmittedValue {
                ty,
                operand,
                instrs: Vec::new(),
            });
        }
    }

    (arg_values, temporary_args)
}

fn closure_call(
    callee_operand: String,
    mut instrs: Vec<LlvmInstr>,
    args: Option<&Vec<serde_json::Value>>,
    args_len: usize,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let (arg_values, temporary_args) = closure_arguments(args, &mut instrs, ssa);
    let (args_ptr, args_instrs) = emit_call_args_ptr(arg_values, ssa);
    instrs.extend(args_instrs);
    let result = ssa.new_tmp("call");
    register_call_decl(ssa);
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: INTRINSIC_CALL.into(),
        args: vec![
            (ssa.pointer_type(), callee_operand.clone()),
            ("i64".into(), args_len.to_string()),
            (ssa.pointer_type(), args_ptr),
        ],
    });
    for owner in temporary_args {
        instrs.push(release_inline_arc(owner, ssa));
    }
    instrs.extend(ssa.release_discarded_owned_value(&callee_operand, None));
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

fn namespace_api(
    target: &serde_json::Value,
    field: &str,
    args: Option<&Vec<serde_json::Value>>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if let Some(owner) = extract_inline_ident_name(target) {
        if let Some(value) = emit_inline_map_namespace_call(
            owner,
            field,
            args.map(Vec::as_slice).unwrap_or(&[]),
            ssa,
        ) {
            return Some(value);
        }
    }
    if extract_inline_ident_name(target)
        .map(|name| name == "Parse" || name == "std.parse")
        .unwrap_or(false)
    {
        let canonical = format!("std.parse.{field}");
        let id = StdApiId::from_canonical_path(&canonical);
        if let Some(kind) = builtin_api_routes::resolve(id) {
            if let Some(value) =
                emit_inline_builtin_call(kind, args.map(Vec::as_slice).unwrap_or(&[]), ssa)
            {
                return Some(value);
            }
        }
    }
    None
}

fn map_method(
    target: &serde_json::Value,
    field: &str,
    args: Option<&Vec<serde_json::Value>>,
    args_len: usize,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if let Some(kind) = resolve_inline_map_method_kind(field) {
        let mut method_args = Vec::with_capacity(1 + args_len);
        method_args.push(target.clone());
        if let Some(args) = args {
            method_args.extend(args.iter().cloned());
        }
        if let Some(value) = emit_inline_builtin_call(kind, &method_args[1..], ssa) {
            return Some(value);
        }
    }
    None
}

fn parse_method(
    target: &serde_json::Value,
    field: &str,
    args: Option<&Vec<serde_json::Value>>,
    args_len: usize,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if let Some(kind) = resolve_inline_parse_method_kind(field) {
        let mut method_args = Vec::with_capacity(1 + args_len);
        method_args.push(target.clone());
        if let Some(args) = args {
            method_args.extend(args.iter().cloned());
        }
        if let Some(value) = emit_inline_builtin_call(kind, &method_args, ssa) {
            return Some(value);
        }
    }
    None
}
