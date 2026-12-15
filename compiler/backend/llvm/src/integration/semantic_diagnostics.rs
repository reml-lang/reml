//! Reports semantic diagnostics for validated MIR while preserving publication decisions, reasons, and order.
use super::conversion::active_pattern_body_type_token;
use super::{
    parse_reml_type_with_diagnostics, qualified_call_kind_label,
    unsupported_extern_contract_reason, MirExprKindJson, MirModuleSpec, MirQualifiedCallKindJson,
    SharedExternBinding,
};
use super::{DictRefJson, MirExprJson, MirQualifiedCallJson};
use reml_api_ids::StdApiId;
use reml_mir::{
    c_scalar::{
        borrowed_pointee, foreign_pointer_argument, CFunctionPointer, CReturnType, CScalarType,
        C_CALLBACK_BIND, C_CALLBACK_FREE, C_FUNCTION_POINTER,
    },
    MirFunctionEnvelope, MirParameter,
};
use reml_mir::{
    is_canonical_capability_id, CapabilityStage, MirCapabilityRequirement, MirGenericLayoutParam,
    MIR_CAPABILITY_ATTRIBUTE_PREFIX, MIR_CAPABILITY_REQUIREMENT_SCHEMA,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const BIND_CALLBACK: StdApiId = StdApiId::from_canonical_path(C_CALLBACK_BIND);
const FREE_CALLBACK: StdApiId = StdApiId::from_canonical_path(C_CALLBACK_FREE);

fn is_callback_api(id: Option<StdApiId>) -> bool {
    matches!(id, Some(BIND_CALLBACK | FREE_CALLBACK))
}

impl MirModuleSpec {
    pub(super) fn uses_callback_api(&self) -> bool {
        self.functions
            .iter()
            .flat_map(|function| &function.exprs)
            .chain(
                self.active_patterns
                    .iter()
                    .flat_map(|pattern| &pattern.executable.exprs),
            )
            .any(|expr| is_callback_api(expr.std_api_id))
            || self
                .externs
                .iter()
                .any(SharedExternBinding::has_borrowed_callback)
    }
    #[cfg(test)]
    pub(super) fn collect_todo_diagnostics(&self) -> Vec<String> {
        self.collect_target_todo_diagnostics(&self.externs)
    }

    /// 外部宣言の対応形は対象 ABI で調べ、呼び出しの型は元の MIR 契約に照合する。
    pub(super) fn collect_target_todo_diagnostics(
        &self,
        target_externs: &[SharedExternBinding],
    ) -> Vec<String> {
        let mut diagnostics = Vec::new();
        for function in &self.functions {
            collect_generic_layouts(
                &function.name,
                &function.params,
                &function.generic_layout_params,
                &function.return_type,
                &mut diagnostics,
            );
            collect_inline_and_async(function, &mut diagnostics);
            collect_capability_requirements(
                &function.name,
                &function.attributes,
                &function.capability_requirements,
                &mut diagnostics,
            );
        }
        collect_extern_contracts(target_externs, &self.c_structs, &mut diagnostics);
        diagnostics.extend(self.collect_extern_call_diagnostics());
        collect_qualified_calls(&self.qualified_calls, &mut diagnostics);
        collect_registry_entries(
            &self.impl_registry_duplicates,
            &self.impl_registry_unresolved,
            &mut diagnostics,
        );
        collect_trait_witnesses(&self.dict_refs, &mut diagnostics);
        diagnostics.extend(self.collect_type_diagnostics());
        diagnostics
    }

    /// Collects diagnostics for type tokens.
    pub(super) fn collect_type_diagnostics(&self) -> Vec<String> {
        let mut diagnostics = Vec::new();
        for function in &self.functions {
            for param in &function.params {
                parse_reml_type_with_diagnostics(&param.ty, Some(&mut diagnostics));
            }
            parse_reml_type_with_diagnostics(&function.return_type, Some(&mut diagnostics));
        }
        for active in &self.active_patterns {
            for param in &active.executable.params {
                parse_reml_type_with_diagnostics(&param.ty, Some(&mut diagnostics));
            }
            if let Some(ret) = active_pattern_body_type_token(active) {
                parse_reml_type_with_diagnostics(ret, Some(&mut diagnostics));
            }
        }
        diagnostics
    }

    /// Checks the binding between `extern_binding` and the declaration contract, and validates the call signature.
    pub(super) fn collect_extern_call_diagnostics(&self) -> Vec<String> {
        let externs = self
            .externs
            .iter()
            .map(|binding| (binding.name.as_str(), binding))
            .collect::<BTreeMap<_, _>>();
        let functions = self
            .functions
            .iter()
            .map(|function| (function.name.as_str(), function))
            .collect::<BTreeMap<_, _>>();
        let mut diagnostics = Vec::new();
        let executable_bodies = self
            .functions
            .iter()
            .map(|function| (function.name.as_str(), function.exprs.as_slice()))
            .chain(self.active_patterns.iter().map(|pattern| {
                let executable = &pattern.executable;
                (executable.name.as_str(), executable.exprs.as_slice())
            }));
        for (function_name, body) in executable_bodies {
            if !body.iter().any(|expr| {
                expr.ty.contains(C_FUNCTION_POINTER)
                    || is_callback_api(expr.std_api_id)
                    || matches!(
                        expr.kind,
                        MirExprKindJson::ExternAddress { .. }
                            | MirExprKindJson::Call {
                                extern_binding: Some(_),
                                ..
                            }
                    )
            }) {
                continue;
            }
            let exprs = body
                .iter()
                .map(|expr| (expr.id, expr))
                .collect::<BTreeMap<_, _>>();
            collect_callback_call_diagnostics(function_name, body, &exprs, &mut diagnostics);
            collect_function_pointer_storage(
                function_name,
                body,
                &exprs,
                &functions,
                &mut diagnostics,
            );
            for expr in body {
                let (callee, args, binding_name) = match &expr.kind {
                    MirExprKindJson::ExternAddress { binding } => {
                        let declared = externs
                            .get(binding.as_str())
                            .and_then(|binding| binding.c_address_signature());
                        if declared.is_none()
                            || declared != CFunctionPointer::from_type_token(&expr.ty)
                        {
                            diagnostics.push(format!(
                                "backend.mir.extern.address_signature_mismatch: function={function_name} expr_id={} binding={binding} type={}",
                                expr.id, expr.ty
                            ));
                        }
                        continue;
                    }
                    MirExprKindJson::Call {
                        callee,
                        args,
                        extern_binding: None,
                    } => {
                        if let Some(callee) = exprs
                            .get(callee)
                            .filter(|callee| callee.ty.trim_start().starts_with(C_FUNCTION_POINTER))
                        {
                            let declared = CFunctionPointer::from_type_token(&callee.ty);
                            let arguments = args
                                .iter()
                                .map(|arg| exprs.get(arg).map(|value| value.ty.as_str()))
                                .collect::<Option<Vec<_>>>();
                            let actual = arguments
                                .and_then(|args| CFunctionPointer::from_signature(args, &expr.ty));
                            if declared.is_none() || declared != actual {
                                diagnostics.push(format!(
                                    "backend.mir.extern.indirect_signature_mismatch: function={function_name} expr_id={} callee_type={}",
                                    expr.id, callee.ty
                                ));
                            }
                        }
                        continue;
                    }
                    MirExprKindJson::Call {
                        callee,
                        args,
                        extern_binding: Some(binding_name),
                    } => (callee, args, binding_name),
                    _ => continue,
                };
                let Some(binding) = externs.get(binding_name.as_str()) else {
                    diagnostics.push(format!(
                        "backend.mir.extern.binding_unresolved: function={} expr_id={} binding={}",
                        function_name, expr.id, binding_name
                    ));
                    continue;
                };
                if !exprs
                    .get(callee)
                    .is_some_and(|value| matches!(value.kind, MirExprKindJson::Identifier { .. }))
                {
                    diagnostics.push(format!(
                        "backend.mir.extern.callee_unsupported: function={function_name} expr_id={} binding={binding_name}",
                        expr.id
                    ));
                    continue;
                }
                let site = ExternCallSite {
                    function_name,
                    expr,
                    binding_name,
                    args,
                };
                collect_extern_signature(&site, binding, &self.c_structs, &exprs, &mut diagnostics);
                collect_transferred_reuse(&site, binding, &exprs, body, &mut diagnostics);
            }
        }
        diagnostics
    }
}

fn collect_callback_call_diagnostics(
    function: &str,
    body: &[MirExprJson],
    exprs: &BTreeMap<usize, &MirExprJson>,
    diagnostics: &mut Vec<String>,
) {
    if !body.iter().any(|expr| is_callback_api(expr.std_api_id)) {
        return;
    }
    let mut callees = BTreeSet::new();
    for expr in body {
        let MirExprKindJson::Call {
            callee,
            args,
            extern_binding: None,
        } = &expr.kind
        else {
            continue;
        };
        let Some(api) = expr.std_api_id.filter(|id| is_callback_api(Some(*id))) else {
            continue;
        };
        let result = expr
            .ty
            .strip_prefix("Result<")
            .and_then(|token| token.strip_suffix(", FfiError>"));
        let valid = exprs.get(callee).is_some_and(|value| {
            value.std_api_id == Some(api)
                && matches!(value.kind, MirExprKindJson::Identifier { .. })
        }) && match (api, args.as_slice(), result) {
            (BIND_CALLBACK, [callback, descriptor, fallback], Some(owner)) => {
                let actual = CFunctionPointer::from_callback_type_token(owner);
                let expected = exprs
                    .get(callback)
                    .and_then(|value| CFunctionPointer::from_callable_type_token(&value.ty));
                actual.is_some()
                    && actual == expected
                    && exprs
                        .get(descriptor)
                        .is_some_and(|value| value.ty == "FfiFnSig")
                    && exprs
                        .get(fallback)
                        .and_then(|value| CFunctionPointer::from_signature([], &value.ty))
                        .zip(expected)
                        .is_some_and(|(fallback, callback)| fallback.result == callback.result)
            }
            (FREE_CALLBACK, [owner], Some("Unit" | "()" | "unit")) => {
                exprs.get(owner).is_some_and(|value| {
                    CFunctionPointer::from_callback_type_token(&value.ty).is_some()
                })
            }
            _ => false,
        };
        if valid {
            callees.insert(*callee);
        } else {
            diagnostics.push(format!(
                "backend.mir.extern.callback_signature_mismatch: function={function} expr_id={} type={}",
                expr.id, expr.ty
            ));
        }
    }
    for expr in body {
        if is_callback_api(expr.std_api_id)
            && !matches!(expr.kind, MirExprKindJson::Call { .. })
            && !callees.contains(&expr.id)
        {
            diagnostics.push(format!(
                "backend.mir.extern.callback_operation_value: function={function} expr_id={}",
                expr.id
            ));
        }
    }
}

fn collect_function_pointer_storage(
    function_name: &str,
    body: &[MirExprJson],
    exprs: &BTreeMap<usize, &MirExprJson>,
    functions: &BTreeMap<&str, &MirFunctionEnvelope<MirExprJson>>,
    diagnostics: &mut Vec<String>,
) {
    // The payload of a managed value is reference-counted. Dedicated boxing for code addresses is still undecided.
    let direct_callees = body
        .iter()
        .filter_map(|expr| match expr.kind {
            MirExprKindJson::Call { callee, .. } => Some(callee),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    let contains_pointer = |id: &usize| {
        exprs
            .get(id)
            .is_some_and(|expr| expr.ty.contains(C_FUNCTION_POINTER))
    };
    for expr in body {
        let nested_type = expr.ty.contains(C_FUNCTION_POINTER)
            && CFunctionPointer::from_type_token(&expr.ty).is_none();
        let direct_callee = matches!(expr.kind, MirExprKindJson::Identifier { .. })
            && direct_callees.contains(&expr.id);
        let needs_managed_value = match &expr.kind {
            MirExprKindJson::Tuple { elements } | MirExprKindJson::Array { elements } => {
                elements.iter().any(contains_pointer)
            }
            MirExprKindJson::Record { fields, .. } => {
                fields.iter().any(|field| contains_pointer(&field.value))
            }
            MirExprKindJson::Lambda { captures, .. } => captures
                .iter()
                .any(|capture| capture.ty.contains(C_FUNCTION_POINTER)),
            MirExprKindJson::PerformCall { call } => contains_pointer(&call.argument),
            MirExprKindJson::Resume { value } => contains_pointer(value),
            MirExprKindJson::Call {
                callee,
                args,
                extern_binding: None,
            } if expr.ty.contains(C_FUNCTION_POINTER) || args.iter().any(contains_pointer) => {
                !direct_function_pointer_abi(exprs, functions, *callee, args, &expr.ty)
            }
            _ => false,
        };
        if (nested_type && !direct_callee) || needs_managed_value {
            diagnostics.push(format!(
                "backend.mir.extern.function_pointer_storage_unsupported: function={function_name} expr_id={} type={}",
                expr.id, expr.ty
            ));
        }
    }
}

fn direct_function_pointer_abi(
    exprs: &BTreeMap<usize, &MirExprJson>,
    functions: &BTreeMap<&str, &MirFunctionEnvelope<MirExprJson>>,
    callee: usize,
    args: &[usize],
    result: &str,
) -> bool {
    let Some(callee) = exprs.get(&callee) else {
        return false;
    };
    let MirExprKindJson::Identifier { ident } = &callee.kind else {
        return false;
    };
    let Some(name) = ident.get("name").and_then(Value::as_str) else {
        return false;
    };
    let Some(function) = functions.get(name) else {
        return false;
    };
    let pointer_layout_matches = |expected, actual| {
        CFunctionPointer::from_type_token(expected) == CFunctionPointer::from_type_token(actual)
    };
    function.params.len() == args.len()
        && pointer_layout_matches(&function.return_type, result)
        && function.params.iter().zip(args).all(|(parameter, arg)| {
            exprs
                .get(arg)
                .is_some_and(|actual| pointer_layout_matches(&parameter.ty, &actual.ty))
        })
}

fn type_token_contains_variable(token: &str, variable: &str) -> bool {
    token
        .split(|ch: char| !(ch.is_ascii_alphanumeric() || matches!(ch, '\'' | '_')))
        .any(|part| part == variable)
}

fn mir_type_tokens_match(left: &str, right: &str) -> bool {
    use reml_mir::c_scalar::borrowed_pointer_row;
    let foreign_pointee =
        |token| foreign_pointer_argument(token).and_then(CScalarType::from_type_token);
    reml_mir::c_scalar::CObjectPointer::from_type_token(left)
        .is_some_and(|pointer| pointer.matches_type_token(right))
        || left.trim() == right.trim()
        || CReturnType::from_type_token(left)
            .is_some_and(|ty| CReturnType::from_type_token(right) == Some(ty))
        || borrowed_pointee(left).is_some_and(|ty| borrowed_pointee(right) == Some(ty))
        || borrowed_pointer_row(left).is_some_and(|ty| borrowed_pointer_row(right) == Some(ty))
        || CFunctionPointer::from_callback_type_token(left).is_some_and(|signature| {
            CFunctionPointer::from_callback_type_token(right) == Some(signature)
        })
        || foreign_pointee(left).is_some_and(|ty| foreign_pointee(right) == Some(ty))
}

fn collect_generic_layouts(
    name: &str,
    params: &[MirParameter],
    layouts: &[MirGenericLayoutParam],
    result_type: &str,
    diagnostics: &mut Vec<String>,
) {
    let mut layout_variables = BTreeSet::new();
    for layout in layouts {
        if layout.schema_version != "reml.generic-layout-param/1" {
            diagnostics.push(format!(
                "backend.mir.generic_layout.schema_unsupported: function={} variable={} schema={}",
                name, layout.type_variable, layout.schema_version
            ));
        }
        if layout.type_variable.is_empty()
            || !(params
                .iter()
                .any(|param| type_token_contains_variable(&param.ty, &layout.type_variable))
                || type_token_contains_variable(result_type, &layout.type_variable))
        {
            diagnostics.push(format!(
                "backend.mir.generic_layout.variable_unbound: function={} variable={}",
                name, layout.type_variable
            ));
        }
        if !layout_variables.insert(layout.type_variable.as_str()) {
            diagnostics.push(format!(
                "backend.mir.generic_layout.variable_duplicate: function={} variable={}",
                name, layout.type_variable
            ));
        }
        if let Some(copy_param) = &layout.copy_witness_param {
            if !params.iter().any(|param| param.name == *copy_param) {
                diagnostics.push(format!(
                    "backend.mir.generic_layout.copy_parameter_missing: function={} variable={} parameter={}",
                    name, layout.type_variable, copy_param
                ));
            }
        }
        if layout
            .copy_witness_trait
            .as_deref()
            .is_some_and(|identity| !identity.ends_with("::Copy"))
        {
            diagnostics.push(format!(
                "backend.mir.generic_layout.copy_identity_invalid: function={} variable={} identity={}",
                name,
                layout.type_variable,
                layout.copy_witness_trait.as_deref().unwrap_or("<missing>")
            ));
        }
    }
}

fn collect_inline_and_async(
    function: &MirFunctionEnvelope<MirExprJson>,
    diagnostics: &mut Vec<String>,
) {
    let name = &function.name;
    let exprs = &function.exprs;
    let has_inline_request = function
        .attributes
        .iter()
        .any(|attribute| attribute == "inline" || attribute.starts_with("inline:"));
    if function.is_async {
        let lowered_future = function.return_type.starts_with("Future<")
            && exprs.iter().any(|expr| {
                expr.id == function.body
                    && expr.ty == function.return_type
                    && matches!(&expr.kind, MirExprKindJson::Lambda { params, .. } if params.is_empty())
            });
        if !lowered_future {
            diagnostics.push(format!(
                "internal.backend.todo.async_function: function={}",
                name
            ));
        }
        if has_inline_request {
            diagnostics.push(format!(
                "backend.inline.unsupported_async: function={}",
                name
            ));
        }
    }
    if has_inline_request {
        let lookup = exprs
            .iter()
            .map(|expr| (expr.id, expr))
            .collect::<BTreeMap<_, _>>();
        let recursive = exprs.iter().any(|expr| {
            let MirExprKindJson::Call { callee, .. } = &expr.kind else {
                return false;
            };
            lookup.get(callee).is_some_and(|callee| {
                matches!(
                    &callee.kind,
                    MirExprKindJson::Identifier { ident }
                        if ident.as_str().or_else(|| ident.get("name").and_then(Value::as_str))
                            == Some(name.as_str())
                )
            })
        });
        if recursive {
            diagnostics.push(format!(
                "backend.inline.unsupported_recursive: function={}",
                name
            ));
        }
    }
    for expr in exprs {
        match &expr.kind {
            MirExprKindJson::Async { .. } => diagnostics.push(format!(
                "internal.backend.todo.async: function={} expr_id={}",
                name, expr.id
            )),
            MirExprKindJson::Await { .. } => diagnostics.push(format!(
                "internal.backend.todo.await: function={} expr_id={}",
                name, expr.id
            )),
            _ => {}
        }
    }
}

pub(super) fn collect_capability_requirements(
    name: &str,
    attributes: &[String],
    requirements: &[MirCapabilityRequirement],
    diagnostics: &mut Vec<String>,
) {
    for attribute in attributes
        .iter()
        .filter(|attribute| attribute.starts_with(MIR_CAPABILITY_ATTRIBUTE_PREFIX))
    {
        if !requirements
            .iter()
            .any(|requirement| requirement.matches_attribute(attribute))
        {
            diagnostics.push(format!(
                "backend.mir.capability.attribute_mismatch: function={name} attribute={attribute}",
            ));
        }
    }
    let mut seen = BTreeSet::new();
    for requirement in requirements {
        let legacy_v1 = requirement.schema_version == "reml.capability-requirement/1";
        if legacy_v1 {
            diagnostics.push(format!(
                "backend.mir.capability.legacy_schema: function={} schema={}",
                name, requirement.schema_version
            ));
        } else if requirement.schema_version != MIR_CAPABILITY_REQUIREMENT_SCHEMA {
            diagnostics.push(format!(
                "backend.mir.capability.schema_unsupported: function={} schema={}",
                name, requirement.schema_version
            ));
        }
        let capability_id = requirement.id.as_deref();
        if !legacy_v1 && !capability_id.is_some_and(is_canonical_capability_id) {
            diagnostics.push(format!(
                "backend.mir.capability.id_invalid: function={} id={}",
                name,
                capability_id.unwrap_or("<missing>")
            ));
        }
        if let Some(id) = capability_id.filter(|id| !seen.insert(*id)) {
            diagnostics.push(format!(
                "backend.mir.capability.id_duplicate: function={name} id={id}",
            ));
        }
        if requirement.target != name {
            diagnostics.push(format!(
                "backend.mir.capability.target_mismatch: function={} target={}",
                name, requirement.target
            ));
        }
        let Some(required_stage) = CapabilityStage::parse(&requirement.stage) else {
            diagnostics.push(format!(
                "backend.mir.capability.stage_unknown: function={} stage={}",
                name, requirement.stage
            ));
            continue;
        };
        if !requirement.has_compile_grant(required_stage) {
            diagnostics.push(format!(
                "backend.mir.capability.compile_grant_missing: function={} id={} required={} actual={} source={}",
                name,
                capability_id.unwrap_or("<missing>"),
                requirement.stage,
                requirement
                    .compile_grant_stage
                    .as_deref()
                    .unwrap_or("<missing>"),
                requirement.compile_grant_source.as_deref().unwrap_or("MIR.compile_grant_stage"),
            ));
        }
        match capability_id.and_then(|id| requirement.recorded_runtime_grant_stage(id)) {
            Some(actual) if actual < required_stage => diagnostics.push(format!(
                "backend.mir.capability.runtime_grant_stage_insufficient: function={} id={} required={} actual={}",
                name, capability_id.unwrap_or("<missing>"), requirement.stage, actual.as_str(),
            )),
            None => diagnostics.push(format!(
                "backend.mir.capability.runtime_grant_missing: function={} id={} required={} effective={}",
                name,
                capability_id.unwrap_or("<legacy-stage-only>"),
                requirement.stage,
                requirement.runtime_effective_grants.join(",")
            )),
            Some(_) => {}
        }
    }
}

pub(super) fn collect_extern_contracts(
    externs: &[SharedExternBinding],
    c_structs: &[super::CStructDeclaration],
    diagnostics: &mut Vec<String>,
) {
    let release_symbols =
        externs
            .iter()
            .flat_map(|binding| {
                super::owned_extern_return(binding)
                    .into_iter()
                    .chain((0..binding.params.len()).filter_map(|index| {
                        match super::extern_parameter(binding, index, c_structs) {
                            Some(reml_mir::c_scalar::CParameterType::Transferred(
                                owner,
                            )) => Some(owner),
                            _ => None,
                        }
                    }))
                    .map(|owner| owner.destructor)
            })
            .collect::<BTreeSet<_>>();
    for extern_decl in externs {
        let name = &extern_decl.name;
        let abi = match extern_decl.abi {
            reml_mir::MirExternAbi::C => "C",
            reml_mir::MirExternAbi::System => "system",
        };
        let symbol = &extern_decl.symbol;
        if extern_decl.return_type.is_none() {
            diagnostics.push(format!(
                "backend.mir.extern.signature_contract_missing: name={name} abi={abi} symbol={symbol}"
            ));
        } else if let Some(reason) = unsupported_extern_contract_reason(extern_decl, c_structs) {
            diagnostics.push(format!(
                "backend.mir.extern.{reason}: name={name} abi={abi} symbol={symbol}"
            ));
        } else if release_symbols.contains(symbol)
            && !(CReturnType::from_type_token(
                extern_decl.return_type.as_deref().unwrap_or_default(),
            ) == Some(CReturnType::Void)
                && extern_decl.params.len() == 1
                && matches!(super::extern_parameter(extern_decl, 0, c_structs),
                    Some(reml_mir::c_scalar::CParameterType::Transferred(contract))
                        if contract.destructor == *symbol))
        {
            diagnostics.push(format!(
                "backend.mir.extern.destructor_symbol_conflict: name={name} abi={abi} symbol={symbol}"
            ));
        }
    }
}

fn collect_qualified_calls(
    calls: &BTreeMap<String, MirQualifiedCallJson>,
    diagnostics: &mut Vec<String>,
) {
    for (key, call) in calls {
        let owner_value = call.owner.as_deref().unwrap_or("");
        let owner = if owner_value.is_empty() {
            "<none>"
        } else {
            owner_value
        };
        let name_value = call.name.as_deref().unwrap_or("");
        let name = if name_value.is_empty() {
            "<none>"
        } else {
            name_value
        };
        let kind = qualified_call_kind_label(&call.kind);
        let impl_id = call.impl_id.as_deref().unwrap_or("<none>");
        if call.kind == MirQualifiedCallKindJson::Unknown || owner_value.is_empty() {
            diagnostics.push(format!(
                "internal.backend.todo.qualified_call_unresolved: key={key} owner={owner} name={name} kind={kind} impl_id={impl_id}"
            ));
            continue;
        }
        if call.kind == MirQualifiedCallKindJson::TraitMethod && call.impl_id.is_none() {
            diagnostics.push(format!(
                "internal.backend.todo.trait_impl_unresolved: key={key} owner={owner} name={name} kind={kind}"
            ));
        }
    }
}

fn collect_registry_entries(
    duplicates: &[String],
    unresolved_entries: &[String],
    diagnostics: &mut Vec<String>,
) {
    // An empty `associated_types` array is valid for a trait implementation that declares no associated types.
    // The frontend's publication gate rejects unsupported source that requires an associated type contract,
    // so an empty array alone does not warrant a backend TODO diagnostic.
    for duplicate in duplicates {
        diagnostics.push(format!(
            "internal.backend.todo.impl_registry.duplicate: impl_id={duplicate}"
        ));
    }
    for unresolved in unresolved_entries {
        diagnostics.push(format!(
            "internal.backend.todo.impl_registry.unresolved: impl_id={unresolved}"
        ));
    }
}

fn collect_trait_witnesses(dict_refs: &[DictRefJson], diagnostics: &mut Vec<String>) {
    for dict_ref in dict_refs {
        let Some(witness) = &dict_ref.witness else {
            continue;
        };
        if witness.schema != "reml.trait-witness/1" {
            diagnostics.push(format!(
                "backend.mir.trait_witness.schema_unsupported: dict_ref={} schema={}",
                dict_ref
                    .id
                    .map_or_else(|| "<missing>".to_string(), |id| id.to_string()),
                witness.schema
            ));
        }
        if dict_ref.impl_id.as_deref() != Some(witness.impl_identity.as_str()) {
            diagnostics.push(format!(
                "backend.mir.trait_witness.impl_mismatch: dict_ref={} logical={} witness={}",
                dict_ref
                    .id
                    .map_or_else(|| "<missing>".to_string(), |id| id.to_string()),
                dict_ref.impl_id.as_deref().unwrap_or("<missing>"),
                witness.impl_identity
            ));
        }
    }
}

/// Borrows identifiers for one extern call without holding the entire module or builder.
struct ExternCallSite<'a> {
    function_name: &'a str,
    expr: &'a MirExprJson,
    binding_name: &'a str,
    args: &'a [usize],
}

fn collect_extern_signature(
    site: &ExternCallSite<'_>,
    binding: &SharedExternBinding,
    c_structs: &[super::CStructDeclaration],
    exprs: &BTreeMap<usize, &MirExprJson>,
    diagnostics: &mut Vec<String>,
) {
    let argument_types = site
        .args
        .iter()
        .filter_map(|id| exprs.get(id).map(|argument| argument.ty.as_str()))
        .collect::<Vec<_>>();
    let expected_types = binding
        .params
        .iter()
        .map(|param| param.ty.as_str())
        .collect::<Vec<_>>();
    let expected_return = binding.return_type.as_deref().unwrap_or("Unit");
    let return_matches = if binding.has_borrowed_callback() {
        site.expr
            .ty
            .strip_prefix("Result<")
            .and_then(|ty| ty.strip_suffix('>'))
            .and_then(|ty| ty.rsplit_once(','))
            .is_some_and(|(ok, err)| {
                matches!(err.trim(), "FfiError" | "std.interop.c.FfiError")
                    && mir_type_tokens_match(expected_return, ok)
            })
    } else {
        binding.return_type.is_some() && mir_type_tokens_match(expected_return, &site.expr.ty)
    };
    let expected_return = if binding.has_borrowed_callback() {
        format!("Result<{expected_return}, FfiError>")
    } else {
        expected_return.into()
    };
    let arity_matches = if binding.varargs {
        argument_types.get(expected_types.len()..).is_some_and(|tail| {
            tail.iter().all(|ty| reml_mir::c_scalar::c_variadic_argument_supported(ty))
        })
    } else {
        argument_types.len() == expected_types.len()
    };
    let args_match = argument_types.len() == site.args.len()
        && arity_matches
        && argument_types
            .iter()
            .zip(expected_types.iter())
            .enumerate()
            .all(|(index, (actual, expected))| {
                use reml_mir::c_scalar::{
                    borrowed_slice_pointee, c_array_row, CParameterType, CScalarType,
                };
                match super::extern_parameter(binding, index, c_structs) {
                    Some(CParameterType::Address(address)) => address.accepts_type_token(actual),
                    Some(CParameterType::BorrowedStructValue(name)) => actual.trim() == name,
                    Some(CParameterType::BorrowedRegion { scalar, row_length, from_array: true, mutable, .. }) => {
                        let actual = actual.trim();
                        let bare_array = actual.strip_prefix('[').and_then(|ty| ty.strip_suffix(']'));
                        let element = bare_array.map(|ty| ty.rsplit_once(';').map_or(ty, |(element, _)| element));
                        let item = element.and_then(|element| match row_length {
                            Some(_) => c_array_row(element).map(|(scalar, length)| (scalar, Some(length))),
                            None => CScalarType::from_type_token(element).map(|scalar| (scalar, None)),
                        });
                        item == Some((scalar, row_length))
                            || (!mutable && borrowed_slice_pointee(actual) == Some((scalar, row_length, false)))
                    }
                    _ => mir_type_tokens_match(actual, expected),
                }
            });
    if !args_match || !return_matches {
        diagnostics.push(format!(
            "backend.mir.extern.signature_mismatch: function={} expr_id={} binding={} expected=({})->{} actual=({})->{}",
            site.function_name,
            site.expr.id,
            site.binding_name,
            expected_types.join(","),
            expected_return,
            argument_types.join(","),
            site.expr.ty
        ));
    }
}

fn collect_transferred_reuse(
    site: &ExternCallSite<'_>,
    binding: &SharedExternBinding,
    exprs: &BTreeMap<usize, &MirExprJson>,
    function_exprs: &[MirExprJson],
    diagnostics: &mut Vec<String>,
) {
    for contract in binding
        .ownership_contracts
        .iter()
        .filter(|contract| contract.mode == "transferred")
    {
        let reml_mir::MirFfiOwnershipSubject::Parameter { index, .. } =
            &contract.subject
        else {
            continue;
        };
        let Some(argument_id) = site.args.get(*index) else {
            continue;
        };
        let Some(identifier) = exprs.get(argument_id).and_then(|argument| {
            if let MirExprKindJson::Identifier { ident } = &argument.kind {
                ident.get("name").and_then(Value::as_str)
            } else {
                None
            }
        }) else {
            continue;
        };
        let reused = function_exprs.iter().any(|candidate| {
            candidate.id > site.expr.id
                && matches!(
                    &candidate.kind,
                    MirExprKindJson::Identifier { ident }
                        if ident.get("name").and_then(Value::as_str) == Some(identifier)
                )
        });
        if reused {
            diagnostics.push(format!(
                "backend.mir.extern.ownership.use_after_transfer: function={} expr_id={} binding={} parameter={} value={identifier}",
                site.function_name, site.expr.id, site.binding_name, index
            ));
        }
    }
}
