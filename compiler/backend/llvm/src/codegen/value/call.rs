//! Resolves calls in order and handles constructors, direct and closure ABIs, and ownership.
use super::super::{
    extern_declarations, fixed_array, inline_aggregate, module_binding, storage_loans,
};
use super::super::{
    append_native_launch_id, authored_artifact_provider, box_typed_scalar, box_unless_pointer,
    builtin::constructors::append_collection_key_args, builtin_api_routes,
    coerce_emitted_value_to_llvm_type, coerce_numeric_scalar, direct_local_name,
    emit_box_owned_call, emit_builtin_call_with_result, emit_call_args_ptr,
    emit_ffi_dsl_method_call, emit_generic_layout_bundle, emit_interop_foreign_value_layout_bundle,
    emit_interop_resource_layout_bundle, emit_interop_symbol_layout_bundle,
    emit_io_diagnostic_result_conversion, emit_layout_bundle, emit_managed_value_retain,
    emit_native_callback_layout, emit_native_io_result_conversion, emit_native_option_some,
    emit_native_service_handler, emit_official_parse_descriptor_bundle, emit_parse_method_call,
    emit_profile_net_descriptor_bundle, emit_profile_platform_descriptor_bundle,
    emit_raw_string_owner_call, emit_string_literal_ptr, emit_string_literal_value,
    emit_string_method_call, emit_enum_tag_argument, emit_typed_tuple, emit_value_expr,
    ensure_call_arg_pointer, ensure_tuple_element_pointer,
    ensure_typed_call_arg_pointer, expr_binding_requires_managed_retain,
    extract_local_name_from_summary, function_parameter_type_tokens, infer_call_return_type,
    intrinsic_unbox_for_type,
    is_borrowed_parse_stream_continuation_argument, is_char_type_token, is_closure_type_token,
    is_embedded_dsl_function_type, is_official_parse_generic_symbol, is_parse_do_bind_call,
    is_profile_net_generic_symbol, is_profile_platform_generic_symbol,
    map_type_token_to_llvm, module_binding_cached_function_name, module_binding_name_from_function,
    move_sync_component, native_callback_context_record, native_closure_signature,
    native_io_diagnostic_result, native_io_error_result, native_parameter_ownership,
    native_record_boundary_plan, native_result_callback_error, native_service_handler_index,
    normalize_boxed_number,
    panic_flow, prepare_binding_ownership, propagating_io_symbol, register_call_decl,
    register_direct_call_decl, register_refcount_decls, register_unbox_decl,
    release_borrowed_call_temporary, release_inline_arc, release_native_record_result,
    requires_numeric_unboxing, resolve_builtin_call_kind, resolve_dot_call_name,
    sanitize_llvm_ident, typed_closure, uses_collection_value_ptr_abi, uses_collection_void_result_abi,
    uses_native_launch_id, uses_owned_boxed_closure_result_abi, EmittedValue,
    LayoutBundleUse, LlvmBuilder, LlvmInstr, MirExpr, MirExprId, MirExprKind,
    NativeRecordBoundaryPlan, RecordBoundaryConversion, StdApiId,
    INTRINSIC_CALL, INTRINSIC_DEC_REF, INTRINSIC_INC_REF, INTRINSIC_TAKE_UNBOX_STRING,
    INTRINSIC_UNBOX_BOOL, INTRINSIC_UNBOX_I64, INTRINSIC_UNBOX_STRING,
};
use crate::{ffi_lowering::FfiCallSignature, target_machine::Triple, type_mapping::RemlType};
use crate::type_mapping::{C_ADDRESS_LLVM_TYPE, INTEGER_SLICE_LLVM_TYPE};
use reml_api_ids::{ASSERTION_MISMATCH, ASSERTION_MISMATCH_SYMBOL, GENERATOR_FROM_THUNK};
use reml_mir::c_scalar::{
    c_variadic_scalar, CDataType, CForeignPointee, CFunctionPointer, CObjectPointer, COwnedPointer, CParameterType, CScalarType, C_CALLBACK_BIND, C_CALLBACK_FREE,
};
use reml_mir::MirFactoryLayout;
use std::collections::HashMap;

pub(in crate::codegen) fn emit(
    expr: &MirExpr,
    callee: &MirExprId,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if let Some(MirExprKind::ExternCallee { aggregate: Some(call), .. }) =
        expr_map.get(callee).map(|expr| &expr.kind)
    {
        return super::super::c_structs::call_by_value(call, args, expr_map, ssa);
    }
    if let Some(MirExprKind::Identifier { summary }) = expr_map.get(callee).map(|expr| &expr.kind) {
        if extract_local_name_from_summary(summary).as_deref()
            == Some(reml_contracts::target_layout::c_struct::VALIDATE_C_STRUCT_LAYOUT)
        {
            if let Some(value) = super::super::c_structs::validate_description(args, expr_map, ssa) {
                return value;
            }
        }
    }
    let ty = &expr.ty;
    if let Some(external) = c_call_signature(*callee, args, expr_map) {
        let operands = external
            .is_indirect()
            .then_some(callee)
            .into_iter()
            .chain(args)
            .map(|arg| emit_value_expr(*arg, expr_map, ssa))
            .collect();
        return external.emit(operands, args, expr_map, ssa);
    }
    if let Some(value) = emit_parse_method_call(*callee, args, expr_map, ssa) {
        return value;
    }
    if let Some(value) = emit_string_method_call(*callee, args, expr_map, ssa) {
        return value;
    }
    if let Some(value) = emit_ffi_dsl_method_call(*callee, args, expr_map, ssa) {
        return value;
    }
    if expr_map
        .get(callee)
        .is_some_and(|expr| expr.runtime_call_id == Some(ASSERTION_MISMATCH))
    {
        return direct(
            ASSERTION_MISMATCH_SYMBOL.into(),
            expr,
            callee,
            args,
            expr_map,
            ssa,
        );
    }
    if expr_map
        .get(callee)
        .is_some_and(|expr| expr.runtime_call_id == Some(GENERATOR_FROM_THUNK))
    {
        if let [thunk] = args {
            let thunk = emit_value_expr(*thunk, expr_map, ssa);
            let mut instrs = thunk.instrs;
            let ptr = ssa.pointer_type();
            let result = ssa.new_tmp("generator");
            ssa.register_decl(format!("declare {ptr} @reml_generator_new({ptr})"));
            instrs.push(LlvmInstr::Call {
                result: Some(result.clone()),
                ret_ty: ptr.clone(),
                callee: "@reml_generator_new".into(),
                args: vec![(ptr.clone(), thunk.operand.clone())],
            });
            instrs.push(release_inline_arc(thunk.operand, ssa));
            return EmittedValue {
                ty: ptr,
                operand: result,
                instrs,
            };
        }
    }
    if let Some(kind) = resolve_builtin_call_kind(*callee, expr_map) {
        if let Some(value) = emit_builtin_call_with_result(kind, args, expr_map, ssa, Some(ty)) {
            return value;
        }
    }
    let direct_callee = resolve_direct_callee(expr.std_api_id, callee, expr_map, ssa);
    if let Some(name) = direct_callee {
        return direct(name, expr, callee, args, expr_map, ssa);
    }
    indirect(expr, callee, args, expr_map, ssa)
}

pub(in crate::codegen) struct ExternLowering<'a> {
    signature: &'a FfiCallSignature,
    pointer_arguments: &'a [(usize, CParameterType)],
    owned: Option<&'a COwnedPointer>,
    address_result: Option<&'a CObjectPointer>,
    checked_function_pointer_result: bool,
}

impl ExternLowering<'_> {
    fn has_borrowed_callback(&self) -> bool {
        self.pointer_arguments
            .iter()
            .any(|(_, parameter)| matches!(parameter, CParameterType::BorrowedCallback(_) | CParameterType::RetainedCallback))
    }
}

pub(in crate::codegen) fn extern_signature<'a>(
    callee: MirExprId,
    expr_map: &HashMap<MirExprId, &'a MirExpr>,
) -> Option<ExternLowering<'a>> {
    let expr = expr_map.get(&callee)?;
    if CFunctionPointer::from_type_token(&expr.ty).is_some() {
        return None;
    }
    match &expr.kind {
        MirExprKind::ExternCallee {
            aggregate: None,
            signature,
            pointer_arguments,
            owned,
            address_result,
            checked_function_pointer_result,
        } => Some(ExternLowering {
            signature,
            pointer_arguments,
            owned: owned.as_ref(),
            address_result: address_result.as_ref(),
            checked_function_pointer_result: *checked_function_pointer_result,
        }),
        _ => None,
    }
}

pub(in crate::codegen) enum CCall<'a> {
    Direct(ExternLowering<'a>),
    Indirect(CFunctionPointer),
    RegisterCallback(CFunctionPointer),
    FreeCallback,
}

pub(in crate::codegen) fn c_call_signature<'a>(
    callee: MirExprId,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &'a MirExpr>,
) -> Option<CCall<'a>> {
    let callable = expr_map.get(&callee)?;
    if let Some(signature) = CFunctionPointer::from_type_token(&callable.ty) {
        return Some(CCall::Indirect(signature));
    }
    if callable.std_api_id == Some(StdApiId::from_canonical_path(C_CALLBACK_BIND)) {
        let [function, _, _] = args else { return None };
        return CFunctionPointer::from_callable_type_token(&expr_map.get(function)?.ty)
            .map(CCall::RegisterCallback);
    }
    if callable.std_api_id == Some(StdApiId::from_canonical_path(C_CALLBACK_FREE)) {
        return Some(CCall::FreeCallback);
    }
    extern_signature(callee, expr_map).map(CCall::Direct)
}

impl CCall<'_> {
    pub(in crate::codegen) fn is_indirect(&self) -> bool {
        matches!(self, Self::Indirect(_))
    }

    pub(in crate::codegen) fn emit(
        self,
        mut operands: Vec<EmittedValue>,
        source_args: &[MirExprId],
        expr_map: &HashMap<MirExprId, &MirExpr>,
        ssa: &mut LlvmBuilder,
    ) -> EmittedValue {
        match self {
            Self::Direct(external) => {
                emit_extern(external, None, operands, source_args, expr_map, ssa)
            }
            Self::RegisterCallback(signature) => {
                emit_callback(Some(signature), operands, source_args, expr_map, ssa)
            }
            Self::FreeCallback => emit_callback(None, operands, source_args, expr_map, ssa),
            Self::Indirect(signature) => {
                let target =
                    super::super::c_structs::to_native(operands.remove(0), false, ssa);
                let addresses = signature
                    .params
                    .iter()
                    .enumerate()
                    .filter_map(|(index, ty)| {
                        Some((index, CParameterType::Address(ty.address()?.clone())))
                    })
                    .collect::<Vec<_>>();
                let address_result = signature
                    .result
                    .as_ref()
                    .and_then(|ty| ty.address().cloned());
                let signature = FfiCallSignature {
                    name: "FnPtr".into(),
                    calling_conv: "c".into(),
                    args: signature.params.iter().map(foreign_type).collect(),
                    ret: signature.result.as_ref().map(foreign_type),
                    variadic: false,
                    ownership_contracts: Vec::new(),
                };
                emit_extern(
                    ExternLowering {
                        signature: &signature,
                        pointer_arguments: &addresses,
                        owned: None,
                        address_result: address_result.as_ref(),
                        checked_function_pointer_result: false,
                    },
                    Some(target),
                    operands,
                    source_args,
                    expr_map,
                    ssa,
                )
            }
        }
    }
}

fn callback_tags(signature: &CFunctionPointer, ssa: &mut LlvmBuilder) -> Vec<(String, String)> {
    let (params, result) = signature
        .ffi_descriptor_tags()
        .expect("型検証済みのCコールバック署名");
    let text = String::from_utf8(params).expect("C ABI のスカラータグ");
    let (data, len) = ssa.intern_string_literal(&text);
    vec![
        (ssa.pointer_type(), data),
        ("i64".into(), len.to_string()),
        ("i8 zeroext".into(), result.to_string()),
    ]
}

fn emit_callback(
    signature: Option<CFunctionPointer>,
    operands: Vec<EmittedValue>,
    source_args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut instrs = Vec::new();
    let mut args = Vec::new();
    let mut releases = Vec::new();
    let pointer = ssa.pointer_type();
    for (index, (&source, operand)) in source_args.iter().zip(operands).enumerate() {
        let box_fallback = index == 2 && operand.ty != pointer;
        let operand = if box_fallback {
            let ty = expr_map.get(&source).map(|expr| expr.ty.as_str());
            ensure_typed_call_arg_pointer(operand, ty, ssa)
        } else {
            operand
        };
        instrs.extend(operand.instrs);
        releases.push(if box_fallback {
            vec![release_inline_arc(operand.operand.clone(), ssa)]
        } else {
            release_borrowed_call_temporary(source, &operand.operand, expr_map, ssa)
        });
        args.push((pointer.clone(), operand.operand));
    }
    let symbol = if let Some(signature) = signature {
        args.extend(callback_tags(&signature, ssa));
        "reml_extern_callback_bind_v2"
    } else {
        "reml_extern_callback_free_v2"
    };
    register_direct_call_decl(ssa, symbol, &pointer, &args);
    let result = ssa.new_tmp("callback_result");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: pointer.clone(),
        callee: format!("@{symbol}"),
        args,
    });
    instrs.extend(releases.into_iter().rev().flatten());
    EmittedValue {
        ty: pointer,
        operand: result,
        instrs,
    }
}

fn extern_extension(ty: &RemlType, triple: Triple) -> Option<&'static str> {
    // GNU AAPCS64 passes narrow integers without extension attributes, matching Clang's C declarations.
    if triple == Triple::LinuxGNUArm64 {
        return None;
    }
    if matches!(ty, RemlType::Bool) {
        return Some("zeroext");
    }
    // Use the Darwin and x86-64 SysV C ABI extension attributes for 8-bit and 16-bit integers.
    if !matches!(
        triple,
        Triple::AppleDarwinArm64 | Triple::AppleDarwin | Triple::LinuxGNU
    ) {
        return None;
    }
    match ty {
        RemlType::I8 | RemlType::I16 => Some("signext"),
        RemlType::U8 | RemlType::U16 => Some("zeroext"),
        _ => None,
    }
}

/// `FnPtr` の引数と戻り値を C へ渡すときの型。
pub(super) fn foreign_type(ty: &CDataType) -> RemlType {
    match ty {
        CDataType::Scalar(CScalarType::Integer(integer)) => {
            crate::integration::parse_reml_type(&integer.label())
        }
        CDataType::Scalar(CScalarType::Bool) => RemlType::Bool,
        CDataType::Scalar(CScalarType::Float32) => RemlType::F32,
        CDataType::Scalar(CScalarType::Float64) => RemlType::F64,
        CDataType::Address(_) => RemlType::Pointer,
    }
}

pub(super) fn extern_argument_type(ty: &RemlType, ssa: &LlvmBuilder) -> String {
    let abi = ssa.type_mapping.layout_of(ty).description;
    match extern_extension(ty, ssa.triple) {
        Some(extension) => format!("{abi} {extension}"),
        None => abi,
    }
}

pub(super) fn extern_result_type(ty: Option<&RemlType>, ssa: &LlvmBuilder) -> String {
    let Some(ty) = ty else {
        return "void".into();
    };
    let abi = ssa.type_mapping.layout_of(ty).description;
    match extern_extension(ty, ssa.triple) {
        Some(extension) => format!("{extension} {abi}"),
        None => abi,
    }
}

pub(in crate::codegen) fn emit_extern_address(
    signature: &FfiCallSignature,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let parameters = signature
        .args
        .iter()
        .map(|ty| extern_argument_type(ty, ssa))
        .collect::<Vec<_>>()
        .join(", ");
    let ret_ty = extern_result_type(signature.ret.as_ref(), ssa);
    extern_declarations::register(ssa, &signature.name, &ret_ty, &parameters);
    EmittedValue {
        ty: crate::type_mapping::c_address_llvm_type(false).into(),
        operand: format!("@{}", sanitize_llvm_ident(&signature.name)),
        instrs: Vec::new(),
    }
}

fn emit_extern(
    external: ExternLowering<'_>,
    target: Option<EmittedValue>,
    operands: Vec<EmittedValue>,
    source_args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let fixed_count = external.signature.args.len();
    let mut variadic_borrows = Vec::new();
    if external.signature.variadic {
        variadic_borrows.extend_from_slice(external.pointer_arguments);
        for (index, id) in source_args.iter().enumerate().skip(fixed_count) {
            if expr_map.get(id).is_some_and(|expr| expr.ty == reml_contracts::stdlib::v3::C_STR_VIEW_TYPE) {
                variadic_borrows.push((index, CParameterType::BorrowedString));
            }
        }
    }
    let external = ExternLowering {
        pointer_arguments: if external.signature.variadic { &variadic_borrows } else { external.pointer_arguments },
        ..external
    };
    let ExternLowering {
        signature,
        pointer_arguments,
        owned,
        address_result,
        checked_function_pointer_result,
    } = external;
    if operands.len() < fixed_count || (!signature.variadic && operands.len() != fixed_count) {
        ssa.record_recovery_error(
            "backend.lowering.extern_arity",
            "extern 宣言の引数の個数",
            &operands.len().to_string(),
            &signature.name,
        );
        return EmittedValue {
            ty: ssa.pointer_type(),
            operand: "null".into(),
            instrs: Vec::new(),
        };
    }
    let mut instrs = Vec::new();
    let target = target.map(|target| {
        instrs.extend(target.instrs);
        target.operand
    });
    let mut args = Vec::with_capacity(operands.len());
    let mut address_releases = Vec::new();
    let mut slices = HashMap::new();
    let mut operands = operands.into_iter();
    for (index, (operand, ty)) in operands.by_ref().take(fixed_count).zip(&signature.args).enumerate() {
        let abi = ssa.type_mapping.layout_of(ty).description;
        let object_pointer = pointer_arguments.iter().find_map(|(position, kind)| match kind {
            CParameterType::Address(address) if *position == index => Some(address),
            _ => None,
        });
        let operand = if let Some(address) = object_pointer {
            address_releases.extend(release_borrowed_call_temporary(
                source_args[index], &operand.operand, expr_map, ssa,
            ));
            super::super::c_structs::to_native(operand, address.nullable, ssa)
        } else if operand.ty == INTEGER_SLICE_LLVM_TYPE
            && pointer_arguments.iter().any(|(position, parameter)| {
                *position == index
                    && matches!(
                        parameter,
                        CParameterType::BorrowedRegion {
                            from_array: true,
                            mutable: false,
                            ..
                        }
                    )
            })
        {
            // The slice already points at C-compatible elements, so it is registered below.
            slices.insert(index, operand.operand.clone());
            operand
        } else if abi == ssa.pointer_type()
            && operand.ty != abi
            && inline_aggregate::from_llvm_type(&operand.ty, &ssa.type_mapping).is_some()
        {
            ensure_typed_call_arg_pointer(operand, Some(&expr_map[&source_args[index]].ty), ssa)
        } else {
            coerce_emitted_value_to_llvm_type(
                operand,
                &abi,
                Some(&expr_map[&source_args[index]].ty),
                ssa,
                "extern C 引数",
            )
        };
        instrs.extend(operand.instrs);
        let annotated = extern_argument_type(ty, ssa);
        args.push((annotated, operand.operand));
    }
    for (operand, source) in operands.zip(source_args.iter().skip(fixed_count)) {
        let source_type = &expr_map[source].ty;
        let operand = if source_type == reml_contracts::stdlib::v3::C_STR_VIEW_TYPE {
            operand
        } else if let Some(scalar) = c_variadic_scalar(source_type) {
            promote_variadic_argument(operand, scalar, ssa)
        } else {
            ssa.record_recovery_error("backend.mir.extern.varargs_argument_unsupported", "C の可変長引数", source_type, &signature.name);
            operand
        };
        instrs.extend(operand.instrs);
        args.push((operand.ty, operand.operand));
    }
    let stack = pointer_arguments.iter().any(|(_, parameter)| matches!(
        parameter,
        CParameterType::BorrowedStructValue(_)
            | CParameterType::BorrowedRegion { from_array: true, .. }
    )).then(|| {
        let pointer = ssa.pointer_type();
        let saved = ssa.new_tmp("ffi_call_stack");
        ssa.register_decl(format!("declare {pointer} @llvm.stacksave.p0()"));
        ssa.register_decl(format!("declare void @llvm.stackrestore.p0({pointer})"));
        instrs.push(LlvmInstr::Call {
            result: Some(saved.clone()),
            ret_ty: pointer,
            callee: "@llvm.stacksave.p0".into(),
            args: Vec::new(),
        });
        saved
    });
    let mut value_borrow_owners = Vec::new();
    let mut array_updates = Vec::new();
    let mut inline_array_updates = Vec::new();
    for (index, parameter) in pointer_arguments {
        if let CParameterType::BorrowedRegion {
            scalar, row_length, buffer, from_array: true, mutable, ..
        } = parameter {
            let array = &args[*index].1;
            let source = source_args[*index];
            let inline = expr_map.get(&source).and_then(|expr| fixed_array::owned_shape(&expr.ty));
            let local = direct_local_name(source, expr_map)
                .and_then(|name| ssa.resolve_local(&name))
                .filter(|local| local.value_operand.is_none());
            let length = &args[buffer.length_index].1;
            if let Some(slice) = slices.get(index) {
                let (handle, owner, preparation) =
                    register_slice_argument(slice, length, *scalar, buffer.unit as u32, ssa);
                instrs.extend(preparation);
                args[*index].1 = handle.clone();
                value_borrow_owners.push((handle, owner));
                continue;
            }
            let (handle, owner, preparation) = register_array_argument(
                array, length, *scalar, *row_length, buffer.unit as u32, *mutable, ssa,
            );
            instrs.extend(preparation);
            if *mutable {
                if let Some((local, shape)) = local.as_ref().zip(inline)
                    .filter(|(local, shape)| local.ty == fixed_array::llvm_type(*shape))
                {
                    let staging = ssa.new_tmp("ffi_inline_array_update_slot");
                    instrs.extend([
                        ssa.scoped_stack_slot(staging.clone(), ssa.pointer_type()),
                        LlvmInstr::Store { ptr: staging.clone(), ty: ssa.pointer_type(), value: array.clone() },
                    ]);
                    inline_array_updates.push((local.ptr.clone(), shape, staging.clone()));
                    array_updates.push((staging, owner.clone()));
                } else if let Some(local) = local.filter(|local| local.ty == ssa.pointer_type() && !array_updates.iter().any(|(slot, _)| slot == &local.ptr)) {
                    array_updates.push((local.ptr, owner.clone()));
                } else {
                    ssa.record_recovery_error(
                        "backend.mir.extern.buffer_local_required",
                        "排他的に借りられる可変ローカル変数",
                        &signature.name,
                        "C から書き戻す位置を特定できません",
                    );
                }
            } else if inline.is_some() {
                instrs.push(release_inline_arc(array.clone(), ssa));
            } else {
                instrs.extend(release_borrowed_call_temporary(
                    source_args[*index], array, expr_map, ssa,
                ));
            }
            args[*index].1 = handle.clone();
            value_borrow_owners.push((handle, owner));
            continue;
        }
        let CParameterType::BorrowedStructValue(name) = parameter else {
            continue;
        };
        let Some(layout) = ssa.type_mapping.c_struct(name).map(|(layout, _)| layout.value) else {
            ssa.record_recovery_error(
                "backend.mir.extern.struct_borrow_layout_missing",
                "対象 ABI の C 構造体",
                name,
                "借用に使う構造体の配置がありません",
            );
            continue;
        };
        let pointer = ssa.pointer_type();
        let value = EmittedValue {
            ty: pointer,
            operand: args[*index].1.clone(),
            instrs: Vec::new(),
        };
        let prepared = super::super::c_structs::prepare_value_address(
            source_args[*index], value, name, layout, expr_map, ssa,
        );
        let (handle, owner) = super::super::register_raw_address_with_owner(prepared, ssa);
        instrs.extend(handle.instrs);
        args[*index].1 = handle.operand.clone();
        value_borrow_owners.push((handle.operand, owner));
    }
    let (ty, result) = if external.has_borrowed_callback() {
        (ssa.pointer_type(), Some(ssa.new_tmp("callback_call")))
    } else if let Some(ty) = &signature.ret {
        let abi = ssa.type_mapping.layout_of(ty).description;
        (abi, Some(ssa.new_tmp("call")))
    } else {
        (ssa.pointer_type(), None)
    };
    let ret_ty = extern_result_type(signature.ret.as_ref(), ssa);
    let foreign = target.unwrap_or_else(|| {
        let name = sanitize_llvm_ident(&signature.name);
        let parameters = args[..fixed_count].iter().map(|(ty, _)| ty.as_str()).collect::<Vec<_>>().join(", ");
        if signature.variadic {
            extern_declarations::register(ssa, &signature.name, &ret_ty, &format!("{parameters}, ..."));
            let fixed_abi = signature.args.iter().map(|ty| ssa.type_mapping.layout_of(ty).description).collect::<Vec<_>>().join(", ");
            format!("({fixed_abi}, ...) @{name}")
        } else {
            extern_declarations::register(ssa, &signature.name, &ret_ty, &parameters);
            format!("@{name}")
        }
    });
    let operand = result.clone().unwrap_or_else(|| "null".into());
    let uses_pointer_bridge = pointer_arguments.iter().any(|(_, parameter)| {
        !matches!(parameter, CParameterType::Address(_))
    }) || owned.is_some() || checked_function_pointer_result;
    let completed = (!array_updates.is_empty()).then(|| {
        let slot = ssa.new_tmp("ffi_call_completed_slot");
        instrs.extend([
            LlvmInstr::Alloca { result: slot.clone(), ty: "i1".into() },
            LlvmInstr::Store { ptr: slot.clone(), ty: "i1".into(), value: "0".into() },
        ]);
        slot
    });
    let (callee, ret_ty) = if uses_pointer_bridge {
        let plain_return = if result.is_some() {
            ty.clone()
        } else {
            "void".into()
        };
        let bare_types = signature
            .args
            .iter()
            .map(|arg| ssa.type_mapping.layout_of(arg).description)
            .chain(args[fixed_count..].iter().map(|(ty, _)| ty.clone()))
            .collect::<Vec<_>>();
        let thunk = pointer_thunk(
            foreign,
            &plain_return,
            ret_ty,
            &bare_types,
            &args,
            &external,
            completed.is_some(),
            ssa,
        );
        for ((annotated, _), bare) in args.iter_mut().zip(bare_types) {
            *annotated = bare;
        }
        if let Some(completed) = &completed {
            args.push((ssa.pointer_type(), completed.clone()));
        }
        (thunk, plain_return)
    } else {
        (foreign, ret_ty)
    };
    let mut releases = Vec::new();
    for (index, parameter) in pointer_arguments.iter().rev() {
        if matches!(
            parameter,
            CParameterType::BorrowedForeign(_)
                | CParameterType::BorrowedOpaque { .. }
                | CParameterType::Transferred(_)
                | CParameterType::BorrowedCallback(_)
                | CParameterType::RetainedCallback
                | CParameterType::BorrowedString
                | CParameterType::BorrowedRegion { from_output: true, .. }
        ) {
            releases.extend(release_borrowed_call_temporary(
                source_args[*index],
                &args[*index].1,
                expr_map,
                ssa,
            ));
        }
    }
    instrs.push(LlvmInstr::Call {
        result,
        ret_ty,
        callee,
        args,
    });
    if let Some(completed) = completed {
        commit_array_updates(&array_updates, completed, &mut instrs, ssa);
        for (destination, shape, staging) in inline_array_updates {
            let array = ssa.new_tmp("ffi_inline_array_update");
            instrs.push(LlvmInstr::Load {
                result: array.clone(), ty: ssa.pointer_type(), ptr: staging,
            });
            let value = fixed_array::unbox_value(
                EmittedValue { ty: ssa.pointer_type(), operand: array.clone(), instrs: Vec::new() },
                shape,
                ssa,
            );
            instrs.extend(value.instrs);
            instrs.push(LlvmInstr::Store { ptr: destination, ty: value.ty, value: value.operand });
            instrs.push(release_inline_arc(array, ssa));
        }
    }
    if !value_borrow_owners.is_empty() {
        let pointer = ssa.pointer_type();
        ssa.register_decl(format!(
            "declare void @reml_raw_memory_release_transient_handle_v1({pointer}, {pointer})"
        ));
    }
    for (handle, owner) in value_borrow_owners.into_iter().rev() {
        let pointer = ssa.pointer_type();
        instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: "@reml_raw_memory_release_transient_handle_v1".into(),
            args: vec![(pointer.clone(), handle), (pointer, owner)],
        });
    }
    instrs.extend(releases);
    instrs.extend(address_releases);
    if let Some(stack) = stack {
        instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: "@llvm.stackrestore.p0".into(),
            args: vec![(ssa.pointer_type(), stack)],
        });
    }
    if uses_pointer_bridge && ssa.record_panic_checkpoint {
        ssa.panic_checkpoint = Some(instrs.len());
    }
    let value = EmittedValue {
        ty,
        operand,
        instrs,
    };
    if let Some(address) = address_result.filter(|_| !external.has_borrowed_callback()) {
        super::super::c_structs::from_native(value, address.nullable)
    } else {
        value
    }
}

fn promote_variadic_argument(operand: EmittedValue, scalar: CScalarType, ssa: &mut LlvmBuilder) -> EmittedValue {
    let (carrier, promoted, operation) = match scalar {
        CScalarType::Bool => ("i1".into(), "i32", "zext"),
        CScalarType::Float32 => ("float".into(), "double", "fpext"),
        CScalarType::Float64 => return coerce_emitted_value_to_llvm_type(operand, "double", None, ssa, "C 可変長引数"),
        CScalarType::Integer(integer) if integer.bits < 32 => (
            format!("i{}", integer.bits), "i32", if integer.signed { "sext" } else { "zext" },
        ),
        CScalarType::Integer(integer) => {
            return coerce_emitted_value_to_llvm_type(operand, &format!("i{}", integer.bits), None, ssa, "C 可変長引数");
        }
    };
    let operand = coerce_emitted_value_to_llvm_type(operand, &carrier, None, ssa, "C 可変長引数");
    let mut instrs = operand.instrs;
    let result = ssa.new_tmp("c_vararg_promoted");
    instrs.push(LlvmInstr::Raw(format!("{result} = {operation} {carrier} {} to {promoted}", operand.operand)));
    EmittedValue { ty: promoted.into(), operand: result, instrs }
}

pub(in crate::codegen) fn register_array_argument(
    array: &str,
    length: &str,
    scalar: CScalarType,
    row_length: Option<u64>,
    unit: u32,
    mutable: bool,
    ssa: &mut LlvmBuilder,
) -> (String, String, Vec<LlvmInstr>) {
    let pointer = ssa.pointer_type();
    let owner_slot = ssa.new_tmp("array_c_owner_slot");
    let handle = ssa.new_tmp("array_c_handle");
    let owner = ssa.new_tmp("array_c_owner");
    let symbol = "@reml_raw_memory_register_c_array_handle_v2";
    let tag = scalar.ffi_descriptor_tag().expect("C array elements use an ABI scalar");
    ssa.register_decl(format!(
        "declare {pointer} {symbol}({pointer}, i64, i32, i64, i32, i1 zeroext, {pointer})"
    ));
    let instructions = vec![
        LlvmInstr::Alloca { result: owner_slot.clone(), ty: pointer.clone() },
        LlvmInstr::Call {
            result: Some(handle.clone()),
            ret_ty: pointer.clone(),
            callee: symbol.into(),
            args: vec![
                (pointer.clone(), array.into()),
                ("i64".into(), length.into()),
                ("i32".into(), tag.to_string()),
                ("i64".into(), row_length.unwrap_or(0).to_string()),
                ("i32".into(), unit.to_string()),
                ("i1 zeroext".into(), u8::from(mutable).to_string()),
                (pointer.clone(), owner_slot.clone()),
            ],
        },
        LlvmInstr::Load { result: owner.clone(), ty: pointer, ptr: owner_slot },
    ];
    (handle, owner, instructions)
}

/// Copies the elements of a borrowed integer slice into a temporary C region.
fn register_slice_argument(
    slice: &str,
    length: &str,
    scalar: CScalarType,
    unit: u32,
    ssa: &mut LlvmBuilder,
) -> (String, String, Vec<LlvmInstr>) {
    let pointer = ssa.pointer_type();
    let owner_slot = ssa.new_tmp("slice_c_owner_slot");
    let handle = ssa.new_tmp("slice_c_handle");
    let owner = ssa.new_tmp("slice_c_owner");
    let count = ssa.new_tmp("slice_c_count");
    let data = ssa.new_tmp("slice_c_data");
    let symbol = "@reml_raw_memory_register_c_slice_handle_v1";
    let tag = scalar
        .ffi_descriptor_tag()
        .expect("C array elements use an ABI scalar");
    ssa.register_decl(format!(
        "declare {pointer} {symbol}({pointer}, i64, i64, i32, i32, {pointer})"
    ));
    let field = |result: &String, index| LlvmInstr::ExtractValue {
        result: result.clone(),
        aggregate_ty: INTEGER_SLICE_LLVM_TYPE.into(),
        aggregate: slice.into(),
        index,
    };
    let instructions = vec![
        field(&count, 0),
        field(&data, 1),
        LlvmInstr::Alloca {
            result: owner_slot.clone(),
            ty: pointer.clone(),
        },
        LlvmInstr::Call {
            result: Some(handle.clone()),
            ret_ty: pointer.clone(),
            callee: symbol.into(),
            args: vec![
                (pointer.clone(), data),
                ("i64".into(), count),
                ("i64".into(), length.into()),
                ("i32".into(), tag.to_string()),
                ("i32".into(), unit.to_string()),
                (pointer.clone(), owner_slot.clone()),
            ],
        },
        LlvmInstr::Load {
            result: owner.clone(),
            ty: pointer,
            ptr: owner_slot,
        },
    ];
    (handle, owner, instructions)
}

fn commit_array_updates(
    updates: &[(String, String)],
    completed: String,
    instructions: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    let pointer = ssa.pointer_type();
    let table = ssa.new_tmp("ffi_array_updates");
    let completed_value = ssa.new_tmp("ffi_call_completed");
    let table_type = format!("[{} x {{{pointer}, {pointer}}}]", updates.len());
    instructions.extend([
        LlvmInstr::Alloca { result: table.clone(), ty: table_type.clone() },
        LlvmInstr::Load { result: completed_value.clone(), ty: "i1".into(), ptr: completed },
    ]);
    for (index, (destination, owner)) in updates.iter().enumerate() {
        for (field, value) in [destination, owner].into_iter().enumerate() {
            let slot = ssa.new_tmp("ffi_array_update_field");
            instructions.push(LlvmInstr::Raw(format!(
                "{slot} = getelementptr inbounds {table_type}, ptr {table}, i64 0, i64 {index}, i32 {field}"
            )));
            instructions.push(LlvmInstr::Store { ptr: slot, ty: pointer.clone(), value: value.clone() });
        }
    }
    let symbol = "@reml_raw_memory_commit_c_arrays_v1";
    ssa.register_decl(format!("declare void {symbol}({pointer}, i64, i1 zeroext)"));
    instructions.push(LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: symbol.into(),
        args: vec![
            (pointer, table),
            ("i64".into(), updates.len().to_string()),
            ("i1 zeroext".into(), completed_value),
        ],
    });
}

fn pointer_thunk(
    callee: String,
    return_type: &str,
    c_return_type: String,
    param_types: &[String],
    annotated_args: &[(String, String)],
    external: &ExternLowering<'_>,
    track_completion: bool,
    ssa: &mut LlvmBuilder,
) -> String {
    use super::super::{panic_flow, LlvmBlock, LlvmFunction, LlvmTerminator};

    let id = ssa.module_decls.borrow_mut().next_boundary_id();
    let name = format!("__reml_c_borrow_{id}");
    let pointer = ssa.pointer_type();
    let mut args = annotated_args
        .iter()
        .enumerate()
        .map(|(index, (ty, _))| (ty.clone(), format!("%arg{index}")))
        .collect::<Vec<_>>();
    let mut blocks = Vec::new();
    let mut label = "entry".to_string();
    for (index, parameter) in external.pointer_arguments {
        let index = *index;
        let address = format!("%address{index}");
        let valid = format!("%valid{index}");
        let following = format!("checked{index}");
        if let CParameterType::BorrowedRegion { scalar, row_length, buffer, mutable, from_output, .. } = parameter {
            let slot = format!("%region_slot{index}");
            let alignment = scalar.byte_size().to_string();
            let stride = (scalar.byte_size() * row_length.unwrap_or(1)).to_string();
            let length = args[buffer.length_index].1.clone();
            let handle = if *from_output {
                let claim = "@reml_c_output_buffer_claim_v1";
                ssa.register_decl(format!("declare {pointer} {claim}({pointer}, i64)"));
                let handle = format!("%output_handle{index}");
                let usable = format!("%output_usable{index}");
                let resolved = format!("output_resolved{index}");
                blocks.push(LlvmBlock {
                    label,
                    instrs: vec![
                        LlvmInstr::Call {
                            result: Some(handle.clone()),
                            ret_ty: pointer.clone(),
                            callee: claim.into(),
                            args: vec![
                                (pointer.clone(), args[index].1.clone()),
                                ("i64".into(), length.clone()),
                            ],
                        },
                        LlvmInstr::Icmp {
                            result: usable.clone(),
                            pred: "ne".into(),
                            ty: pointer.clone(),
                            lhs: handle.clone(),
                            rhs: "null".into(),
                        },
                    ],
                    terminator: LlvmTerminator::BrCond {
                        cond: usable,
                        then_bb: resolved.clone(),
                        else_bb: "failed".into(),
                    },
                });
                label = resolved;
                handle
            } else {
                args[index].1.clone()
            };
            let symbol = "@reml_raw_memory_borrow_region_v1";
            ssa.register_decl(format!(
                "declare zeroext i1 {symbol}({pointer}, i64, i64, i64, i32, i32, i1 zeroext, {pointer})"
            ));
            blocks.push(LlvmBlock {
                label,
                instrs: vec![
                    LlvmInstr::Alloca { result: slot.clone(), ty: pointer.clone() },
                    LlvmInstr::Call {
                        result: Some(valid.clone()),
                        ret_ty: "zeroext i1".into(),
                        callee: symbol.into(),
                        args: vec![
                            (pointer.clone(), handle),
                            ("i64".into(), length),
                            ("i64".into(), stride),
                            ("i64".into(), alignment),
                            ("i32".into(), (buffer.unit as u32).to_string()),
                            ("i32".into(), (buffer.empty as u32).to_string()),
                            ("i1 zeroext".into(), u8::from(*mutable).to_string()),
                            (pointer.clone(), slot.clone()),
                        ],
                    },
                    LlvmInstr::Load { result: address.clone(), ty: pointer.clone(), ptr: slot },
                ],
                terminator: LlvmTerminator::BrCond {
                    cond: valid,
                    then_bb: following.clone(),
                    else_bb: "failed".into(),
                },
            });
            args[index].1 = address;
            label = following;
            continue;
        }
        let mut arguments = vec![(pointer.clone(), args[index].1.clone())];
        let symbol = match parameter {
            CParameterType::Borrowed(scalar) => {
                let size = scalar.byte_size().to_string();
                arguments.extend([("i64".into(), size.clone()), ("i64".into(), size)]);
                let symbol = "@reml_raw_memory_borrow_read_handle_v1";
                ssa.register_decl(format!("declare {pointer} {symbol}({pointer}, i64, i64)"));
                symbol
            }
            CParameterType::BorrowedString => {
                let symbol = "@reml_c_string_borrow_v1";
                ssa.register_decl(format!("declare {pointer} {symbol}({pointer})"));
                symbol
            }
            CParameterType::BorrowedStruct(name) | CParameterType::BorrowedStructValue(name) => {
                // 配置を登録できなかった場合はモジュールに公開を止める診断がある。
                let (size, alignment) = ssa
                    .type_mapping
                    .c_struct(name)
                    .map_or((0, 0), |(layout, _)| (layout.value.size, layout.value.alignment));
                let (identity, length) = ssa.intern_string_literal(name);
                arguments.extend([
                    ("i64".into(), size.to_string()),
                    ("i64".into(), alignment.to_string()),
                    (pointer.clone(), identity),
                    ("i64".into(), length.to_string()),
                ]);
                let symbol = "@reml_raw_memory_borrow_c_struct_handle_v1";
                ssa.register_decl(format!(
                    "declare {pointer} {symbol}({pointer}, i64, i64, {pointer}, i64)"
                ));
                symbol
            }
            _ => continue,
        };
        blocks.push(LlvmBlock {
            label,
            instrs: vec![
                LlvmInstr::Call {
                    result: Some(address.clone()),
                    ret_ty: pointer.clone(),
                    callee: symbol.into(),
                    args: arguments,
                },
                LlvmInstr::Icmp {
                    result: valid.clone(),
                    pred: "ne".into(),
                    ty: pointer.clone(),
                    lhs: address.clone(),
                    rhs: "null".into(),
                },
            ],
            terminator: LlvmTerminator::BrCond {
                cond: valid,
                then_bb: following.clone(),
                else_bb: "failed".into(),
            },
        });
        args[index].1 = address;
        label = following;
    }
    let mut calls = Vec::new();
    let managed = prepare_managed_arguments(
        external,
        &mut args,
        &mut label,
        &mut blocks,
        &mut calls,
        ssa,
    );
    let result = external
        .signature
        .ret
        .is_some()
        .then(|| "%result".to_string());
    calls.push(LlvmInstr::Call {
        result: result.clone(),
        ret_ty: c_return_type,
        callee,
        args,
    });
    let callback_call = external.has_borrowed_callback();
    if callback_call {
        let symbol = "@reml_extern_pointer_call_finish_v2";
        ssa.register_decl(format!(
            "declare {pointer} {symbol}({pointer}, {pointer}, {pointer})"
        ));
        let (address, release) = if let Some(owner) = external.owned {
            let destructor = format!("@{}", sanitize_llvm_ident(&owner.destructor));
            ssa.register_decl(format!("declare void {destructor}({pointer})"));
            (result.clone().expect("所有ポインタの戻り値"), destructor)
        } else {
            ("null".into(), "null".into())
        };
        calls.push(LlvmInstr::Call {
            result: Some("%callback_error".into()),
            ret_ty: pointer.clone(),
            callee: symbol.into(),
            args: vec![
                (pointer.clone(), "%foreign_prepared".into()),
                (pointer.clone(), address),
                (pointer.clone(), release),
            ],
        });
        calls.push(LlvmInstr::Icmp {
            result: "%callback_succeeded".into(),
            pred: "eq".into(),
            ty: pointer.clone(),
            lhs: "%callback_error".into(),
            rhs: "null".into(),
        });
        blocks.push(LlvmBlock {
            label,
            instrs: std::mem::take(&mut calls),
            terminator: LlvmTerminator::BrCond {
                cond: "%callback_succeeded".into(),
                then_bb: "callback_ok".into(),
                else_bb: "callback_err".into(),
            },
        });
        blocks.push(LlvmBlock {
            label: "callback_err".into(),
            instrs: Vec::new(),
            terminator: LlvmTerminator::ExplicitReturn(Some(format!("{pointer} %callback_error"))),
        });
        label = "callback_ok".into();
    } else if managed {
        let symbol = "@reml_extern_pointer_call_finish_v1";
        ssa.register_decl(format!("declare void {symbol}({pointer})"));
        calls.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: symbol.into(),
            args: vec![(pointer.clone(), "%foreign_prepared".into())],
        });
    }
    let before_return_check = (callback_call
        && (external.checked_function_pointer_result || external.owned.is_some()))
    .then(|| panic_flow::generation(ssa, &mut calls));
    if external.checked_function_pointer_result {
        let symbol = "@reml_extern_function_pointer_check_v1";
        ssa.register_decl(format!("declare void {symbol}({pointer})"));
        calls.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: symbol.into(),
            args: vec![(
                pointer.clone(),
                result.clone().expect("C 関数ポインタの戻り値"),
            )],
        });
    }
    let mut result = if let Some(owner) = external.owned {
        let destructor = format!("@{}", sanitize_llvm_ident(&owner.destructor));
        ssa.register_decl(format!("declare void {destructor}({pointer})"));
        let (domain, len) = ssa.intern_string_literal(&owner.allocator_domain);
        let mut arguments = vec![
            (pointer.clone(), result.expect("所有ポインタの戻り値")),
            (pointer.clone(), destructor),
        ];
        let symbol = match &owner.pointee {
            CForeignPointee::Scalar(_) => {
                arguments.extend([
                    ("i64".into(), owner.pointee.alignment().to_string()),
                    (pointer.clone(), domain),
                    ("i64".into(), len.to_string()),
                ]);
                "reml_extern_owned_pointer_adopt_v2"
            }
            CForeignPointee::Opaque(name) => {
                let (identity, identity_len) = ssa.intern_string_literal(name);
                arguments.extend([
                    (pointer.clone(), domain),
                    ("i64".into(), len.to_string()),
                    (pointer.clone(), identity),
                    ("i64".into(), identity_len.to_string()),
                ]);
                "reml_extern_owned_opaque_pointer_adopt_v1"
            }
        };
        arguments.push(("i64".into(), u8::from(owner.mutable).to_string()));
        register_direct_call_decl(ssa, symbol, &pointer, &arguments);
        calls.push(LlvmInstr::Call {
            result: Some("%owner".into()),
            ret_ty: pointer.clone(),
            callee: format!("@{symbol}"),
            args: arguments,
        });
        Some("%owner".into())
    } else {
        result
    };
    if let Some(before) = before_return_check {
        let failed = panic_flow::changed(before, ssa, &mut calls);
        blocks.push(LlvmBlock {
            label,
            instrs: std::mem::take(&mut calls),
            terminator: LlvmTerminator::BrCond {
                cond: failed,
                then_bb: "failed".into(),
                else_bb: "return_ok".into(),
            },
        });
        label = "return_ok".into();
    }
    if callback_call {
        let payload = if let (Some(operand), Some(ty)) = (result, &external.signature.ret) {
            let token = match ty {
                RemlType::I8 => Some("i8"),
                RemlType::I16 => Some("i16"),
                RemlType::I32 => Some("i32"),
                RemlType::I64 => Some("i64"),
                RemlType::U8 => Some("u8"),
                RemlType::U16 => Some("u16"),
                RemlType::U32 => Some("u32"),
                RemlType::U64 => Some("u64"),
                _ => None,
            };
            let value = EmittedValue {
                ty: ssa.type_mapping.layout_of(ty).description,
                operand,
                instrs: Vec::new(),
            };
            let boxed = if let Some(address) = external.address_result {
                super::super::c_structs::box_pointer(value, address.nullable, ssa)
            } else {
                ensure_typed_call_arg_pointer(value, token, ssa)
            };
            calls.extend(boxed.instrs);
            boxed.operand
        } else {
            "null".into()
        };
        let symbol = "@reml_result_ok_payload";
        ssa.register_decl(format!("declare {pointer} {symbol}({pointer})"));
        calls.push(LlvmInstr::Call {
            result: Some("%callback_result".into()),
            ret_ty: pointer.clone(),
            callee: symbol.into(),
            args: vec![(pointer.clone(), payload)],
        });
        result = Some("%callback_result".into());
    }
    if track_completion {
        calls.push(LlvmInstr::Store {
            ptr: "%completed".into(), ty: "i1".into(), value: "1".into(),
        });
    }
    blocks.push(LlvmBlock {
        label,
        instrs: calls,
        terminator: LlvmTerminator::ExplicitReturn(
            result.map(|value| format!("{return_type} {value}")),
        ),
    });
    if !external.pointer_arguments.is_empty() {
        blocks.push(LlvmBlock {
            label: "failed".into(),
            instrs: Vec::new(),
            terminator: panic_flow::placeholder(return_type),
        });
    }
    ssa.push_inline_lambda_function(LlvmFunction {
        name: name.clone(),
        params: param_types
            .iter()
            .enumerate()
            .map(|(index, ty)| format!("{ty} %arg{index}"))
            .chain(track_completion.then(|| format!("{pointer} %completed")))
            .collect(),
        ret: return_type.into(),
        attributes: Vec::new(),
        blocks,
    });
    format!("@{name}")
}

fn prepare_managed_arguments(
    external: &ExternLowering<'_>,
    args: &mut [(String, String)],
    label: &mut String,
    blocks: &mut Vec<super::super::LlvmBlock>,
    calls: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> bool {
    use super::super::{LlvmBlock, LlvmTerminator};

    let managed = external
        .pointer_arguments
        .iter()
        .filter(|(_, ty)| {
            matches!(
                ty,
                CParameterType::BorrowedForeign(_)
                    | CParameterType::BorrowedOpaque { .. }
                    | CParameterType::Transferred(_)
                    | CParameterType::BorrowedCallback(_)
                    | CParameterType::RetainedCallback
            )
        })
        .collect::<Vec<_>>();
    if managed.is_empty() {
        return false;
    }

    let pointer = ssa.pointer_type();
    let scope = "%foreign_call";
    let prepared = "%foreign_prepared";
    let new = "@reml_extern_pointer_call_new_v1";
    let prepare = "@reml_extern_pointer_call_prepare_v1";
    let address = "@reml_extern_pointer_call_address_v1";
    ssa.register_decl(format!("declare {pointer} {new}()"));
    ssa.register_decl(format!("declare {pointer} {prepare}({pointer})"));
    ssa.register_decl(format!("declare {pointer} {address}({pointer}, i64)"));
    let mut instrs = vec![LlvmInstr::Call {
        result: Some(scope.into()),
        ret_ty: pointer.clone(),
        callee: new.into(),
        args: vec![],
    }];
    for (position, &(index, ref parameter)) in managed.into_iter().enumerate() {
        let mut parameters = vec![
            (pointer.clone(), scope.into()),
            (pointer.clone(), args[index].1.clone()),
        ];
        let add = match parameter {
            CParameterType::RetainedCallback => "reml_extern_pointer_call_add_retained_callback_v1",
            CParameterType::BorrowedCallback(signature) => {
                parameters.extend(callback_tags(signature, ssa));
                "reml_extern_pointer_call_add_callback_v1"
            }
            CParameterType::BorrowedForeign(layout) => {
                parameters.extend([
                    ("i64".into(), layout.byte_size().to_string()),
                    (pointer.clone(), "null".into()),
                    (pointer.clone(), "null".into()),
                    ("i64".into(), "0".into()),
                    ("i64".into(), "0".into()),
                ]);
                "reml_extern_pointer_call_add_v1"
            }
            CParameterType::BorrowedOpaque { identity, mutable } => {
                let (name, len) = ssa.intern_string_literal(identity);
                parameters.extend([
                    (pointer.clone(), name),
                    ("i64".into(), len.to_string()),
                    (pointer.clone(), "null".into()),
                    (pointer.clone(), "null".into()),
                    ("i64".into(), "0".into()),
                    ("i64".into(), u8::from(*mutable).to_string()),
                ]);
                "reml_extern_pointer_call_add_opaque_v1"
            }
            CParameterType::Transferred(contract) => {
                let release = format!("@{}", sanitize_llvm_ident(&contract.destructor));
                ssa.register_decl(format!("declare void {release}({pointer})"));
                let (domain, len) = ssa.intern_string_literal(&contract.allocator_domain);
                let symbol = match &contract.pointee {
                    CForeignPointee::Scalar(_) => {
                        parameters.push(("i64".into(), contract.pointee.alignment().to_string()));
                        "reml_extern_pointer_call_add_v1"
                    }
                    CForeignPointee::Opaque(name) => {
                        let (identity, size) = ssa.intern_string_literal(name);
                        parameters.extend([
                            (pointer.clone(), identity),
                            ("i64".into(), size.to_string()),
                        ]);
                        "reml_extern_pointer_call_add_opaque_v1"
                    }
                };
                parameters.extend([
                    (pointer.clone(), release),
                    (pointer.clone(), domain),
                    ("i64".into(), len.to_string()),
                    ("i64".into(), u8::from(contract.mutable).to_string()),
                ]);
                symbol
            }
            _ => unreachable!("管理対象の C 引数"),
        };
        register_direct_call_decl(ssa, add, "void", &parameters);
        instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: format!("@{add}"),
            args: parameters,
        });
        let result = format!("%foreign_address{index}");
        calls.push(LlvmInstr::Call {
            result: Some(result.clone()),
            ret_ty: pointer.clone(),
            callee: address.into(),
            args: vec![
                (pointer.clone(), prepared.into()),
                ("i64".into(), position.to_string()),
            ],
        });
        args[index].1 = result;
    }
    instrs.extend([
        LlvmInstr::Call {
            result: Some(prepared.into()),
            ret_ty: pointer.clone(),
            callee: prepare.into(),
            args: vec![(pointer.clone(), scope.into())],
        },
        LlvmInstr::Icmp {
            result: "%foreign_valid".into(),
            pred: "ne".into(),
            ty: pointer,
            lhs: prepared.into(),
            rhs: "null".into(),
        },
    ]);
    blocks.push(LlvmBlock {
        label: std::mem::replace(label, "foreign_ready".into()),
        instrs,
        terminator: LlvmTerminator::BrCond {
            cond: "%foreign_valid".into(),
            then_bb: label.clone(),
            else_bb: "failed".into(),
        },
    });
    true
}

fn resolve_direct_callee(
    std_api_id: Option<StdApiId>,
    callee: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> Option<String> {
    std_api_id
        .and_then(builtin_api_routes::resolve_direct_symbol)
        .map(str::to_owned)
        .or_else(|| {
            expr_map.get(callee).and_then(|expr| {
                if let Some(std_api_id) = expr.std_api_id {
                    return builtin_api_routes::resolve_direct_symbol(std_api_id)
                        .map(str::to_owned);
                }
                match &expr.kind {
                    MirExprKind::Identifier { summary } => extract_local_name_from_summary(summary)
                        .and_then(|name| {
                            if let Some(symbol) =
                                reml_contracts::stdlib::v3::official_locale_direct_symbol(&name)
                            {
                                return Some(symbol.to_string());
                            }
                            if let Some(symbol) =
                                reml_contracts::stdlib::v3::official_time_direct_symbol(&name)
                            {
                                return Some(symbol.to_string());
                            }
                            if let Some(symbol) =
                                reml_contracts::stdlib::v3::official_math_direct_symbol(&name)
                            {
                                return Some(symbol.to_string());
                            }
                            if let Some(symbol) =
                                reml_contracts::stdlib::v3::official_net_direct_symbol(&name)
                            {
                                return Some(symbol.to_string());
                            }
                            if let Some(symbol) =
                                reml_contracts::stdlib::v3::official_observe_direct_symbol(&name)
                            {
                                return Some(symbol.to_string());
                            }
                            if let Some(symbol) =
                                reml_contracts::stdlib::v3::official_parse_direct_symbol(&name)
                            {
                                return Some(symbol.to_string());
                            }
                            if let Some(symbol) =
                                reml_contracts::stdlib::v3::official_testing_direct_symbol(&name)
                            {
                                return Some(symbol.to_string());
                            }
                            if let Some(symbol) =
                                reml_contracts::stdlib::v3::official_text_direct_symbol(&name)
                            {
                                return Some(symbol.to_string());
                            }
                            if ssa.resolve_local(&name).is_some()
                                || ssa.resolve_param(&name).is_some()
                                || ssa.resolve_module_binding(&name).is_some()
                            {
                                None
                            } else {
                                Some(name)
                            }
                        }),
                    _ => None,
                }
            })
        })
}

pub(in crate::codegen) fn operand_to_evaluate(
    callee: MirExprId,
    std_api_id: Option<StdApiId>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> Option<MirExprId> {
    if expr_map.get(&callee).is_some_and(|expr| {
        matches!(expr.kind, MirExprKind::ExternCallee { aggregate: Some(_), .. })
    }) || extern_signature(callee, expr_map).is_some()
        || resolve_builtin_call_kind(callee, expr_map).is_some()
        || resolve_direct_callee(std_api_id, &callee, expr_map, ssa).is_some()
    {
        return None;
    }
    if let Some(MirExpr {
        kind: MirExprKind::FieldAccess { target, .. },
        ..
    }) = expr_map.get(&callee).copied()
    {
        // Evaluate the receiver once for both method calls and field closures.
        return Some(*target);
    }
    Some(callee)
}

fn direct(
    name: String,
    expr: &MirExpr,
    callee: &MirExprId,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let ty = &expr.ty;
    let mut call_name = name;
    if call_name == "embedded_dsl"
        && expr_map
            .get(callee)
            .is_some_and(|callee| is_embedded_dsl_function_type(&callee.ty))
    {
        let pointer_type = ssa.pointer_type();
        ssa.record_recovery_error(
            "backend.lowering.unsupported_embedded_dsl_aot",
            "connected embedded_dsl AOT provider",
            &call_name,
            "embedded_dsl / EmbeddedNode の Reml AOT lowering は未接続です",
        );
        return EmittedValue {
            ty: pointer_type,
            operand: "null".into(),
            instrs: vec![LlvmInstr::Comment(
                "unsupported embedded_dsl AOT provider call".into(),
            )],
        };
    }
    call_name = normalize_direct_name(call_name, ssa);
    let propagating_try_fold =
        ssa.record_panic_checkpoint && call_name == "reml_std_collections_iter_try_fold";
    let propagating_runtime = if ssa.record_panic_checkpoint {
        match call_name.as_str() {
            "reml_std_collections_iter_collect_list" => Some("reml_iter_collect_list_propagating"),
            "reml_std_collections_list_from_iter" => Some("reml_std_collections_list_from_iter"),
            "reml_std_collections_iter_collect_set" => Some("reml_iter_collect_set_propagating"),
            "reml_std_collections_iter_collect_map" => Some("reml_iter_collect_map_propagating"),
            "reml_std_collections_iter_collect_table_v2" => {
                Some("reml_iter_collect_table_propagating_v2")
            }
            "reml_std_text_string_slice_v1" => Some("reml_text_scalar_slice_propagating"),
            "reml_std_text_string_slice_from_v1" => Some("reml_text_scalar_slice_from_propagating"),
            _ => propagating_io_symbol(&call_name),
        }
    } else {
        None
    };
    if propagating_try_fold {
        call_name = "reml_iter_try_fold_propagating".into();
    }
    if let Some(value) = emit_box_owned_call(&call_name, args, ty, expr_map, ssa) {
        return value;
    }
    if let Some(binding_name) = module_binding_name_from_function(&call_name) {
        if let Some(binding) = ssa.resolve_module_binding(&binding_name) {
            if binding.assigned && ssa.current_function_name() != "__reml_module_init" {
                if let Some(value) = module_binding::read(&binding_name, ssa) {
                    return value;
                }
            }
            call_name = module_binding_cached_function_name(&binding_name);
        }
    }
    if call_name == "Some" {
        if let Some(value) = try_some(args, expr_map, ssa) {
            return value;
        }
    }
    if ssa.is_user_ctor(&call_name) {
        return user_constructor(&call_name, args, expr_map, ssa);
    }
    let is_result_ctor = matches!(call_name.as_str(), "Ok" | "Err")
        || call_name.ends_with(".Ok")
        || call_name.ends_with(".Err");
    if is_result_ctor {
        return result_constructor(&call_name, args, expr_map, ssa);
    }
    if uses_wasm_log_host_unavailable(&call_name, ssa) {
        let mut instrs = Vec::new();
        for arg in args {
            let value = emit_value_expr(*arg, expr_map, ssa);
            instrs.extend(value.instrs);
            instrs.extend(release_borrowed_call_temporary(
                *arg,
                &value.operand,
                expr_map,
                ssa,
            ));
        }
        return emit_wasm_log_host_unavailable(instrs, ssa);
    }
    let deferred = match ssa.factory_layouts.get(&expr.id) {
        Some(MirFactoryLayout::Deferred { slots }) => slots.clone(),
        _ => Vec::new(),
    };
    let instance = expr_map
        .get(callee)
        .filter(|_| deferred.is_empty())
        .and_then(|callee| ssa.select_direct_generic_instance(&call_name, &callee.ty, args.len()));
    // 型ごとの複製は別の名前になるので、複製を選ぶ前に調べる。
    let borrows_resource = is_binary_io_function(&call_name);
    if let Some(instance) = &instance {
        call_name.clone_from(&instance.name);
    }
    if !ssa.is_wasm_target() {
        let is_signed_int = |token: &str| matches!(token.trim(), "Int" | "int" | "i64" | "I64");
        let is_float64 = |token: &str| matches!(token.trim(), "Float" | "float" | "f64" | "F64");
        if call_name == "reml_buffer_get_checked_v1" && args.len() == 2 {
            if is_signed_int(ty) {
                call_name = "reml_buffer_get_i64_checked_v1".into();
            } else if is_float64(ty) {
                call_name = "reml_buffer_get_f64_checked_v1".into();
            }
        } else if call_name == "reml_buffer_set_checked_v1" && args.len() == 3 {
            if let Some(arg) = args.get(2).and_then(|id| expr_map.get(id)) {
                if is_signed_int(&arg.ty) {
                    call_name = "reml_buffer_set_i64_checked_v1".into();
                } else if is_float64(&arg.ty) {
                    call_name = "reml_buffer_set_f64_checked_v1".into();
                }
            }
        } else if call_name == "reml_buffer_push_checked_v1" && args.len() == 2 {
            if let Some(arg) = args.get(1).and_then(|id| expr_map.get(id)) {
                if is_signed_int(&arg.ty) {
                    call_name = "reml_buffer_push_i64_checked_v1".into();
                } else if is_float64(&arg.ty) {
                    call_name = "reml_buffer_push_f64_checked_v1".into();
                }
            }
        }
    }
    let mut abi = direct_abi(&call_name, ssa);
    abi.borrows_resource = borrows_resource;
    let wasm_observe = wasm_log_builder_symbol(&call_name, ssa);
    if wasm_observe.is_some() {
        abi.boundary_plan = None;
        abi.is_authored_provider = false;
    }
    if let Some(instance) = &instance {
        abi.param_types = Some(instance.params.clone());
        abi.param_type_tokens = Some(instance.param_type_tokens.clone());
    }
    let DirectArguments {
        mut instrs,
        mut call_args,
        mut borrowed_temporaries,
    } = prepare_direct_arguments(&call_name, args, &abi, expr_map, ssa);
    if wasm_observe.is_some() {
        wasm_log_builder_arguments(&mut call_args, &mut instrs, ssa);
    }
    let generic_layout_bundle = append_direct_hidden_arguments(
        &call_name,
        expr_map.get(callee).map(|expr| expr.ty.as_str()),
        ty,
        args,
        &deferred,
        expr_map,
        &mut instrs,
        &mut call_args,
        ssa,
    );
    let mut return_abi = direct_return_abi(&call_name, ty, ssa);
    let generated_call = instance.is_some()
        || ssa.has_function_name(&call_name)
        || call_name.starts_with("__reml_module_binding_cached__");
    if let Some(instance) = instance {
        return_abi.ret_ty = instance.result;
    }
    let mut callee = if let Some(guest_symbol) = wasm_observe {
        guest_symbol
    } else {
        propagating_runtime.unwrap_or(&call_name)
    };
    if let Some(symbol) = append_collection_key_args(callee, ty, &mut instrs, &mut call_args, ssa) {
        callee = symbol;
    }
    if matches!(
        callee,
        "reml_std_platform_system_env_set_env_v1" | "reml_std_platform_system_env_remove_env"
    ) {
        emit_env_mutation_callsite(expr.id, None, &mut instrs, ssa);
    }
    let result = invoke_direct(
        callee,
        &return_abi,
        call_args,
        generic_layout_bundle,
        &mut instrs,
        ssa,
    );
    if callee == "reml_std_io_buffered_with_reader_v3" {
        // ネイティブ呼び出しがReaderを返却値に保持した後、元の所有スロットを解放する。
        let owner = args.first().and_then(|id| {
            let argument = expr_map.get(id)?;
            let MirExprKind::Identifier { summary } = &argument.kind else {
                return None;
            };
            let span = argument.span.as_ref()?;
            let ident: serde_json::Value = serde_json::from_str(summary).ok()?;
            let ident_span = ident.get("span")?;
            // ニュータイプの構築式が識別子へ簡約された場合は、既存の所有者を保持する。
            if ident_span.get("start")?.as_u64()? != u64::from(span.start)
                || ident_span.get("end")?.as_u64()? != u64::from(span.end)
            {
                return None;
            }
            ssa.resolve_local(ident.get("name")?.as_str()?)
        });
        if let Some(owner) = owner {
            instrs.extend(super::super::effect_defer::release_passed_io_owner(
                owner.ptr, ssa,
            ));
        }
    }
    let invalid_result_message =
        panic_flow::null_result_failure_message(&call_name).filter(|_| ssa.record_panic_checkpoint);
    if let Some(message) = invalid_result_message {
        panic_flow::raise_on_null_result(&result, message, &mut instrs, ssa);
    }
    if ssa.record_panic_checkpoint
        && (generated_call
            || propagating_try_fold
            || propagating_runtime.is_some()
            || panic_flow::resource_callback_can_panic(&call_name)
            || matches!(
                call_name.as_str(),
                "reml_std_concurrency_task_first_ok_v1"
                    | "reml_std_concurrency_task_race_v2"
                    | "reml_std_concurrency_task_sleep_v1"
                    | "reml_std_concurrency_task_spawn_supervised"
                    | "reml_std_concurrency_task_task_scope_spawn"
                    | "reml_std_concurrency_task_timeout_v2"
                    | "std_u002Emath_u002Eclamp"
            )
            || invalid_result_message.is_some())
    {
        release_direct_temporaries(
            std::mem::take(&mut borrowed_temporaries),
            expr_map,
            &mut instrs,
            ssa,
        );
        ssa.panic_checkpoint = Some(instrs.len());
    }
    let result = if wasm_observe.is_some() {
        result
    } else {
        convert_direct_result(&call_name, ty, result, &abi, &mut instrs, ssa)
    };
    let view = prepare_direct_result_view(&call_name, ty, result, &return_abi, &mut instrs, ssa);
    if storage_loans::is_projection(expr) {
        storage_loans::register_projection(&view.result, &mut instrs, ssa);
    }
    release_direct_temporaries(borrowed_temporaries, expr_map, &mut instrs, ssa);
    let value = finish_direct_result(return_abi, view, instrs, ssa);
    // A trait method selected in a generic body returns a concrete `i32` or `char`,
    // while the call has the type variable. Only the callee knows which box to use.
    if value.ty == "i32" && map_type_token_to_llvm(ty, ssa).as_deref() != Some("i32") {
        let source_ty = ssa
            .function_return_source_type(&call_name)
            .map(str::to_owned);
        return ensure_typed_call_arg_pointer(value, source_ty.as_deref(), ssa);
    }
    value
}

fn emit_env_mutation_callsite(
    id: MirExprId,
    closure: Option<String>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    if ssa.is_wasm_target() {
        return;
    }
    let Some((file, line, column)) = ssa.source_location(id) else {
        return;
    };
    let (file, file_instrs) = emit_string_literal_ptr(&file.to_owned(), ssa);
    instrs.extend(file_instrs);
    let ptr = ssa.pointer_type();
    let callee = if closure.is_some() {
        let symbol = "@reml_platform_env_mutation_indirect_callsite";
        ssa.register_decl(format!("declare void {symbol}({ptr}, {ptr}, i32, i32)"));
        symbol
    } else {
        let symbol = "@reml_platform_env_mutation_callsite";
        ssa.register_decl(format!("declare void {symbol}({ptr}, i32, i32)"));
        symbol
    };
    let args = closure
        .into_iter()
        .map(|closure| (ptr.clone(), closure))
        .chain([
            (ptr.clone(), file),
            ("i32".into(), line.to_string()),
            ("i32".into(), column.to_string()),
        ])
        .collect();
    instrs.push(LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: callee.into(),
        args,
    });
}

fn indirect(
    expr: &MirExpr,
    callee: &MirExprId,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let ty = &expr.ty;
    let parse_do_bind_call = is_parse_do_bind_call(*callee, expr_map, ssa);
    let (callee_operand, instrs) = prepare_indirect_callee(callee, expr_map, ssa);
    let parameter_tokens = expr_map
        .get(callee)
        .and_then(|callee| function_parameter_type_tokens(&callee.ty));
    if let Some(signature) = indirect_signature(expr, callee, args, parse_do_bind_call, expr_map, ssa)
    {
        return typed_indirect(
            &signature,
            (*callee, &callee_operand),
            args,
            expr_map,
            instrs,
            ssa,
        );
    }
    let IndirectArguments {
        mut arg_values,
        borrowed_temporaries,
        owned_indices,
        lent_locals,
        mut instrs,
    } = prepare_indirect_arguments(args, parameter_tokens.as_deref(), expr_map, instrs, ssa);
    let mut ownership_table = String::new();
    if !owned_indices.is_empty() {
        let table = emit_argument_ownership(args.len(), &owned_indices, ssa);
        ownership_table.clone_from(&table.operand);
        arg_values.push(table);
    }
    let (args_ptr, args_instrs) = emit_call_args_ptr(arg_values, ssa);
    instrs.extend(args_instrs);
    if matches!(args.len(), 1 | 2) {
        emit_env_mutation_callsite(expr.id, Some(callee_operand.clone()), &mut instrs, ssa);
    }
    let expected_ret_ty = map_type_token_to_llvm(ty, ssa)
        .unwrap_or_else(|| infer_call_return_type(*callee, expr_map, ssa));
    let result = ssa.new_tmp("call");
    let invocation_types = ssa.callable_layout_types(expr.id).to_vec();
    let layouts = emit_layout_bundle(
        &invocation_types
            .iter()
            .map(|ty| Some(ty.as_str()))
            .collect::<Vec<_>>(),
        &vec![false; invocation_types.len()],
        "多相関数値の呼び出し",
        LayoutBundleUse::Invocation,
        ssa,
    );
    let mut call_args = vec![
        (ssa.pointer_type(), callee_operand.clone()),
        ("i64".into(), args.len().to_string()),
        (ssa.pointer_type(), args_ptr),
    ];
    let layout_operand = layouts.map(|value| {
        instrs.extend(value.instrs);
        call_args.push((value.ty, value.operand.clone()));
        value.operand
    });
    let symbol = if !owned_indices.is_empty() {
        if layout_operand.is_none() {
            call_args.push((ssa.pointer_type(), "null".into()));
        }
        call_args.push(("i1".into(), ssa.record_panic_checkpoint.to_string()));
        let symbol = "@reml_call_with_owned_args_v1";
        ssa.register_decl(format!("declare ptr {symbol}(ptr, i64, ptr, ptr, i1)"));
        symbol
    } else if layout_operand.is_some() {
        let symbol = if ssa.record_panic_checkpoint {
            "@reml_call_with_layouts_propagating_v1"
        } else {
            "@reml_call_with_layouts_v1"
        };
        ssa.register_decl(format!("declare ptr {symbol}(ptr, i64, ptr, ptr)"));
        symbol
    } else if ssa.record_panic_checkpoint {
        let symbol = "@reml_call_propagating";
        ssa.register_decl(format!("declare ptr {symbol}(ptr, i64, ptr)"));
        symbol
    } else {
        register_call_decl(ssa);
        INTRINSIC_CALL
    };
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: symbol.into(),
        args: call_args,
    });
    if let Some(operand) = layout_operand {
        register_refcount_decls(ssa);
        instrs.push(release_inline_arc(operand, ssa));
    }
    for (index, slot) in lent_locals {
        release_taken_local(&ownership_table, (index, args.len()), slot, &mut instrs, ssa);
    }
    release_indirect_temporaries(
        borrowed_temporaries,
        (*callee, &callee_operand),
        expr_map,
        &mut instrs,
        ssa,
    );
    if ssa.record_panic_checkpoint {
        ssa.panic_checkpoint = Some(instrs.len());
    }
    let typed_closure = expr_map
        .get(callee)
        .is_some_and(|expr| is_closure_type_token(&expr.ty));
    finish_indirect_result(
        parse_do_bind_call,
        typed_closure.then_some(ty),
        expected_ret_ty,
        result,
        instrs,
        ssa,
    )
}

/// Returns the signature of a call that can pass its arguments and result without boxing them.
fn indirect_signature(
    expr: &MirExpr,
    callee: &MirExprId,
    args: &[MirExprId],
    parse_do_bind_call: bool,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> Option<typed_closure::Signature> {
    // The caller has to check for a panic, because the typed entry only returns a placeholder.
    if !ssa.record_panic_checkpoint
        || parse_do_bind_call
        || !ssa.callable_layout_types(expr.id).is_empty()
    {
        return None;
    }
    let callee = expr_map.get(callee)?;
    let signature = typed_closure::Signature::from_type_token(&callee.ty, ssa)?;
    (function_parameter_type_tokens(&callee.ty)?.len() == args.len()
        && map_type_token_to_llvm(&expr.ty, ssa).as_deref() == Some(signature.result_type()))
    .then_some(signature)
}

fn typed_indirect(
    signature: &typed_closure::Signature,
    (callee, callee_operand): (MirExprId, &str),
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    mut instrs: Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let mut values = Vec::new();
    let mut boxed = Vec::new();
    for arg in args {
        let mut value = emit_value_expr(*arg, expr_map, ssa);
        instrs.append(&mut value.instrs);
        if value.ty == ssa.pointer_type() {
            boxed.push((*arg, value.operand.clone(), false));
        }
        values.push(value);
    }
    let result = typed_closure::call(callee_operand, values, signature, &mut instrs, ssa);
    release_indirect_temporaries(boxed, (callee, callee_operand), expr_map, &mut instrs, ssa);
    ssa.panic_checkpoint = Some(instrs.len());
    EmittedValue { instrs, ..result }
}

fn normalize_direct_name(mut call_name: String, ssa: &LlvmBuilder) -> String {
    if call_name == "reml_std_io_buffered_with_reader_v2" {
        call_name = "reml_std_io_buffered_with_reader_v3".into();
    }
    if let Some(mapped) = resolve_dot_call_name(&call_name, ssa) {
        call_name = mapped;
    }
    if let Some(symbol) = reml_contracts::stdlib::v3::official_locale_direct_symbol(&call_name) {
        call_name = symbol.to_string();
    }
    if let Some(symbol) = reml_contracts::stdlib::v3::official_time_direct_symbol(&call_name) {
        call_name = symbol.to_string();
    }
    if let Some(symbol) = reml_contracts::stdlib::v3::official_math_direct_symbol(&call_name) {
        call_name = symbol.to_string();
    }
    if let Some(symbol) = reml_contracts::stdlib::v3::official_net_direct_symbol(&call_name) {
        call_name = symbol.to_string();
    }
    if let Some(symbol) = reml_contracts::stdlib::v3::official_observe_direct_symbol(&call_name) {
        call_name = symbol.to_string();
    }
    if let Some(symbol) = reml_contracts::stdlib::v3::official_parse_direct_symbol(&call_name) {
        call_name = symbol.to_string();
    }
    if let Some(symbol) = reml_contracts::stdlib::v3::official_testing_direct_symbol(&call_name) {
        call_name = symbol.to_string();
    }
    if let Some(symbol) = reml_contracts::stdlib::v3::official_text_direct_symbol(&call_name) {
        call_name = symbol.to_string();
    }
    if let Some(symbol) = reml_contracts::stdlib::v3::profile_gpu_gui_direct_symbol(&call_name) {
        call_name = symbol.to_string();
    }
    if let Some(symbol) = reml_contracts::stdlib::v3::profile_net_direct_symbol(&call_name) {
        call_name = symbol.to_string();
    }
    if let Some(symbol) = reml_contracts::stdlib::v3::profile_service_direct_symbol(&call_name) {
        call_name = symbol.to_string();
    }
    if let Some(symbol) = reml_contracts::stdlib::v3::profile_system_direct_symbol(&call_name) {
        call_name = symbol.to_string();
    }
    call_name
}

pub(in crate::codegen) fn try_some(
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    let arg = *args.first()?;
    let mut value = emit_value_expr(arg, expr_map, ssa);
    let source_ty = expr_map.get(&arg).map(|expr| expr.ty.as_str());
    if value.ty == C_ADDRESS_LLVM_TYPE {
        // 番地は null にならないため、`Some` は型だけを変える。
        return Some(super::super::c_structs::from_native(value, true));
    }
    let pointer_type = ssa.pointer_type();
    if !move_sync_component(arg, &mut value, expr_map, ssa)
        && value.ty == pointer_type
        && expr_binding_requires_managed_retain(arg, expr_map, ssa)
    {
        register_refcount_decls(ssa);
        value.instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: "@inc_ref".into(),
            args: vec![(pointer_type.clone(), value.operand.clone())],
        });
    }
    let cleanup = if value.ty == ssa.string_type() {
        release_borrowed_call_temporary(arg, &value.operand, expr_map, ssa)
    } else {
        Vec::new()
    };
    let mut boxed = ensure_typed_call_arg_pointer(value, source_ty, ssa);
    boxed.instrs.extend(cleanup);
    // List.empty() のように null で表される値も Some の中では保持する。
    Some(emit_native_option_some(boxed, ssa))
}

fn constructor_payload(
    call_name: &str,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> (EmittedValue, bool, Vec<LlvmInstr>) {
    let mut release_payload = false;
    let mut cleanup = Vec::new();
    let payload = match args.len() {
        0 => EmittedValue {
            ty: ssa.pointer_type(),
            operand: "null".into(),
            instrs: vec![LlvmInstr::Comment(format!(
                "ctor {call_name} payload -> null"
            ))],
        },
        1 => {
            let mut value = emit_value_expr(args[0], expr_map, ssa);
            cleanup = if super::super::move_aggregate_component(args[0], &mut value, expr_map, ssa)
            {
                vec![release_inline_arc(value.operand.clone(), ssa)]
            } else {
                release_borrowed_call_temporary(args[0], &value.operand, expr_map, ssa)
            };
            release_payload = value.ty != ssa.pointer_type();
            let ty = expr_map.get(&args[0]).map(|expr| expr.ty.as_str());
            if let Some(aggregate) = inline_aggregate::of_value(&value, ty, &ssa.type_mapping) {
                aggregate.box_value(value, ssa)
            } else {
                let value = normalize_boxed_number(value, ty, ssa);
                let value = box_typed_scalar(value, ty, ssa);
                ensure_tuple_element_pointer(value, ssa)
            }
        }
        _ => {
            release_payload = true;
            emit_typed_tuple(args, expr_map, ssa)
        }
    };
    (payload, release_payload, cleanup)
}

fn user_constructor(
    call_name: &str,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let (payload, release_payload, cleanup) = constructor_payload(call_name, args, expr_map, ssa);
    let mut instrs = payload.instrs;
    let result = ssa.new_tmp("ctor_call");
    instrs.push(LlvmInstr::Call {
        result: Some(result.clone()),
        ret_ty: ssa.pointer_type(),
        callee: format!("@{}", sanitize_llvm_ident(call_name)),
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
    instrs.extend(cleanup);
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

fn result_constructor(
    call_name: &str,
    args: &[MirExprId],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let (payload, boxed_payload, cleanup) = constructor_payload(call_name, args, expr_map, ssa);
    let payload_operand = payload.operand.clone();
    let mut instrs = payload.instrs;
    // `reml_adt_new` retains the payload. Retaining the existing binding as well would
    // leave an extra owner when returning a resource from the scope.
    let result = ssa.new_tmp("result_ctor");
    let tag = if call_name == "Err" || call_name.ends_with(".Err") {
        1
    } else {
        0
    };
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
            (ssa.pointer_type(), payload_operand.clone()),
        ],
    });
    if boxed_payload {
        instrs.push(release_inline_arc(payload_operand, ssa));
    }
    instrs.extend(cleanup);
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: result,
        instrs,
    }
}

fn direct_parameter_types(call_name: &str, ssa: &LlvmBuilder) -> Option<Vec<String>> {
    let pointer = ssa.pointer_type();
    match call_name {
        "reml_queue_new_checked_v1" => return Some(vec![]),
        "reml_buffer_with_capacity_checked_v1" => return Some(vec!["i64".into()]),
        "reml_buffer_generate_checked_v1" | "reml_std_text_generate_v1" => {
            return Some(vec!["i64".into(), pointer]);
        }
        reml_contracts::stdlib::v3::PARALLEL_GENERATE_SYMBOL => {
            return Some(vec!["i64".into(), pointer]);
        }
        reml_contracts::stdlib::v3::PARALLEL_REDUCE_CHUNKS_SYMBOL
        | reml_contracts::stdlib::v3::PARALLEL_REDUCE_RANGE_SYMBOL => {
            return Some(vec![pointer.clone(), "i64".into(), pointer.clone(), pointer.clone(), pointer]);
        }
        "reml_std_collections_iter_range_v1" => return Some(vec!["i64".into(); 3]),
        "reml_std_collections_array_map_v1" | reml_contracts::stdlib::v3::RANDOM_WEIGHTED_INDEX_SYMBOL => {
            return Some(vec![pointer.clone(), pointer]);
        }
        "reml_buffer_from_list_checked_v2"
        | "reml_buffer_from_iter_checked_v1"
        | "reml_std_collections_iter_collect_buffer_v1"
        | "reml_slot_new_checked_v1"
        | "reml_slot_get_checked_v1"
        | "reml_slot_borrow_checked_v1"
        | "reml_slot_freeze_checked_v1"
        | "reml_buffer_freeze_checked_v1"
        | "reml_buffer_view_checked_v1"
        | "reml_buffer_len_checked_v1"
        | "reml_buffer_pop_checked_v1"
        | "reml_queue_len_checked_v1"
        | "reml_queue_pop_front_checked_v1"
        | "reml_buffer_shrink_to_fit_checked_v1"
        | "reml_read_view_len_checked_v1"
        | "reml_slot_share_checked_v1"
        | "reml_buffer_share_checked_v1"
        | "reml_table_len_checked_v2"
        | "reml_table_iter_checked_v2"
        | "reml_table_freeze_checked_v2"
        | "reml_table_share_checked_v2" => return Some(vec![pointer]),
        "reml_buffer_get_checked_v1"
        | "reml_buffer_get_i64_checked_v1"
        | "reml_buffer_get_f64_checked_v1"
        | "reml_buffer_read_at_checked_v1"
        | "reml_read_view_get_checked_v1"
        | "reml_buffer_borrow_at_checked_v1"
        | "reml_read_view_borrow_at_checked_v1"
        | "reml_buffer_reserve_checked_v1"
        | "reml_buffer_push_i64_checked_v1"
        | "reml_std_text_bytes_get_v1"
        | "reml_std_text_bytes_at_v1"
        | "reml_std_encode_binary_read_i8_v1"
        | "reml_std_encode_json_item_v1" => return Some(vec![pointer, "i64".into()]),
        symbol if symbol.starts_with("reml_std_encode_binary_read_") => {
            return Some(vec![pointer.clone(), "i64".into(), pointer]);
        }
        "reml_buffer_push_f64_checked_v1" => return Some(vec![pointer, "double".into()]),
        "reml_buffer_set_checked_v1" => return Some(vec![pointer.clone(), "i64".into(), pointer]),
        "reml_buffer_set_i64_checked_v1" => {
            return Some(vec![pointer, "i64".into(), "i64".into()])
        }
        "reml_buffer_set_f64_checked_v1" => {
            return Some(vec![pointer, "i64".into(), "double".into()])
        }
        "reml_buffer_swap_checked_v1" => return Some(vec![pointer, "i64".into(), "i64".into()]),
        "reml_slot_set_checked_v1"
        | "reml_buffer_push_checked_v1"
        | "reml_queue_push_back_checked_v1" => {
            return Some(vec![pointer.clone(), pointer]);
        }
        "reml_table_insert_checked_v2" | "reml_table_update_checked_v2" => {
            return Some(vec![pointer.clone(), pointer.clone(), pointer])
        }
        "reml_table_remove_checked_v2"
        | "reml_table_get_checked_v2"
        | "reml_table_contains_key_checked_v2" => return Some(vec![pointer.clone(), pointer]),
        "reml_std_io_reader_read_buffer_v2" | "reml_std_io_file_reader_read_buffer_v2" => {
            return Some(vec![pointer.clone(), pointer]);
        }
        "reml_std_random_shuffle_buffer_v2" => return Some(vec![pointer.clone(), pointer]),
        _ => {}
    }
    if matches!(
        call_name,
        "reml_std_io_print"
            | "reml_std_io_println"
            | "reml_std_io_eprintln"
            | "reml_std_testing_render_v2"
    ) || call_name.starts_with("reml_official_testing_")
    {
        native_closure_signature(call_name, ssa).map(|(parameters, _)| parameters)
    } else if matches!(
        call_name,
        "reml_std_io_buffered_with_reader_v1" | "reml_std_io_buffered_with_reader_v3"
    ) {
        // Regardless of the representation of R, borrow the reader boxed in the native record.
        Some(vec![ssa.pointer_type(), "i64".into(), ssa.pointer_type()])
    } else if matches!(
        call_name,
        super::observe::FIELD
            | super::observe::ERROR
    ) {
        native_closure_signature(call_name, ssa).map(|(parameters, _)| parameters)
    } else if call_name.starts_with("reml_std_interop_c_string_")
        || call_name == "reml_std_interop_c_memory_with_output_v1"
    {
        native_closure_signature(call_name, ssa).map(|(parameters, _)| parameters)
    } else if call_name.starts_with("reml_std_identity_uuid_") {
        // `Uuid` is a nominal alias backed by a string. Even when its MIR binding is a
        // managed pointer, the explicit ABI requires `reml_string_t`.
        // Inferring the declaration from the actual value would give literals and bindings different ABIs.
        native_closure_signature(call_name, ssa).map(|(parameters, _)| parameters)
    } else if matches!(
        call_name,
        "reml_std_encode_json_array_v1"
            | "reml_std_encode_json_bool_v1"
            | "reml_std_encode_json_null_v1"
            | "reml_std_encode_json_number_v1"
            | "reml_std_encode_json_object_v1"
            | "reml_std_encode_json_string_v1"
    ) {
        native_closure_signature(call_name, ssa).map(|(parameters, _)| parameters)
    } else if call_name.starts_with("reml_official_db_")
        || call_name.starts_with("reml_official_math_")
        || call_name.starts_with("reml_profile_host_")
        || call_name.starts_with("reml_profile_gpu_")
        || call_name.starts_with("reml_profile_gui_")
        || call_name.starts_with("reml_profile_audio_")
        || call_name.starts_with("reml_profile_media_")
        || call_name.starts_with("reml_profile_net_")
        || call_name.starts_with("reml_profile_package_")
        || call_name.starts_with("reml_profile_service_")
        || call_name.starts_with("reml_profile_system_")
        || call_name.starts_with("reml_profile_platform_")
        || call_name.starts_with("reml_profile_web_")
    {
        native_closure_signature(call_name, ssa).map(|(parameters, _)| parameters)
    } else if matches!(
        call_name,
        "reml_std_interop_ffi_symbol_v2"
            | "reml_std_interop_ffi_call_v2"
            | "reml_std_interop_ffi_marshal_v1"
            | "reml_std_interop_ffi_unmarshal_v1"
    ) {
        Some(vec![ssa.pointer_type(), ssa.pointer_type()])
    } else if uses_native_launch_id(call_name) && call_name.starts_with("reml_std_interop_") {
        native_closure_signature(call_name, ssa).map(|(parameters, _)| parameters)
    } else {
        ssa.function_signature(call_name).cloned()
    }
}

struct DirectAbi {
    /// 最初の引数の `Reader` か `Writer` を借りるだけの、Reml で書いた標準の関数か。
    borrows_resource: bool,
    parameter_ownership: Option<Vec<reml_contracts::stdlib::Ownership>>,
    param_types: Option<Vec<String>>,
    param_type_tokens: Option<Vec<String>>,
    force_ptr_abi: bool,
    boundary_plan: Option<NativeRecordBoundaryPlan>,
    is_authored_provider: bool,
}
fn direct_abi(call_name: &str, ssa: &LlvmBuilder) -> DirectAbi {
    // 比較を呼出側で済ませる場合も、失敗結果は公開 assert_equal と同じ配置で渡る。
    let contract_symbol = if call_name == ASSERTION_MISMATCH_SYMBOL {
        "reml_std_testing_assert_equal_v1"
    } else {
        call_name
    };
    let parameter_ownership = native_parameter_ownership(contract_symbol);
    let param_types = direct_parameter_types(call_name, ssa);
    // The versioned official text ABI borrows boxed values, including strings and unsigned scalars.
    let force_ptr_abi = uses_collection_value_ptr_abi(call_name)
        || uses_boxed_text_char_abi(call_name)
        || call_name.starts_with("reml_official_text_")
        || matches!(
            call_name,
            "reml_std_testing_assert_equal_v1"
                | "reml_std_testing_assert_match_v1"
                | ASSERTION_MISMATCH_SYMBOL
                | "reml_std_encode_json_number_v1"
                | "reml_official_db_query_bind_v2"
                | "reml_std_concurrency_channel_send"
                | "reml_std_concurrency_channel_try_send"
                | "reml_std_concurrency_sync_mutex"
                | "reml_std_concurrency_sync_rw_lock"
        );
    let boundary_plan = native_record_boundary_plan(contract_symbol);
    let is_authored_provider = authored_artifact_provider(contract_symbol);
    DirectAbi {
        borrows_resource: false,
        parameter_ownership,
        param_types,
        param_type_tokens: ssa.function_param_type_tokens(call_name).cloned(),
        force_ptr_abi,
        boundary_plan,
        is_authored_provider,
    }
}

struct DirectArguments {
    instrs: Vec<LlvmInstr>,
    call_args: Vec<(String, String)>,
    borrowed_temporaries: Vec<(MirExprId, String, bool)>,
}
fn prepare_direct_arguments(
    call_name: &str,
    args: &[MirExprId],
    abi: &DirectAbi,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> DirectArguments {
    let mut prepared = DirectArguments {
        instrs: Vec::new(),
        call_args: Vec::new(),
        borrowed_temporaries: Vec::new(),
    };
    for (index, arg) in args.iter().enumerate() {
        prepare_direct_argument(call_name, index, arg, abi, expr_map, &mut prepared, ssa);
    }
    prepared
}

/// Reml で書いた `std.io.binary` の公開関数か。
fn is_binary_io_function(call_name: &str) -> bool {
    let name = call_name.replace("_u002E", ".");
    ["root.std.io.binary.read", "root.std.io.binary.write"]
        .iter()
        .any(|function| name == *function)
}

fn prepare_direct_argument(
    call_name: &str,
    index: usize,
    arg: &MirExprId,
    abi: &DirectAbi,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    prepared: &mut DirectArguments,
    ssa: &mut LlvmBuilder,
) {
    let parameter_ownership = &abi.parameter_ownership;
    let param_types = &abi.param_types;
    let force_ptr_abi = abi.force_ptr_abi;
    let arg_expr = expr_map.get(arg);
    let arg_source_ty = arg_expr.map(|expr| expr.ty.as_str());
    let formal = abi
        .param_type_tokens
        .as_ref()
        .and_then(|params| params.get(index));
    let contract_borrows_argument = parameter_ownership
        .as_ref()
        .and_then(|ownership| ownership.get(index))
        .is_some_and(|ownership| {
            matches!(
                ownership,
                reml_contracts::stdlib::Ownership::Borrowed
                    | reml_contracts::stdlib::Ownership::BorrowedMut
            )
        })
        || index == 0
            && matches!(
                call_name,
                "std.text.builder.push_str"
                    | "Text.builder.push_str"
                    | "std.net.http.request"
                    | "Http.request"
                    | "Http_u002Erequest"
            );
    let language_owns_argument = !contract_borrows_argument
        && formal.is_some_and(|token| ssa.ctor_registry.owns_language_parameter(token));
    let argument_is_owned = language_owns_argument
        || parameter_ownership
            .as_ref()
            .and_then(|ownership| ownership.get(index))
            .is_some_and(|ownership| *ownership == reml_contracts::stdlib::Ownership::Owned);
    let unique_argument_is_borrowed = contract_borrows_argument
        // ユーザー関数の借用は MIR の仮引数に残る。所有する実引数を
        // 一時的に貸す場合も、呼び出し元の解放責務は移動しない。
        || (!argument_is_owned && formal.is_some_and(|token| token.starts_with('&')))
        || (!argument_is_owned
            && is_borrowed_parse_stream_continuation_argument(call_name, index, arg_source_ty))
        // `Reader` と `Writer` は借りるだけなので、呼び出し元の変数を手放さない。
        // 所有する型は参照を1つ加えて渡し、関数はその分だけを解放する。
        || index == 0 && abi.borrows_resource;
    let mut value = emit_value_expr(*arg, expr_map, ssa);
    if matches!((call_name, index),
        (reml_contracts::stdlib::v3::PARALLEL_REDUCE_CHUNKS_SYMBOL, 0)
        | (reml_contracts::stdlib::v3::RANDOM_WEIGHTED_INDEX_SYMBOL, 1)
    ) {
        let slice = fixed_array::slice_argument(value, arg_source_ty, ssa);
        let address = fixed_array::materialize(slice, ssa);
        prepared.instrs.extend(address.instrs);
        prepared.call_args.push((address.ty, address.operand));
        return;
    }
    let transfers_storage_element = matches!(
        (call_name, index),
        ("reml_buffer_push_checked_v1", 1)
            | ("reml_queue_push_back_checked_v1", 1)
            | ("reml_table_insert_checked_v2", 1 | 2)
            | ("reml_table_remove_checked_v2", 1)
    );
    let borrowed_raw_string_operand = ((!argument_is_owned || transfers_storage_element)
        && value.ty == ssa.string_type())
    .then(|| value.operand.clone());
    let is_unique = language_owns_argument
        || transfers_storage_element
            && arg_source_ty.is_some_and(|ty| ssa.ctor_registry.owns_language_parameter(ty))
        || arg_source_ty
            .and_then(|ty| super::super::type_lifecycle(ty, ssa))
            .is_some_and(|lifecycle| lifecycle.is_declared_unique_pointer());
    if unique_argument_is_borrowed && !argument_is_owned && value.ty == ssa.pointer_type() {
        super::super::note_borrowed_unique_temporary(*arg, &value.operand, expr_map, ssa);
    }
    let moved = is_unique
        && !unique_argument_is_borrowed
        && direct_local_name(*arg, expr_map)
            .is_some_and(|name| ssa.relinquish_unique_local(&name, &mut value.instrs));
    let transfers_callback_temporary = argument_is_owned
        && native_result_callback_error(call_name, index).is_some()
        && ssa.owned_closure_temporaries.remove(&value.operand);
    if argument_is_owned
        && !transfers_callback_temporary
        && value.ty == ssa.pointer_type()
        && expr_binding_requires_managed_retain(*arg, expr_map, ssa)
    {
        if !is_unique {
            value.instrs.extend(emit_managed_value_retain(
                &value.operand,
                &value.ty,
                arg_source_ty,
                ssa,
            ));
        } else if (language_owns_argument || transfers_storage_element) && !moved {
            register_refcount_decls(ssa);
            value.instrs.push(LlvmInstr::Call {
                result: None,
                ret_ty: "void".into(),
                callee: INTRINSIC_INC_REF.into(),
                args: vec![(ssa.pointer_type(), value.operand.clone())],
            });
        }
    }
    let force_this_arg = force_ptr_abi
        || (matches!(
            call_name,
            "Test_u002Eassert_round_trip_case"
        ) && index >= 1);
    let arg_ty = if force_this_arg {
        ssa.pointer_type()
    } else {
        param_types
            .as_ref()
            .and_then(|params| params.get(index).cloned())
            .or_else(|| {
                arg_expr
                    .and_then(|expr| map_type_token_to_llvm(&expr.ty, ssa))
                    .map(|ty| native_carrier(ty, ssa))
            })
            .unwrap_or_else(|| value.ty.clone())
    };
    if let Some(shape) = abi.param_type_tokens.as_ref()
        .and_then(|params| params.get(index))
        .and_then(|token| fixed_array::shape(token).filter(|_| fixed_array::owned_shape(token).is_none()))
    {
        if value.ty == fixed_array::llvm_type(shape) {
            value = fixed_array::materialize(value, ssa);
        }
    }
    if arg_ty == INTEGER_SLICE_LLVM_TYPE {
        value = fixed_array::slice_argument(value, arg_source_ty, ssa);
    }
    let argument = DirectArgument {
        id: *arg,
        index,
        source_ty: arg_source_ty,
        owned: argument_is_owned,
        value,
        borrowed_raw_string_operand,
    };
    if arg_ty == ssa.pointer_type() {
        prepare_pointer_argument(call_name, argument, abi, prepared, ssa);
    } else {
        prepare_scalar_argument(call_name, argument, arg_ty, prepared, ssa);
    }
}

/// モジュールの外にあるランタイム関数が受け渡す型。番地は箱に入れて渡す。
fn native_carrier(ty: String, ssa: &LlvmBuilder) -> String {
    match inline_aggregate::from_llvm_type(&ty, &ssa.type_mapping) {
        Some(inline_aggregate::InlineAggregate::Address { .. }) => ssa.pointer_type(),
        _ => ty,
    }
}

struct DirectArgument<'a> {
    id: MirExprId,
    index: usize,
    source_ty: Option<&'a str>,
    owned: bool,
    value: EmittedValue,
    borrowed_raw_string_operand: Option<String>,
}

fn preserves_list_pop_front_payload_layout(call_name: &str) -> bool {
    // The runtime retains the head and tail without interpreting their payload types.
    matches!(
        call_name,
        "List_u002Epop_front" | "std_u002Ecollections_u002Elist_u002Epop_front"
    )
}

fn prepare_pointer_argument(
    call_name: &str,
    argument: DirectArgument<'_>,
    abi: &DirectAbi,
    prepared: &mut DirectArguments,
    ssa: &mut LlvmBuilder,
) {
    let index = argument.index;
    let callback_context = native_callback_context_record(call_name, index);
    let callback_error = native_result_callback_error(call_name, index);
    let arg_source_ty = argument.source_ty;
    let argument_is_owned = argument.owned;
    let value = argument.value;
    let boundary_plan = &abi.boundary_plan;
    let is_authored_provider = abi.is_authored_provider;
    let compiler_boxed = value.ty != ssa.pointer_type();
    let log_argument = super::observe::converts_argument(call_name, index);
    let stored_value = storage_loans::stored_value_argument(call_name, index);
    let boxed = box_unless_pointer(value, arg_source_ty, ssa);
    prepared.instrs.extend(boxed.instrs);
    if !argument_is_owned {
        prepared
            .borrowed_temporaries
            .push((argument.id, boxed.operand.clone(), compiler_boxed));
    }
    if let Some(raw) = argument.borrowed_raw_string_operand {
        prepared
            .borrowed_temporaries
            .push((argument.id, raw, false));
    }
    if log_argument {
        if let Some(converted) = arg_source_ty.and_then(|ty| {
            super::observe::convert_argument(
                call_name,
                ty,
                &boxed.operand,
                &mut prepared.instrs,
                ssa,
            )
        }) {
            prepared
                .borrowed_temporaries
                .push((argument.id, converted.clone(), true));
            prepared.call_args.push((ssa.pointer_type(), converted));
            return;
        }
    }
    // Readerの具体型はコールバックだけが解釈する。ニュータイプの内部レコードも構造順で保持する。
    let buffered_reader = index == 0 && call_name == "reml_std_io_buffered_with_reader_v3";
    let record_plan = if preserves_list_pop_front_payload_layout(call_name)
        || buffered_reader
        || stored_value
    {
        None
    } else {
        boundary_plan
            .as_ref()
            .and_then(|plan| plan.parameters.get(index))
            .and_then(Option::as_ref)
            .cloned()
            .or_else(|| {
                is_authored_provider
                    .then(|| arg_source_ty.and_then(RecordBoundaryConversion::for_boundary_type))
                    .flatten()
            })
    };
    if let Some(plan) = record_plan {
        let converted = plan.emit(&boxed.operand, true, ssa);
        prepared.instrs.extend(converted.instrs);
        if argument_is_owned {
            // The logical owner stays with the source, and the native owner moves to the callee.
            // Releasing the converted owner here would double-free it under the owned ABI.
            prepared
                .borrowed_temporaries
                .push((argument.id, boxed.operand.clone(), true));
        } else {
            prepared
                .borrowed_temporaries
                .push((argument.id, converted.operand.clone(), true));
        }
        prepared
            .call_args
            .push((ssa.pointer_type(), converted.operand));
    } else if native_service_handler_index(call_name) == Some(index) {
        let converted = emit_native_service_handler(&boxed.operand, ssa);
        prepared.instrs.extend(converted.instrs);
        prepared
            .borrowed_temporaries
            .push((argument.id, boxed.operand, true));
        prepared
            .call_args
            .push((ssa.pointer_type(), converted.operand));
    } else if callback_context.is_some() || callback_error.is_some() {
        let propagate = callback_error == Some("TestFailure")
            || ssa.record_panic_checkpoint
                && (propagating_io_symbol(call_name).is_some()
                    || panic_flow::resource_callback_can_panic(call_name));
        let converted = emit_native_callback_layout(
            &boxed.operand,
            callback_context,
            callback_error,
            propagate,
            ssa,
        );
        prepared.instrs.extend(converted.instrs);
        let temporary = if argument_is_owned {
            // 変換クロージャが元の本体を保持し、ランタイムが変換クロージャの所有権を受け取る。
            boxed.operand
        } else {
            converted.operand.clone()
        };
        prepared
            .borrowed_temporaries
            .push((argument.id, temporary, true));
        prepared
            .call_args
            .push((ssa.pointer_type(), converted.operand));
    } else {
        prepared.call_args.push((ssa.pointer_type(), boxed.operand));
    }
}

fn prepare_scalar_argument(
    call_name: &str,
    argument: DirectArgument<'_>,
    arg_ty: String,
    prepared: &mut DirectArguments,
    ssa: &mut LlvmBuilder,
) {
    let index = argument.index;
    let arg_source_ty = argument.source_ty;
    let mut value = argument.value;
    let borrowed_raw_string_operand = argument.borrowed_raw_string_operand;
    if let Some(tag) = emit_enum_tag_argument(call_name, index, &value.operand, ssa) {
        prepared.instrs.extend(value.instrs);
        prepared.instrs.extend(tag.instrs);
        prepared.call_args.push((arg_ty, tag.operand));
        prepared
            .borrowed_temporaries
            .push((argument.id, value.operand, false));
        return;
    }
    value =
        coerce_emitted_value_to_llvm_type(value, &arg_ty, arg_source_ty, ssa, "direct call arg");
    prepared.instrs.extend(value.instrs);
    prepared.call_args.push((arg_ty, value.operand));
    if let Some(operand) = borrowed_raw_string_operand {
        // When a nested call returning an owned `Str` supplies a borrowed argument,
        // release the buffer owner after the argument is consumed.
        // `release_borrowed_call_temporary` excludes literals and local bindings.
        prepared
            .borrowed_temporaries
            .push((argument.id, operand, false));
    }
}

struct DirectReturnAbi {
    expected_ret_ty: Option<String>,
    ret_ty: String,
}

// C ABI では分類・変換の入力をボックス化した Char として借用する。
fn uses_boxed_text_char_abi(symbol: &str) -> bool {
    matches!(
        symbol,
        "reml_std_text_from_char_v1"
            | "reml_std_text_char_is_alphabetic_v1"
            | "reml_std_text_char_is_alphanumeric_v1"
            | "reml_std_text_char_is_digit_v1"
            | "reml_std_text_char_is_numeric_v1"
            | "reml_std_text_char_is_punctuation_v1"
            | "reml_std_text_char_is_symbol_v1"
            | "reml_std_text_char_is_whitespace_v1"
            | "reml_std_text_char_is_xid_continue_v1"
            | "reml_std_text_char_is_xid_start_v1"
            | "reml_std_text_char_utf8_len_v1"
    )
}

// This ABI returns an owned boxed Char on success and NULL for out-of-range input.
fn uses_boxed_text_index_abi(symbol: &str) -> bool {
    matches!(
        symbol,
        "reml_std_text_char_at_v1" | "reml_std_text_string_char_at_v1"
    )
}

/// C の `void` を返す標準関数。`ptr` として呼ぶと、レジスタに残った値を `()` の値として解放してしまう。
pub(in crate::codegen) fn returns_native_void(symbol: &str) -> bool {
    matches!(
        symbol,
        "reml_std_concurrency_channel_close"
            | "reml_std_concurrency_stream_cancel"
            | "reml_std_concurrency_task_cancel"
            | "reml_std_concurrency_task_sleep_v1"
            | "reml_std_concurrency_task_task_scope_cancel_v1"
            | "reml_std_concurrency_task_yield_now"
    )
}

fn direct_return_abi(call_name: &str, ty: &str, ssa: &LlvmBuilder) -> DirectReturnAbi {
    let expected_ret_ty = map_type_token_to_llvm(ty, ssa);
    let ret_ty = if uses_collection_void_result_abi(call_name) || returns_native_void(call_name) {
        "void".into()
    } else if uses_owned_boxed_closure_result_abi(call_name)
        || uses_boxed_text_index_abi(call_name)
        || call_name == "reml_std_testing_render_v2"
    {
        ssa.pointer_type()
    } else {
        ssa.function_return_type(call_name)
            .cloned()
            .or_else(|| {
                let ty = expected_ret_ty.clone()?;
                let in_module = call_name.starts_with("__reml_module_binding_cached__");
                Some(if in_module { ty } else { native_carrier(ty, ssa) })
            })
            .unwrap_or_else(|| ssa.pointer_type())
    };
    DirectReturnAbi {
        expected_ret_ty,
        ret_ty,
    }
}

fn invoke_direct(
    call_name: &str,
    return_abi: &DirectReturnAbi,
    call_args: Vec<(String, String)>,
    generic_layout_bundle: Option<EmittedValue>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let result = ssa.new_tmp("call");
    let should_declare = !ssa.has_function_name(call_name)
        && !call_name.starts_with("__reml_module_binding_cached__");
    let target = if should_declare {
        call_name
    } else {
        call_name
    };
    if should_declare {
        register_direct_call_decl(ssa, target, &return_abi.ret_ty, &call_args);
    }
    instrs.push(LlvmInstr::Call {
        result: (return_abi.ret_ty != "void").then(|| result.clone()),
        ret_ty: return_abi.ret_ty.clone(),
        callee: format!("@{}", sanitize_llvm_ident(target)),
        args: call_args,
    });
    if let Some(bundle) = generic_layout_bundle {
        register_refcount_decls(ssa);
        instrs.push(LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: INTRINSIC_DEC_REF.into(),
            args: vec![(ssa.pointer_type(), bundle.operand)],
        });
    }
    result
}

fn convert_direct_result(
    call_name: &str,
    ty: &str,
    result: String,
    abi: &DirectAbi,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    if preserves_list_pop_front_payload_layout(call_name) {
        return result;
    }
    // The historical native ABI returns ParseResult directly as a `{ ptr, ptr }` aggregate.
    // Even if the generated contract describes a public record, relayout to the ordinary
    // record carrier would apply a pointer GEP to an aggregate value.
    let record_result_plan = if ssa.is_parse_result(ty)
        || matches!(
            call_name,
            "reml_std_parse_parse_prefix_v1" | "reml_std_cli_parse"
        ) {
        // 実装がすでにReml側の配置で値を返すため、ここで並べ替えない。
        None
    } else {
        abi.boundary_plan
            .as_ref()
            .and_then(|plan| plan.result.as_ref())
            .cloned()
            .or_else(|| {
                abi.is_authored_provider
                    .then(|| RecordBoundaryConversion::for_type(ty))
                    .flatten()
            })
    };
    if let Some(plan) = record_result_plan {
        let converted = plan.emit(&result, false, ssa);
        instrs.extend(converted.instrs);
        if call_name.starts_with("reml_official_text_") {
            let ptr = ssa.pointer_type();
            // All generated lifecycle calls discard the provider's release status.
            ssa.register_decl(format!(
                "declare void @reml_official_text_value_release_v1({ptr})"
            ));
            instrs.push(LlvmInstr::Call {
                result: None,
                ret_ty: "void".into(),
                callee: "@reml_official_text_value_release_v1".into(),
                args: vec![(ptr, result)],
            });
        } else {
            instrs.push(release_native_record_result(call_name, result, ssa));
        }
        converted.operand
    } else if native_io_error_result(call_name) {
        let converted = emit_native_io_result_conversion(&result, call_name, false, ssa);
        instrs.extend(converted.instrs);
        instrs.push(release_inline_arc(result, ssa));
        converted.operand
    } else if native_io_diagnostic_result(call_name) {
        let converted = emit_io_diagnostic_result_conversion(&result, false, ssa);
        instrs.extend(converted.instrs);
        instrs.push(release_inline_arc(result, ssa));
        converted.operand
    } else {
        result
    }
}

struct DirectResultView {
    result: String,
    unboxed_result: Option<EmittedValue>,
}
fn prepare_direct_result_view(
    call_name: &str,
    ty: &str,
    result: String,
    return_abi: &DirectReturnAbi,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> DirectResultView {
    let unboxed_result = if return_abi.ret_ty == ssa.pointer_type() {
        return_abi
            .expected_ret_ty
            .as_ref()
            .and_then(|expected_ret_ty| {
                if expected_ret_ty == &ssa.pointer_type() {
                    return None;
                }
                let storage_element = storage_loans::returns_boxed_element(call_name);
                if let Some(aggregate) = inline_aggregate::from_type_token(ty, &ssa.type_mapping) {
                    let mut unboxed = aggregate.unbox_value(
                        EmittedValue { ty: ssa.pointer_type(), operand: result.clone(), instrs: Vec::new() },
                        ssa,
                    );
                    instrs.append(&mut unboxed.instrs);
                    instrs.push(release_inline_arc(result.clone(), ssa));
                    return Some(unboxed);
                }
                let releases_box = storage_element
                    || uses_owned_boxed_closure_result_abi(call_name)
                    || uses_boxed_text_index_abi(call_name)
                    || ssa
                        .function_layout_requirements(call_name)
                        .is_some_and(|requirements| !requirements.is_empty());
                if requires_numeric_unboxing(expected_ret_ty, Some(ty)) {
                    let mut unboxed = coerce_numeric_scalar(
                        EmittedValue {
                            ty: ssa.pointer_type(),
                            operand: result.clone(),
                            instrs: Vec::new(),
                        },
                        expected_ret_ty,
                        false,
                        ssa,
                        "格納値",
                    );
                    instrs.append(&mut unboxed.instrs);
                    if releases_box {
                        instrs.push(release_inline_arc(result.clone(), ssa));
                    }
                    return Some(unboxed);
                }
                let unbox = if call_name == "reml_std_testing_render_v2"
                    && *expected_ret_ty == ssa.string_type()
                {
                    INTRINSIC_TAKE_UNBOX_STRING
                } else {
                    intrinsic_unbox_for_type(expected_ret_ty, Some(ty), ssa)?
                };
                register_unbox_decl(ssa, unbox, expected_ret_ty);
                let unboxed = ssa.new_tmp("call_unbox");
                instrs.push(LlvmInstr::Comment(format!(
                    "direct call result unbox -> {expected_ret_ty}"
                )));
                instrs.push(LlvmInstr::Call {
                    result: Some(unboxed.clone()),
                    ret_ty: expected_ret_ty.clone(),
                    callee: unbox.into(),
                    args: vec![(ssa.pointer_type(), result.clone())],
                });
                if releases_box {
                    if (storage_element
                        || call_name == "reml_std_collections_list_fold"
                        || super::super::adt_method::returns_payload(call_name))
                        && *expected_ret_ty == ssa.string_type()
                    {
                        instrs.extend(emit_raw_string_owner_call(&unboxed, true, ssa));
                    }
                    instrs.push(release_inline_arc(result.clone(), ssa));
                }
                Some(EmittedValue {
                    ty: expected_ret_ty.clone(),
                    operand: unboxed,
                    instrs: Vec::new(),
                })
            })
    } else {
        None
    };
    DirectResultView {
        result,
        unboxed_result,
    }
}

pub(super) fn uses_wasm_log_host_unavailable(symbol: &str, ssa: &LlvmBuilder) -> bool {
    ssa.is_wasm_target()
        && matches!(
            symbol,
            "reml_std_log_emit_v2" | "reml_std_log_flush_v1"
        )
}

pub(super) fn wasm_log_builder_symbol(symbol: &str, ssa: &LlvmBuilder) -> Option<&'static str> {
    if !ssa.is_wasm_target() {
        return None;
    }
    match symbol {
        "reml_std_log_event_v1" => Some("reml_wasm_log_event_v1"),
        super::observe::FIELD => Some("reml_wasm_log_field_v1"),
        super::observe::ERROR => Some("reml_wasm_log_error_v1"),
        "reml_std_log_debug_v2"
        | "reml_std_log_info_v2"
        | "reml_std_log_warn_v2" => Some("reml_wasm_log_convenience_v1"),
        _ => None,
    }
}

fn wasm_log_builder_arguments(
    args: &mut [(String, String)],
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    let str_ty = ssa.string_type();
    for (ty, value) in args.iter_mut().filter(|(ty, _)| *ty == str_ty) {
        let pointer = ssa.new_tmp("wasm_log_string");
        instrs.push(LlvmInstr::Alloca {
            result: pointer.clone(),
            ty: str_ty.clone(),
        });
        instrs.push(LlvmInstr::Store {
            ty: str_ty.clone(),
            ptr: pointer.clone(),
            value: std::mem::replace(value, pointer),
        });
        *ty = ssa.pointer_type();
    }
}

pub(super) fn emit_wasm_log_host_unavailable(
    mut instrs: Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let message = emit_string_literal_value("observe.host.unavailable", ssa);
    let message = ensure_call_arg_pointer(message, ssa);
    instrs.extend(message.instrs);
    let message_box = message.operand;
    let ptr = ssa.pointer_type();
    ssa.register_decl(format!("declare {ptr} @reml_adt_new(i32, {ptr})"));
    let error = ssa.new_tmp("log_sink_failed");
    let result = ssa.new_tmp("log_emit_error");
    // LogError::SinkFailed is tag 5 and Result::Err is tag 1.
    for (tag, payload, output) in [(5, message_box, error.clone()), (1, error, result.clone())] {
        instrs.push(LlvmInstr::Call {
            result: Some(output),
            ret_ty: ptr.clone(),
            callee: "@reml_adt_new".into(),
            args: vec![
                ("i32".into(), tag.to_string()),
                (ptr.clone(), payload.clone()),
            ],
        });
        instrs.push(release_inline_arc(payload, ssa));
    }
    EmittedValue {
        ty: ptr,
        operand: result,
        instrs,
    }
}

fn release_direct_temporaries(
    borrowed_temporaries: Vec<(MirExprId, String, bool)>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    for (arg_id, operand, compiler_boxed) in borrowed_temporaries {
        if compiler_boxed {
            register_refcount_decls(ssa);
            instrs.push(LlvmInstr::Call {
                result: None,
                ret_ty: "void".into(),
                callee: INTRINSIC_DEC_REF.into(),
                args: vec![(ssa.pointer_type(), operand)],
            });
        } else {
            instrs.extend(release_borrowed_call_temporary(
                arg_id, &operand, expr_map, ssa,
            ));
        }
    }
}

fn finish_direct_result(
    return_abi: DirectReturnAbi,
    view: DirectResultView,
    instrs: Vec<LlvmInstr>,
    ssa: &LlvmBuilder,
) -> EmittedValue {
    let DirectResultView {
        result,
        unboxed_result,
    } = view;
    if return_abi.ret_ty == "void" {
        return EmittedValue {
            ty: ssa.pointer_type(),
            operand: "null".into(),
            instrs,
        };
    }
    if let Some(mut unboxed) = unboxed_result {
        unboxed.instrs = instrs;
        return unboxed;
    }
    EmittedValue {
        ty: return_abi.ret_ty,
        operand: result,
        instrs,
    }
}

fn append_direct_hidden_arguments(
    call_name: &str,
    callee_type: Option<&str>,
    ty: &str,
    args: &[MirExprId],
    deferred: &[usize],
    expr_map: &HashMap<MirExprId, &MirExpr>,
    instrs: &mut Vec<LlvmInstr>,
    call_args: &mut Vec<(String, String)>,
    ssa: &mut LlvmBuilder,
) -> Option<EmittedValue> {
    if is_profile_platform_generic_symbol(call_name) {
        let descriptor = emit_profile_platform_descriptor_bundle(ssa);
        instrs.extend(descriptor.instrs);
        call_args.push((descriptor.ty, descriptor.operand));
    } else if is_profile_net_generic_symbol(call_name) {
        let descriptor = emit_profile_net_descriptor_bundle(ssa);
        instrs.extend(descriptor.instrs);
        call_args.push((descriptor.ty, descriptor.operand));
    } else if is_official_parse_generic_symbol(call_name) {
        let descriptor = emit_official_parse_descriptor_bundle(ssa);
        instrs.extend(descriptor.instrs);
        call_args.push((descriptor.ty, descriptor.operand));
    } else if uses_native_launch_id(call_name) && call_name != "reml_std_interop_ffi_symbol_v2" {
        append_native_launch_id(instrs, call_args, ssa);
    }
    let generic_layout_bundle = if call_name == "reml_std_interop_ffi_symbol_v2" {
        emit_interop_symbol_layout_bundle(ty, ssa)
    } else if matches!(
        call_name,
        "reml_std_interop_ffi_marshal_v1" | "reml_std_interop_ffi_unmarshal_v1"
    ) {
        emit_interop_foreign_value_layout_bundle(call_name, ty, args, expr_map, ssa)
    } else if call_name.starts_with("reml_std_interop_resource_") {
        let argument = args
            .first()
            .and_then(|id| expr_map.get(id))
            .map(|expr| expr.ty.as_str());
        let bundle = emit_interop_resource_layout_bundle(call_name, argument, ty, ssa);
        if bundle.operand == "null" {
            call_args.push((bundle.ty, bundle.operand));
            None
        } else {
            Some(bundle)
        }
    } else {
        emit_generic_layout_bundle(call_name, callee_type, args, Some(ty), deferred, expr_map, ssa)
    };
    if let Some(bundle) = &generic_layout_bundle {
        instrs.extend(bundle.instrs.clone());
        call_args.push((ssa.pointer_type(), bundle.operand.clone()));
    }
    if call_name == "reml_std_interop_ffi_symbol_v2" {
        append_native_launch_id(instrs, call_args, ssa);
    }
    generic_layout_bundle
}

fn prepare_indirect_callee(
    callee: &MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> (String, Vec<LlvmInstr>) {
    let callee_value = emit_value_expr(*callee, expr_map, ssa);
    let mut instrs = callee_value.instrs;
    let mut callee_operand = callee_value.operand;
    if callee_value.ty != ssa.pointer_type() {
        ssa.record_recovery_error(
            "backend.lowering.unsupported_callee_type",
            &ssa.pointer_type(),
            &callee_value.ty,
            "call callee is not a pointer; recovered with null",
        );
        instrs.push(LlvmInstr::Comment(format!(
            "call callee unsupported type {} -> null",
            callee_value.ty
        )));
        callee_operand = "null".into();
    }
    (callee_operand, instrs)
}

struct IndirectArguments {
    arg_values: Vec<EmittedValue>,
    borrowed_temporaries: Vec<(MirExprId, String, bool)>,
    owned_indices: Vec<usize>,
    /// Locals that keep their owner until the callee turns out to have taken the argument.
    lent_locals: Vec<(usize, String)>,
    instrs: Vec<LlvmInstr>,
}
fn prepare_indirect_arguments(
    args: &[MirExprId],
    parameter_tokens: Option<&[String]>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    mut instrs: Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> IndirectArguments {
    let mut arg_values = Vec::new();
    let mut borrowed_temporaries = Vec::new();
    let mut owned_indices = Vec::new();
    let mut lent_locals = Vec::new();
    for (index, arg) in args.iter().enumerate() {
        let value = emit_value_expr(*arg, expr_map, ssa);
        let source_ty = expr_map.get(arg).map(|expr| expr.ty.as_str());
        let slice_parameter = parameter_tokens
            .and_then(|params| params.get(index))
            .and_then(|token| {
                reml_analysis_model::fixed_integer_semantics::integer_slice_borrow(token)
            })
            .is_some();
        if slice_parameter || value.ty == INTEGER_SLICE_LLVM_TYPE {
            let value = fixed_array::slice_argument(value, source_ty, ssa);
            let mut address = fixed_array::materialize(value, ssa);
            instrs.append(&mut address.instrs);
            // The argument points to two stack words borrowed by the wrapper.
            arg_values.push(address);
            continue;
        }
        let cleanup = if value.ty == ssa.string_type() {
            release_borrowed_call_temporary(*arg, &value.operand, expr_map, ssa)
        } else {
            Vec::new()
        };
        let compiler_boxed = value.ty != ssa.pointer_type();
        let mut value = ensure_typed_call_arg_pointer(value, source_ty, ssa);
        value.instrs.extend(cleanup);
        if !ssa.is_wasm_target()
            && !compiler_boxed
            && source_ty.is_some_and(|ty| ssa.ctor_registry.owns_language_parameter(ty))
            // 借用する仮引数には貸すだけなので、呼び出しの後で一時値を解放する。
            && !parameter_tokens
                .and_then(|params| params.get(index))
                .is_some_and(|token| token.starts_with('&'))
        {
            let lent = lent_local(*arg, source_ty, expr_map, ssa);
            if lent.is_some()
                || prepare_binding_ownership(*arg, source_ty, expr_map, ssa, &mut value.instrs)
            {
                register_refcount_decls(ssa);
                value.instrs.push(LlvmInstr::Call {
                    result: None,
                    ret_ty: "void".into(),
                    callee: INTRINSIC_INC_REF.into(),
                    args: vec![(value.ty.clone(), value.operand.clone())],
                });
            }
            lent_locals.extend(lent.map(|slot| (index, slot)));
            owned_indices.push(index);
        } else {
            if parameter_tokens
                .and_then(|params| params.get(index))
                .is_some_and(|token| token.starts_with('&'))
            {
                super::super::note_borrowed_unique_temporary(*arg, &value.operand, expr_map, ssa);
            }
            borrowed_temporaries.push((*arg, value.operand.clone(), compiler_boxed));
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
    IndirectArguments {
        arg_values,
        borrowed_temporaries,
        owned_indices,
        lent_locals,
        instrs,
    }
}

/// Returns the slot of a local such as `File` or `Child` that is passed to a function value.
///
/// The type of a function value does not tell whether a standard function only borrows the
/// argument, so the local stays usable until the callee reports that it took the value.
fn lent_local(
    arg: MirExprId,
    source_ty: Option<&str>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> Option<String> {
    source_ty.filter(|ty| ssa.ctor_registry.owns_resource(ty))?;
    let slot = ssa.resolve_local(&direct_local_name(arg, expr_map)?)?.ptr;
    super::super::effect_defer::owns_io_slot(&slot, ssa).then_some(slot)
}

/// Releases a lent local right after the call when the callee cleared its ownership flag.
fn release_taken_local(
    table: &str,
    (index, count): (usize, usize),
    slot: String,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    let flag_slot = ssa.new_tmp("argument_owned_slot");
    let flag = ssa.new_tmp("argument_owned");
    let kept = ssa.new_tmp("argument_kept");
    let unused = ssa.new_tmp("argument_unused");
    let released = ssa.new_tmp("argument_released");
    let pointer = ssa.pointer_type();
    instrs.push(LlvmInstr::EntryAlloca {
        result: unused.clone(),
        ty: pointer.clone(),
    });
    instrs.push(LlvmInstr::Store {
        ty: pointer.clone(),
        ptr: unused.clone(),
        value: "null".into(),
    });
    instrs.push(LlvmInstr::Raw(format!(
        "{flag_slot} = getelementptr inbounds [{count} x i8], ptr {table}, i64 0, i64 {index}"
    )));
    instrs.push(LlvmInstr::Load {
        result: flag.clone(),
        ty: "i8".into(),
        ptr: flag_slot,
    });
    instrs.push(LlvmInstr::Raw(format!("{kept} = icmp ne i8 {flag}, 0")));
    instrs.push(LlvmInstr::Raw(format!(
        "{released} = select i1 {kept}, ptr {unused}, ptr {slot}"
    )));
    instrs.push(super::super::effect_defer::release_owner_slot(released, ssa));
}

fn emit_argument_ownership(
    count: usize,
    owned_indices: &[usize],
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    let ty = format!("[{count} x i8]");
    let table = ssa.new_tmp("argument_ownership");
    let mut instrs = vec![LlvmInstr::Alloca {
        result: table.clone(),
        ty: ty.clone(),
    }];
    for index in 0..count {
        let slot = ssa.new_tmp("argument_owned_slot");
        instrs.push(LlvmInstr::Raw(format!(
            "{slot} = getelementptr inbounds {ty}, ptr {table}, i64 0, i64 {index}"
        )));
        instrs.push(LlvmInstr::Store {
            ty: "i8".into(),
            ptr: slot,
            value: if owned_indices.contains(&index) {
                "1"
            } else {
                "0"
            }
            .into(),
        });
    }
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: table,
        instrs,
    }
}

fn release_indirect_temporaries(
    borrowed_temporaries: Vec<(MirExprId, String, bool)>,
    (callee, callee_operand): (MirExprId, &str),
    expr_map: &HashMap<MirExprId, &MirExpr>,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    for (arg, operand, compiler_boxed) in borrowed_temporaries {
        if compiler_boxed {
            instrs.push(release_inline_arc(operand, ssa));
        } else {
            instrs.extend(release_borrowed_call_temporary(
                arg, &operand, expr_map, ssa,
            ));
        }
    }
    // `make()(x)` のように、関数が返したクロージャを変数に入れずに呼ぶ場合も解放する。
    let mut releases = release_borrowed_call_temporary(callee, callee_operand, expr_map, ssa);
    if releases.is_empty() {
        releases = ssa.release_discarded_owned_value(callee_operand, None);
    }
    instrs.extend(releases);
}

pub(in crate::codegen) fn finish_indirect_result(
    parse_do_bind_call: bool,
    typed_result: Option<&str>,
    expected_ret_ty: String,
    result: String,
    mut instrs: Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    if parse_do_bind_call {
        instrs.push(LlvmInstr::Comment(
            "parse do bind keeps boxed result for deferred failure propagation".into(),
        ));
        return EmittedValue {
            ty: ssa.pointer_type(),
            operand: result,
            instrs,
        };
    }
    if let Some(aggregate) =
        typed_result.and_then(|ty| inline_aggregate::from_type_token(ty, &ssa.type_mapping))
    {
        let mut value = aggregate.unbox_value(
            EmittedValue { instrs, ty: ssa.pointer_type(), operand: result.clone() },
            ssa,
        );
        value.instrs.push(release_inline_arc(result, ssa));
        return value;
    }
    if typed_result.is_some_and(|ty| {
        matches!(expected_ret_ty.as_str(), "float" | "double")
            || matches!(expected_ret_ty.as_str(), "i8" | "i16" | "i32")
                && requires_numeric_unboxing(&expected_ret_ty, Some(ty))
    }) {
        let mut unboxed = coerce_numeric_scalar(
            EmittedValue {
                instrs,
                ty: ssa.pointer_type(),
                operand: result.clone(),
            },
            &expected_ret_ty,
            false,
            ssa,
            "closure numeric result",
        );
        unboxed.instrs.push(release_inline_arc(result, ssa));
        return unboxed;
    }
    if expected_ret_ty == "i64" {
        register_unbox_decl(ssa, INTRINSIC_UNBOX_I64, "i64");
        let unboxed = ssa.new_tmp("unbox_i64");
        instrs.push(LlvmInstr::Comment("call result unbox i64".into()));
        instrs.push(LlvmInstr::Call {
            result: Some(unboxed.clone()),
            ret_ty: "i64".into(),
            callee: INTRINSIC_UNBOX_I64.into(),
            args: vec![(ssa.pointer_type(), result.clone())],
        });
        if typed_result.is_some() {
            instrs.push(release_inline_arc(result, ssa));
        }
        return EmittedValue {
            ty: "i64".into(),
            operand: unboxed,
            instrs,
        };
    }
    if expected_ret_ty == ssa.bool_type() {
        register_unbox_decl(ssa, INTRINSIC_UNBOX_BOOL, &ssa.bool_type());
        let unboxed = ssa.new_tmp("unbox_bool");
        instrs.push(LlvmInstr::Comment("call result unbox bool".into()));
        instrs.push(LlvmInstr::Call {
            result: Some(unboxed.clone()),
            ret_ty: ssa.bool_type(),
            callee: INTRINSIC_UNBOX_BOOL.into(),
            args: vec![(ssa.pointer_type(), result.clone())],
        });
        if typed_result.is_some() {
            instrs.push(release_inline_arc(result, ssa));
        }
        return EmittedValue {
            ty: ssa.bool_type(),
            operand: unboxed,
            instrs,
        };
    }
    if expected_ret_ty == ssa.string_type() {
        register_unbox_decl(ssa, INTRINSIC_UNBOX_STRING, &expected_ret_ty);
        let unboxed = ssa.new_tmp("unbox_string");
        instrs.push(LlvmInstr::Comment("call result unbox string".into()));
        instrs.push(LlvmInstr::Call {
            result: Some(unboxed.clone()),
            ret_ty: expected_ret_ty.clone(),
            callee: INTRINSIC_UNBOX_STRING.into(),
            args: vec![(ssa.pointer_type(), result.clone())],
        });
        if typed_result.is_some() {
            instrs.extend(emit_raw_string_owner_call(&unboxed, true, ssa));
            instrs.push(release_inline_arc(result, ssa));
        }
        return EmittedValue {
            ty: expected_ret_ty,
            operand: unboxed,
            instrs,
        };
    }
    if typed_result.is_some_and(is_char_type_token) && expected_ret_ty == "i32" {
        let unbox = "@reml_unbox_char";
        register_unbox_decl(ssa, unbox, "i32");
        let unboxed = ssa.new_tmp("unbox_char");
        instrs.push(LlvmInstr::Call {
            result: Some(unboxed.clone()),
            ret_ty: expected_ret_ty.clone(),
            callee: unbox.into(),
            args: vec![(ssa.pointer_type(), result.clone())],
        });
        instrs.push(release_inline_arc(result, ssa));
        return EmittedValue {
            ty: expected_ret_ty,
            operand: unboxed,
            instrs,
        };
    }
    EmittedValue {
        ty: expected_ret_ty,
        operand: result,
        instrs,
    }
}
