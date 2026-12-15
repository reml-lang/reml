//! Controls identifier resolution and precedence, borrowing shared SSA values.
use super::super::{
    builtin_api_routes, coerce_numeric_scalar, emit_generic_layout_bundle_for_type_tokens,
    emit_layout_bundle, emit_local_binding_value, emit_memory_layout_query,
    emit_typed_fallback_value, ensure_bool_value, ensure_char_value, ensure_f64_value,
    ensure_i64_value, ensure_string_value, extract_local_name_from_summary,
    format_operand_from_summary, function_parameter_type_tokens, function_wrapper_symbol,
    is_char_type_token, is_embedded_dsl_function_type, is_parse_parser_type_token,
    is_runtime_closure_provider, map_type_token_to_llvm, module_binding_cached_function_name,
    normalize_llvm_type_name, owned_args_closure_constructor, register_closure_new_decl,
    register_refcount_decls, release_inline_arc, sanitize_llvm_ident, standard_enum_ctor_tag,
    wrap_rec_cell_parser_with_rule, EmittedValue, LayoutBundleUse, LlvmBuilder, LlvmInstr,
    StdApiId, INTRINSIC_CLOSURE_NEW, INTRINSIC_DEC_REF, INTRINSIC_PARSE_REC_CELL_PARSER,
};

pub(in crate::codegen) fn emit(
    summary: &str,
    ty: &str,
    std_api_id: Option<StdApiId>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let name = extract_local_name_from_summary(summary);
    if let Some(value) = emit_memory_layout_query(name.as_deref().unwrap_or(summary), ssa) {
        return value;
    }
    if let Some(name) = name {
        if let Some(value) = path_constant(std_api_id, ssa) {
            return value;
        }
        if let Some((symbol, stem)) = std_api_id.and_then(super::super::ffi_descriptor_provider) {
            return super::super::emit_zero_arg_direct_call(symbol, stem, ssa);
        }
        if let Some(value) = super::field::try_native_nullary_value(ty, std_api_id, ssa) {
            return value;
        }
        if let Some(kind) = super::super::builtin::lsp::severity_value_kind(std_api_id) {
            return super::super::builtin::lsp::severity(kind, &[], ssa)
                .expect("LSP severity is a zero-argument value");
        }
        if let Some(value) = recursive_parser(&name, ty, ssa) {
            return value;
        }
        if let Some(value) = moved_local(&name, ssa) {
            return value;
        }
        if let Some(value) = bound_value(&name, summary, ty, ssa) {
            return value;
        }
        if let Some(value) = standard_constructor(&name, ssa) {
            return value;
        }
        if let Some(value) = embedded_dsl(&name, ty, ssa) {
            return value;
        }
        if let Some(value) = user_constructor(&name, ty, ssa) {
            return value;
        }
        if ty.contains("->") {
            return function_value(&name, ty, std_api_id, ssa);
        }
    }
    let expected_ty = map_type_token_to_llvm(ty, ssa).unwrap_or_else(|| ssa.pointer_type());
    emit_typed_fallback_value(
        ssa,
        expected_ty,
        format!("identifier {} unresolved in codegen -> fallback", summary),
    )
}

pub(in crate::codegen) fn bind_factory_layouts(
    mut value: EmittedValue,
    types: &[Option<String>],
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let tokens = types.iter().map(Option::as_deref).collect::<Vec<_>>();
    let Some(layouts) = emit_layout_bundle(
        &tokens,
        &vec![false; tokens.len()],
        "生成した関数値の具体化",
        LayoutBundleUse::Invocation,
        ssa,
    ) else {
        return value;
    };
    let ptr = ssa.pointer_type();
    let bind = "@reml_closure_bind_creator_layouts_v1";
    ssa.register_decl(format!("declare {ptr} {bind}({ptr}, {ptr})"));
    let bound = ssa.new_tmp("factory_closure");
    value.instrs.extend(layouts.instrs);
    value.instrs.push(LlvmInstr::Call {
        result: Some(bound.clone()),
        ret_ty: ptr.clone(),
        callee: bind.into(),
        args: vec![(ptr.clone(), value.operand), (ptr, layouts.operand.clone())],
    });
    value.instrs.push(release_inline_arc(layouts.operand, ssa));
    value.operand = bound;
    value
}

fn path_constant(std_api_id: Option<StdApiId>, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    if std_api_id.is_some_and(|id| {
        id == StdApiId::from_canonical_path("std.path.NATIVE")
            || id == StdApiId::from_canonical_path("std.path.POSIX")
            || id == StdApiId::from_canonical_path("std.path.WINDOWS")
    }) {
        let symbol = std_api_id
            .and_then(builtin_api_routes::resolve_direct_symbol)
            .expect("path style constant must have a direct route");
        let callee = format!("@{}", sanitize_llvm_ident(symbol));
        ssa.register_decl(format!("declare {} {}()", ssa.pointer_type(), callee));
        let result = ssa.new_tmp("path_style_constant");
        return Some(EmittedValue {
            ty: ssa.pointer_type(),
            operand: result.clone(),
            instrs: vec![LlvmInstr::Call {
                result: Some(result),
                ret_ty: ssa.pointer_type(),
                callee,
                args: Vec::new(),
            }],
        });
    }
    None
}

fn recursive_parser(name: &str, ty: &str, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    if let Some(override_name) = ssa.rec_inline_override() {
        if override_name == name && is_parse_parser_type_token(ty) {
            let (cell_operand, mut instrs) = ssa.ensure_rec_cell();
            let decl = format!(
                "declare {} {}({})",
                ssa.pointer_type(),
                INTRINSIC_PARSE_REC_CELL_PARSER,
                ssa.pointer_type()
            );
            ssa.register_decl(decl);
            let result = ssa.new_tmp("parse_rec");
            instrs.push(LlvmInstr::Call {
                result: Some(result.clone()),
                ret_ty: ssa.pointer_type(),
                callee: INTRINSIC_PARSE_REC_CELL_PARSER.into(),
                args: vec![(ssa.pointer_type(), cell_operand)],
            });
            if let Some(binding) = ssa
                .rec_binding_name()
                .filter(|binding| *binding == name)
                .map(|binding| binding.to_string())
            {
                let (rule_value, rule_instrs) =
                    wrap_rec_cell_parser_with_rule(result.clone(), ssa, &binding);
                instrs.extend(rule_instrs);
                instrs.push(LlvmInstr::Comment(format!("rec marker: {name}")));
                return Some(EmittedValue {
                    ty: ssa.pointer_type(),
                    operand: rule_value,
                    instrs,
                });
            }
            instrs.push(LlvmInstr::Comment(format!("rec marker: {name}")));
            return Some(EmittedValue {
                ty: ssa.pointer_type(),
                operand: result,
                instrs,
            });
        }
    }
    None
}

fn standard_constructor(name: &str, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    if name == "None" {
        return Some(EmittedValue {
            ty: ssa.pointer_type(),
            operand: "null".into(),
            instrs: vec![LlvmInstr::Comment("None literal -> null".into())],
        });
    }
    if let Some((owner, variant)) = name.rsplit_once("::").or_else(|| name.rsplit_once('.')) {
        if let Some(tag) = standard_enum_ctor_tag(owner, variant) {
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
                        "standard enum ctor {owner}::{variant} -> tag {tag}"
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
    None
}

fn moved_local(name: &str, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    if ssa.is_moved_unique_local(name) {
        let pointer_type = ssa.pointer_type();
        ssa.record_recovery_error(
            "backend.lowering.unique_use_after_move",
            &pointer_type,
            name,
            &format!("unique-owned local `{name}` is used after ownership transfer"),
        );
        return Some(EmittedValue {
            ty: pointer_type,
            operand: "null".into(),
            instrs: vec![LlvmInstr::Comment(format!(
                "unique-owned use-after-move rejected: {name}"
            ))],
        });
    }
    None
}

fn bound_value(name: &str, summary: &str, ty: &str, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    if let Some(binding) = ssa.resolve_local(name) {
        if let Some(borrow) = super::super::algebraic_place::borrow_local(&binding, ty, ssa) {
            return Some(borrow);
        }
        if let Some(borrow) = super::super::matrix_place::borrow_local(&binding, ty, ssa) {
            return Some(borrow);
        }
        if let Some(borrow) = super::super::fixed_array::borrow_binding(&binding, ty, ssa) {
            return Some(borrow);
        }
        let value = emit_local_binding_value(binding, ssa, "load");
        // User-defined ADT payload patterns are stored through the generic pointer
        // carrier. Recover the source expression type at the use site so scalar
        // payloads do not leak a `ptr` into scalar control-flow results.
        return Some(match map_type_token_to_llvm(ty, ssa).as_deref() {
            Some("i64") => ensure_i64_value(value, ssa, "ADT payload local"),
            Some("i1") => ensure_bool_value(value, ssa, "ADT payload local"),
            Some("double") => ensure_f64_value(value, ssa, "ADT payload local"),
            Some(expected) if expected == ssa.string_type() => {
                ensure_string_value(value, ssa, "ADT payload local")
            }
            Some("i32") if is_char_type_token(ty) => {
                ensure_char_value(value, ssa, "ADT payload local")
            }
            Some(expected @ ("i8" | "i16" | "i32" | "float")) => {
                coerce_numeric_scalar(value, expected, false, ssa, "ADT payload local")
            }
            _ => value,
        });
    }
    if let Some(param_ty) = ssa.resolve_param(name) {
        return Some(EmittedValue {
            ty: param_ty.clone(),
            operand: format_operand_from_summary(summary),
            instrs: vec![],
        });
    }
    if let Some(binding) = ssa.resolve_module_binding(name) {
        let binding_function = module_binding_cached_function_name(name);
        let binding_ty = binding.ty.clone();
        let ret_ty = map_type_token_to_llvm(&binding_ty, ssa)
            .unwrap_or_else(|| normalize_llvm_type_name(&binding_ty, ssa));
        let result = ssa.new_tmp("module_binding");
        let mut instrs = vec![LlvmInstr::Comment(format!(
            "module binding {name} -> {binding_function}",
        ))];
        instrs.push(LlvmInstr::Call {
            result: Some(result.clone()),
            ret_ty: ret_ty.clone(),
            callee: format!("@{}", sanitize_llvm_ident(&binding_function)),
            args: Vec::new(),
        });
        if ssa.record_panic_checkpoint {
            ssa.panic_checkpoint = Some(instrs.len());
        }
        return Some(EmittedValue {
            ty: ret_ty,
            operand: result,
            instrs,
        });
    }
    None
}

fn embedded_dsl(name: &str, ty: &str, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    if name == "embedded_dsl" && is_embedded_dsl_function_type(ty) {
        let pointer_type = ssa.pointer_type();
        ssa.record_recovery_error(
            "backend.lowering.unsupported_embedded_dsl_aot",
            "connected embedded_dsl AOT provider",
            name,
            "embedded_dsl / EmbeddedNode の Reml AOT lowering は未接続です",
        );
        return Some(EmittedValue {
            ty: pointer_type,
            operand: "null".into(),
            instrs: vec![LlvmInstr::Comment(
                "unsupported embedded_dsl AOT provider".into(),
            )],
        });
    }
    None
}

fn user_constructor(name: &str, ty: &str, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    if ssa.is_user_ctor(name) && !ty.contains("->") {
        let result = ssa.new_tmp("ctor");
        let mut instrs = vec![LlvmInstr::Comment(format!("ctor {name} -> value"))];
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
    None
}

fn function_value(
    name: &str,
    ty: &str,
    std_api_id: Option<StdApiId>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if is_direct_native_callee(name, std_api_id) {
        return EmittedValue {
            ty: ssa.pointer_type(),
            operand: "null".into(),
            instrs: vec![LlvmInstr::Comment(
                "direct-native callee identity; parent call owns lowering".into(),
            )],
        };
    }

    let instance = ssa.select_generic_instance(name, ty);
    let name = instance
        .as_ref()
        .map_or(name, |instance| instance.name.as_str());
    let param_tokens = instance
        .as_ref()
        .map(|instance| &instance.param_type_tokens)
        .or_else(|| ssa.function_param_type_tokens(name));
    let accepts_owned_args = !ssa.is_wasm_target()
        && param_tokens.is_some_and(|params| {
            params
                .iter()
                .any(|ty| ssa.ctor_registry.owns_language_parameter(ty))
        });
    let constructor = if accepts_owned_args {
        owned_args_closure_constructor(ssa)
    } else {
        register_closure_new_decl(ssa);
        INTRINSIC_CLOSURE_NEW
    };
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
    let mut instrs = vec![LlvmInstr::Comment(format!("identifier {name} -> closure"))];
    let layout_bundle = function_layout_bundle(name, ty, ssa);
    if let Some(bundle) = &layout_bundle {
        instrs.extend(bundle.instrs.clone());
    }
    let env_operand = layout_bundle
        .as_ref()
        .map(|bundle| bundle.operand.clone())
        .unwrap_or_else(|| "null".into());
    let mut args = vec![
        (ssa.pointer_type(), env_operand),
        (ssa.pointer_type(), symbol),
    ];
    if accepts_owned_args {
        args.push(("i1".into(), "false".into()));
        args.push((ssa.pointer_type(), "null".into()));
    }
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: constructor.into(),
        args,
    });
    if let Some(bundle) = layout_bundle {
        register_refcount_decls(ssa);
        instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: INTRINSIC_DEC_REF.into(),
            args: vec![(ssa.pointer_type(), bundle.operand)],
        });
    }
    ssa.owned_closure_temporaries.insert(result.clone());
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

fn is_direct_native_callee(name: &str, std_api_id: Option<StdApiId>) -> bool {
    use reml_mir::c_scalar::{C_CALLBACK_BIND, C_CALLBACK_FREE};
    if std_api_id.is_some_and(|id| {
        id == StdApiId::from_canonical_path(C_CALLBACK_BIND)
            || id == StdApiId::from_canonical_path(C_CALLBACK_FREE)
    }) {
        return true;
    }
    // When call type checking folds a qualified package or profile member into a canonical
    // identifier, the parent call lowers directly from the StdApiId to a symbol.
    // The callee expression is unused as a value, so omit the nonexistent user closure
    // wrapper. A field access written as a first-class function value instead uses the
    // dedicated factory below to build a closure.
    let direct_native_callee = std_api_id
        .or_else(|| {
            (name.starts_with("profile.host.") || name.starts_with("profile.service."))
                .then(|| StdApiId::from_canonical_path(name))
        })
        .and_then(builtin_api_routes::resolve_direct_symbol)
        .is_some()
        || std_api_id.and_then(builtin_api_routes::resolve).is_some()
        || (name.starts_with("std.")
            && builtin_api_routes::resolve(StdApiId::from_canonical_path(name)).is_some())
        || reml_contracts::stdlib::v3::profile_host_direct_symbol(name).is_some()
        || reml_contracts::stdlib::v3::profile_gpu_gui_direct_symbol(name).is_some()
        || reml_contracts::stdlib::v3::profile_platform_direct_symbol(name).is_some()
        || reml_contracts::stdlib::v3::profile_net_direct_symbol(name).is_some()
        || reml_contracts::stdlib::v3::profile_service_direct_symbol(name).is_some()
        || reml_contracts::stdlib::v3::profile_system_direct_symbol(name).is_some()
        || reml_contracts::stdlib::v3::profile_web_direct_symbol(name).is_some();
    let direct_native_callee = direct_native_callee
        || reml_contracts::stdlib::v3::official_locale_direct_symbol(name).is_some();
    let direct_native_callee = direct_native_callee
        || reml_contracts::stdlib::v3::official_time_direct_symbol(name).is_some();
    let direct_native_callee = direct_native_callee
        || reml_contracts::stdlib::v3::official_math_direct_symbol(name).is_some();
    let direct_native_callee = direct_native_callee
        || reml_contracts::stdlib::v3::official_net_direct_symbol(name).is_some();
    let direct_native_callee = direct_native_callee
        || reml_contracts::stdlib::v3::official_observe_direct_symbol(name).is_some();
    let direct_native_callee = direct_native_callee
        || reml_contracts::stdlib::v3::official_parse_direct_symbol(name).is_some();
    let direct_native_callee = direct_native_callee
        || reml_contracts::stdlib::v3::official_testing_direct_symbol(name).is_some();
    direct_native_callee || reml_contracts::stdlib::v3::official_text_direct_symbol(name).is_some()
}

fn function_layout_bundle(name: &str, ty: &str, ssa: &mut LlvmBuilder) -> Option<EmittedValue> {
    let needs_layout_bundle = ssa
        .function_layout_requirements(name)
        .is_some_and(|requirements| !requirements.is_empty());
    if needs_layout_bundle {
        match function_parameter_type_tokens(ty) {
            Some(actual_tokens) => {
                let result = super::super::instantiated_function_type(ty).map(|(_, result)| result);
                emit_generic_layout_bundle_for_type_tokens(name, &actual_tokens, result, &[], ssa)
            }
            None => {
                ssa.record_recovery_error(
                    "backend.generic_layout.function_type_unresolved",
                    "instantiated function type",
                    ty,
                    "first-class generic function layout cannot be materialized",
                );
                Some(EmittedValue {
                    ty: ssa.pointer_type(),
                    operand: "null".into(),
                    instrs: vec![LlvmInstr::Comment(format!(
                        "generic function type unresolved: {}",
                        ty
                    ))],
                })
            }
        }
    } else {
        None
    }
}
