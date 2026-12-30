//! Converts shared MIR into the backend representation while preserving the public `TryFrom` and `From` type identities.
use super::wire_preflight::is_deferred_composite_literal;
use super::{
    parse_reml_type, parse_reml_value_type, unsupported_extern_contract_reason, MirModuleSpec,
};
use crate::codegen::{
    summarize_pattern, ActivePatternKind, MatchArmLowering, MatchLoweringPlan,
    MirActivePatternCall, MirAsmInput, MirAsmOutput, MirCastTarget, MirExpr, MirExprKind,
    MirFunction, MirHandlerDecl, MirHandlerEntry, MirHandlerParam, MirJumpTarget, MirLambdaCapture,
    MirLambdaParam, MirMatchArm, MirPattern, MirPatternKind, MirPatternRecordField,
    MirSlicePattern, MirSliceRest, MirSourceSpan, MirStmt, MirStmtKind, PatternLowering,
};
use crate::ffi_lowering::FfiCallSignature;
use reml_mir::{
    CapabilityStage, MirActivePatternEnvelope as SharedActivePatternEnvelope,
    MirActivePatternKind as SharedActivePatternKind, MirAsmOption as SharedAsmOption,
    MirCastTarget as MirCastTargetJson, MirExternBinding as SharedExternBinding,
    MirFunctionEnvelope, MirHandlerDecl as SharedHandlerDecl,
    MirHandlerEntry as SharedHandlerEntry, MirIntBase, MirMatchArm as SharedMatchArm,
    MirMatchLoweringPlan as MatchLoweringPlanJson, MirParameter, MirPattern as SharedPattern,
    MirPatternKind as SharedPatternKind, MirPatternLowering as PatternLoweringJson, MirPilotExpr,
    MirPilotExprKind, MirPilotSubsetError, MirScalarLiteral, MirSlicePattern as SharedSlicePattern,
    MirSpan, MirStringKind, MirTaggedPatternKind as SharedTaggedPatternKind,
    MirWireExpr as MirExprJson, MirWireExprKind as MirExprKindJson, MirWireStmt as MirStmtJson,
    MirWireStmtKind as MirStmtKindJson,
};
use reml_mir::{
    MirAsmInput as SharedAsmInput, MirAsmOutput as SharedAsmOutput,
    MirLambdaCapture as SharedLambdaCapture, MirLambdaParam as SharedLambdaParam,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn active_pattern_body_type_token(
    active: &SharedActivePatternEnvelope<MirExprJson>,
) -> Option<&str> {
    active
        .executable
        .exprs
        .iter()
        .find(|expr| expr.id == active.executable.body)
        .map(|expr| expr.ty.as_str())
}

pub(super) fn active_pattern_into_mir(
    active: SharedActivePatternEnvelope<MirExprJson>,
    externs: &[SharedExternBinding],
    c_structs: &[super::CStructDeclaration],
) -> MirFunction {
    let executable = active.executable;
    let mut builder = MirFunction::new(executable.name, "ccc");
    builder.active_pattern_kind = Some(active.kind);
    builder.span = Some(executable.span.into());
    let ret = executable
        .exprs
        .iter()
        .find(|expr| expr.id == executable.body)
        .map(|expr| parse_reml_value_type(expr.ty.as_str()));
    for param in executable.params {
        builder.param_type_tokens.push(param.ty.clone());
        builder = builder.with_param_named(Some(param.name), parse_reml_value_type(&param.ty));
    }
    builder.callable_layout_types = executable
        .exprs
        .iter()
        .filter(|expr| !expr.callable_layout_types.is_empty())
        .map(|expr| (expr.id, expr.callable_layout_types.clone()))
        .collect();
    builder.factory_layouts = executable
        .exprs
        .iter()
        .filter_map(|expr| expr.factory_layout.clone().map(|layout| (expr.id, layout)))
        .collect();
    let exprs = convert_exprs(executable.exprs, externs, c_structs);
    builder.match_plans = extract_match_plans(&exprs);
    if let Some(ret) = ret {
        builder = builder.with_return(ret);
    }
    builder.with_exprs(Some(executable.body), exprs)
}

pub(super) fn collector_specialization(function: &MirFunctionEnvelope<MirExprJson>) -> bool {
    function.params.last().is_some_and(|param| {
        super::is_collector_dictionary_parameter(&param.name) && param.ty == "i64"
    }) && can_specialize(function, true)
}

fn can_specialize(function: &MirFunctionEnvelope<MirExprJson>, collector: bool) -> bool {
    !function.is_async
        && !function.is_unsafe
        && !function.varargs
        && function.dict_ref_ids.is_empty()
        && function
            .declared_effects
            .iter()
            .chain(function.callable_effects())
            .all(|effect| effect == "io" || collector && matches!(effect.as_str(), "write" | "panic"))
        && function
            .generic_layout_params
            .iter()
            .all(|param| param.copy_witness_param.is_none() && param.copy_witness_trait.is_none())
        && !function.exprs.iter().any(|expr| {
            matches!(
                expr.kind,
                MirExprKindJson::Unsafe { .. }
                    | MirExprKindJson::Asm { .. }
                    | MirExprKindJson::LlvmIr { .. }
                    | MirExprKindJson::Call {
                        extern_binding: Some(_),
                        ..
                    }
            )
        })
        && !function.generic_layout_params.is_empty()
}

/// C ポインタの先を型引数の型で読み書きする関数と、型引数が `int` か `float` になる関数は、
/// `unsafe` や `T: Copy` などを含んでも型ごとに複製する。
fn can_specialize_for_memory(function: &MirFunctionEnvelope<MirExprJson>) -> bool {
    !function.is_async
        && !function.varargs
        && !function.generic_layout_params.is_empty()
}

pub(super) fn function_envelope_into_mir(
    function: MirFunctionEnvelope<MirExprJson>,
    externs: &[SharedExternBinding],
    c_structs: &[super::CStructDeclaration],
) -> MirFunction {
    let specialize = can_specialize(&function, false) || collector_specialization(&function);
    let specialize_for_memory = can_specialize_for_memory(&function);
    let mut builder = MirFunction::new(function.name, "ccc");
    builder.capability_requirements = launch_requirements(function.capability_requirements);
    builder.is_public = function.is_public;
    builder.span = Some(function.span.into());
    if specialize || specialize_for_memory {
        builder.specializable_result = Some(function.return_type.clone());
        builder.specialize_for_memory_only = !specialize;
    }
    builder.generic_layout_params = function.generic_layout_params;
    builder.return_type_token = Some(function.return_type.clone());
    for param in function.params {
        builder.param_type_tokens.push(param.ty.clone());
        builder = builder.with_param_named(Some(param.name), parse_reml_value_type(&param.ty));
    }
    builder = builder.with_return(parse_reml_value_type(&function.return_type));

    for attr in function.attributes {
        builder = builder.with_attribute(attr);
    }
    builder = attach_referenced_externs(builder, &function.exprs, externs, c_structs);
    builder.callable_layout_types = function
        .exprs
        .iter()
        .filter(|expr| !expr.callable_layout_types.is_empty())
        .map(|expr| (expr.id, expr.callable_layout_types.clone()))
        .collect();
    builder.factory_layouts = function
        .exprs
        .iter()
        .filter_map(|expr| expr.factory_layout.clone().map(|layout| (expr.id, layout)))
        .collect();
    let exprs = convert_exprs(function.exprs, externs, c_structs);
    builder.match_plans = extract_match_plans(&exprs);
    builder = builder.with_exprs(Some(function.body), exprs);
    builder
}

/// Converts a JSON expression list to `MirExpr` values.
fn convert_exprs(
    exprs: Vec<MirExprJson>,
    externs: &[SharedExternBinding],
    c_structs: &[super::CStructDeclaration],
) -> Vec<MirExpr> {
    let extern_callees = collect_extern_callees(&exprs, externs, c_structs);
    exprs
        .into_iter()
        .map(|expr| {
            let external = extern_callees.get(&expr.id).copied();
            convert_expr(expr, external, c_structs)
        })
        .collect()
}

/// Converts a JSON expression variant to `MirExprKind`.
fn convert_expr_kind(kind: MirExprKindJson) -> MirExprKind {
    match kind {
        MirExprKindJson::AsCast { expr, target } => MirExprKind::AsCast {
            expr,
            target: convert_cast_target(target),
        },
        MirExprKindJson::FormatCall { template, args } => {
            MirExprKind::FormatCall { template, args }
        }
        MirExprKindJson::Block {
            statements,
            tail,
            defers,
            defer_lifo,
        } => {
            let statements: Vec<_> = statements.into_iter().map(convert_stmt).collect();
            let registered: Vec<_> = statements
                .iter()
                .filter_map(|stmt| match stmt.kind {
                    MirStmtKind::Defer { expr } => Some(expr),
                    _ => None,
                })
                .collect();
            // 予約文と後始末の一覧で同じ本体が別々の式 ID を持つ MIR がある。
            let (defers, defer_lifo) = if registered.is_empty() {
                (defers, defer_lifo)
            } else {
                let lifo = registered.iter().rev().copied().collect();
                (registered, lifo)
            };
            MirExprKind::Block {
                statements,
                tail,
                defers,
                defer_lifo,
            }
        }
        MirExprKindJson::Return { value } => MirExprKind::Return { value },
        MirExprKindJson::Propagate { expr } => MirExprKind::Propagate { expr },
        MirExprKindJson::Panic { argument } => MirExprKind::Panic { argument },
        MirExprKindJson::Lambda {
            params,
            body,
            captures,
        } => MirExprKind::Lambda {
            params: convert_lambda_params(params),
            body,
            captures: convert_lambda_captures(captures),
        },
        MirExprKindJson::Rec { target, ident } => MirExprKind::Rec {
            target,
            ident: ident.map(value_summary),
        },
        MirExprKindJson::Match {
            target,
            arms,
            lowering,
        } => MirExprKind::Match {
            target,
            arms: arms.into_iter().map(convert_match_arm).collect(),
            lowering: Some(convert_match_lowering(lowering)),
        },
        MirExprKindJson::Call { callee, args, .. } => {
            convert_pilot_expr_kind(MirPilotExprKind::Call { callee, args })
        }
        MirExprKindJson::Binary {
            operator,
            left,
            right,
        } => MirExprKind::Binary {
            operator,
            left,
            right,
        },
        MirExprKindJson::IfElse {
            condition,
            then_branch,
            else_branch,
        } => MirExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        },
        MirExprKindJson::While { condition, body } => MirExprKind::While { condition, body },
        MirExprKindJson::WhileMatch { matched } => MirExprKind::WhileMatch { matched },
        MirExprKindJson::IterOpen { source } => MirExprKind::IterOpen { source },
        MirExprKindJson::IterNext { cursor } => MirExprKind::IterNext { cursor },
        MirExprKindJson::Loop { body } => MirExprKind::Loop { body },
        MirExprKindJson::LoopControl { action } => MirExprKind::LoopControl { action },
        MirExprKindJson::BreakValue { value } => MirExprKind::BreakValue { value },
        MirExprKindJson::ArrayLength { target } => MirExprKind::ArrayLength { target },
        MirExprKindJson::For {
            lowered: Some(lowered),
            ..
        } => MirExprKind::Block {
            statements: Vec::new(),
            tail: Some(lowered),
            defers: Vec::new(),
            defer_lifo: Vec::new(),
        },
        MirExprKindJson::For { lowered: None, .. } => MirExprKind::Unknown,
        MirExprKindJson::PerformCall { call } => MirExprKind::PerformCall {
            effect_op_id: call.effect_op_id,
            standard_io: call.owner.as_deref()
                == Some(reml_contracts::stdlib_api::STANDARD_IO_EFFECT_OWNER),
            effect: call.effect.name,
            argument: call.argument,
        },
        MirExprKindJson::Handle { target, handler } => MirExprKind::Handle {
            target,
            handler: convert_handler_decl(handler),
        },
        MirExprKindJson::Resume { value } => MirExprKind::Resume { value },
        MirExprKindJson::EffectBlock { body } => MirExprKind::EffectBlock { body },
        MirExprKindJson::Async { .. } => MirExprKind::Unknown,
        MirExprKindJson::Await { .. } => MirExprKind::Unknown,
        MirExprKindJson::Unsafe { body } => MirExprKind::Unsafe { body },
        MirExprKindJson::Asm {
            template,
            outputs,
            inputs,
            clobbers,
            options,
        } => MirExprKind::Asm {
            template,
            outputs: convert_asm_outputs(outputs),
            inputs: convert_asm_inputs(inputs),
            clobbers,
            options: convert_asm_options(options),
        },
        MirExprKindJson::LlvmIr {
            result_type,
            result_abi,
            template,
            inputs,
            input_types,
        } => MirExprKind::LlvmIr {
            result_type,
            result_abi,
            template,
            inputs,
            input_types,
        },
        MirExprKindJson::FieldAccess { target, field } => {
            MirExprKind::FieldAccess { target, field }
        }
        MirExprKindJson::TupleAccess { target, index } => {
            MirExprKind::TupleAccess { target, index }
        }
        MirExprKindJson::Tuple { elements } => MirExprKind::Tuple { elements },
        MirExprKindJson::Array { elements } => MirExprKind::Array { elements },
        MirExprKindJson::ArrayRepeat { value, length } => MirExprKind::ArrayRepeat { value, length },
        MirExprKindJson::Record { fields, type_name, .. } => MirExprKind::Record { fields, type_name },
        MirExprKindJson::Index { target, index } => MirExprKind::Index { target, index },
        MirExprKindJson::Identifier { ident } => MirExprKind::Identifier {
            summary: value_summary(ident),
        },
        MirExprKindJson::ExternAddress { .. } => MirExprKind::Unknown,
        MirExprKindJson::FunctionAddress { function } => MirExprKind::FunctionAddress { function },
        MirExprKindJson::Literal { value } => convert_wire_literal(value),
        MirExprKindJson::Unknown => MirExprKind::Unknown,
    }
}

/// `TryFrom` boundary for converting shared pilot variants to backend MIR.
fn convert_pilot_expr_kind(kind: MirPilotExprKind) -> MirExprKind {
    match MirExprKind::try_from(kind) {
        Ok(kind) => kind,
        Err(never) => match never {},
    }
}

// Use `TryFrom` at the Track A migration boundary so additional variants can be validated as the subset grows.
#[allow(clippy::infallible_try_from)]
impl TryFrom<MirPilotExprKind> for MirExprKind {
    type Error = std::convert::Infallible;

    fn try_from(kind: MirPilotExprKind) -> Result<Self, Self::Error> {
        Ok(match kind {
            MirPilotExprKind::Call { callee, args } => Self::Call { callee, args },
            MirPilotExprKind::Literal { value } => Self::Literal {
                summary: value_summary(scalar_literal_value(value)),
            },
            MirPilotExprKind::Match { target, arms } => Self::Match {
                target,
                arms: arms.into_iter().map(convert_match_arm).collect(),
                lowering: None,
            },
            MirPilotExprKind::PerformCall { call } => Self::PerformCall {
                effect_op_id: call.effect_op_id,
                standard_io: call.owner.as_deref()
                    == Some(reml_contracts::stdlib_api::STANDARD_IO_EFFECT_OWNER),
                effect: call.effect.name,
                argument: call.argument,
            },
            MirPilotExprKind::Handle { target, handler } => Self::Handle {
                target,
                handler: convert_handler_decl(handler),
            },
            MirPilotExprKind::Resume { value } => Self::Resume { value },
            MirPilotExprKind::EffectBlock { body } => Self::EffectBlock { body },
            MirPilotExprKind::Unsafe { body } => Self::Unsafe { body },
            MirPilotExprKind::Asm {
                template,
                outputs,
                inputs,
                clobbers,
                options,
            } => Self::Asm {
                template,
                outputs: convert_asm_outputs(outputs),
                inputs: convert_asm_inputs(inputs),
                clobbers,
                options: convert_asm_options(options),
            },
            MirPilotExprKind::LlvmIr {
                result_type,
                result_abi,
                template,
                inputs,
                input_types,
            } => Self::LlvmIr {
                result_type,
                result_abi,
                template,
                inputs,
                input_types,
            },
        })
    }
}

impl TryFrom<MirFunctionEnvelope<MirPilotExpr>> for MirFunction {
    type Error = MirPilotSubsetError;

    fn try_from(function: MirFunctionEnvelope<MirPilotExpr>) -> Result<Self, Self::Error> {
        let mut builder = MirFunction::new(function.name, "ccc");
        builder.capability_requirements = launch_requirements(function.capability_requirements);
        builder.is_public = function.is_public;
        builder.span = Some(MirSourceSpan {
            start: function.span.start,
            end: function.span.end,
        });
        for MirParameter { name, ty, .. } in function.params {
            builder.param_type_tokens.push(ty.clone());
            builder = builder.with_param_named(Some(name), parse_reml_value_type(&ty));
        }
        builder.generic_layout_params = function.generic_layout_params;
        builder.return_type_token = Some(function.return_type.clone());
        builder = builder.with_return(parse_reml_value_type(&function.return_type));
        for attribute in function.attributes {
            builder = builder.with_attribute(attribute);
        }
        let exprs = function
            .exprs
            .into_iter()
            .map(|expr| MirExpr {
                id: expr.id,
                span: None,
                ty: expr.ty,
                std_api_id: None,
                runtime_call_id: None,
                kind: convert_pilot_expr_kind(expr.kind),
            })
            .collect::<Vec<_>>();
        builder.match_plans = extract_match_plans(&exprs);
        Ok(builder.with_exprs(Some(function.body), exprs))
    }
}

fn launch_requirements(
    requirements: Vec<reml_mir::MirCapabilityRequirement>,
) -> Vec<(String, CapabilityStage)> {
    requirements
        .into_iter()
        .filter_map(|requirement| {
            Some((requirement.id?, CapabilityStage::parse(&requirement.stage)?))
        })
        .collect()
}

impl From<MirSpan> for MirSourceSpan {
    fn from(span: MirSpan) -> Self {
        Self {
            start: span.start,
            end: span.end,
        }
    }
}

fn scalar_literal_value(literal: MirScalarLiteral) -> Value {
    match literal {
        MirScalarLiteral::Int { value, raw, base } => serde_json::json!({
            "kind": "int",
            "value": value,
            "raw": raw,
            "base": match base {
                MirIntBase::Base2 => "base2",
                MirIntBase::Base8 => "base8",
                MirIntBase::Base10 => "base10",
                MirIntBase::Base16 => "base16",
            },
        }),
        MirScalarLiteral::Float { raw } => serde_json::json!({"kind": "float", "raw": raw}),
        MirScalarLiteral::Char { value } => {
            serde_json::json!({"kind": "char", "value": value})
        }
        MirScalarLiteral::String { value, string_kind } => serde_json::json!({
            "kind": "string",
            "value": value,
            "string_kind": match string_kind {
                MirStringKind::Normal => "normal",
                MirStringKind::Raw => "raw",
                MirStringKind::Multiline => "multiline",
                MirStringKind::C => "c",
            },
        }),
        MirScalarLiteral::Bool { value } => {
            serde_json::json!({"kind": "bool", "value": value})
        }
        MirScalarLiteral::Unit => serde_json::json!({"kind": "unit"}),
    }
}

fn convert_cast_target(target: MirCastTargetJson) -> MirCastTarget {
    match target {
        MirCastTargetJson::SignedInt { bits } => MirCastTarget::SignedInt { bits },
        MirCastTargetJson::UnsignedInt { bits } => MirCastTarget::UnsignedInt { bits },
        MirCastTargetJson::Float { bits } => MirCastTarget::Float { bits },
        MirCastTargetJson::Bool => MirCastTarget::Bool,
        MirCastTargetJson::Char => MirCastTarget::Char,
    }
}

/// Converts a JSON statement to `MirStmt`.
fn convert_stmt(stmt: MirStmtJson) -> MirStmt {
    let kind = match stmt.kind {
        MirStmtKindJson::Let {
            pattern,
            value,
            mutable,
        } => MirStmtKind::Let {
            pattern: convert_pattern(pattern),
            value,
            mutable,
        },
        MirStmtKindJson::Expr { expr } => MirStmtKind::Expr { expr },
        MirStmtKindJson::Assign { target, value } => MirStmtKind::Assign { target, value },
        MirStmtKindJson::Defer { expr } => MirStmtKind::Defer { expr },
        MirStmtKindJson::Expect { condition } | MirStmtKindJson::Require { condition } => {
            MirStmtKind::Expr { expr: condition }
        }
    };
    MirStmt { kind }
}

/// Converts a match lowering plan to its internal representation.
fn convert_match_lowering(plan: MatchLoweringPlanJson) -> MatchLoweringPlan {
    MatchLoweringPlan {
        owner: plan.owner,
        target_type: plan.target_type,
        arm_count: plan.arm_count,
        arms: plan
            .arms
            .into_iter()
            .map(|arm| MatchArmLowering {
                pattern: convert_pattern_lowering(arm.pattern),
                has_guard: arm.has_guard,
                alias: arm.alias,
            })
            .collect(),
    }
}

/// Converts a pattern lowering plan to its internal representation.
fn convert_pattern_lowering(pattern: PatternLoweringJson) -> PatternLowering {
    PatternLowering {
        label: pattern.label,
        miss_on_none: pattern.miss_on_none,
        always_matches: pattern.always_matches,
        children: pattern
            .children
            .into_iter()
            .map(convert_pattern_lowering)
            .collect(),
    }
}

/// Converts a match arm to its internal representation.
fn convert_match_arm(arm: SharedMatchArm) -> MirMatchArm {
    MirMatchArm {
        pattern: convert_pattern(arm.pattern),
        guard: arm.guard,
        alias: arm.alias,
        body: arm.body,
    }
}

/// Converts pattern JSON to its internal representation.
fn convert_pattern(pattern: SharedPattern) -> MirPattern {
    let mut kind = convert_shared_pattern_kind(pattern.kind);
    if pattern
        .ty
        .as_deref()
        .is_some_and(|ty| ty.starts_with("TryCollectError<"))
    {
        if let MirPatternKind::Constructor { name, .. } = &mut kind {
            if matches!(name.as_str(), "Item" | "Collector" | "Iter") {
                *name = format!("TryCollectError::{name}");
            }
        }
    }
    MirPattern {
        ty: pattern.ty,
        kind,
    }
}

/// Converts a shared pattern to its internal representation.
fn convert_shared_pattern_kind(pattern: SharedPatternKind) -> MirPatternKind {
    match pattern {
        SharedPatternKind::Active(call) => MirPatternKind::Active(MirActivePatternCall {
            name: call.name,
            kind: match call.kind {
                SharedActivePatternKind::Partial => ActivePatternKind::Partial,
                SharedActivePatternKind::Total => ActivePatternKind::Total,
            },
            argument: call.argument.map(|value| Box::new(convert_pattern(*value))),
            input_binding: call.input_binding,
            miss_target: call.miss_target.map(|_| MirJumpTarget::NextArm),
        }),
        SharedPatternKind::Tagged(pattern) => convert_shared_tagged_pattern_kind(pattern),
    }
}

fn convert_shared_tagged_pattern_kind(pattern: SharedTaggedPatternKind) -> MirPatternKind {
    match pattern {
        SharedTaggedPatternKind::Wildcard => MirPatternKind::Wildcard,
        SharedTaggedPatternKind::Var { name } => MirPatternKind::Var { name },
        SharedTaggedPatternKind::Literal { value } => MirPatternKind::Literal {
            summary: value_summary(scalar_literal_value(value)),
        },
        SharedTaggedPatternKind::Tuple { elements } => MirPatternKind::Tuple {
            elements: elements.into_iter().map(convert_pattern).collect(),
        },
        SharedTaggedPatternKind::Record { fields, has_rest } => MirPatternKind::Record {
            fields: fields
                .into_iter()
                .map(|field| MirPatternRecordField {
                    key: field.key,
                    value: field.value.map(|value| Box::new(convert_pattern(*value))),
                })
                .collect(),
            has_rest,
        },
        SharedTaggedPatternKind::Constructor { name, args } => MirPatternKind::Constructor {
            name,
            args: args.into_iter().map(convert_pattern).collect(),
        },
        SharedTaggedPatternKind::Binding { name, pattern } => MirPatternKind::Binding {
            name,
            pattern: Box::new(convert_pattern(*pattern)),
        },
        SharedTaggedPatternKind::Or { variants } => MirPatternKind::Or {
            variants: variants.into_iter().map(convert_pattern).collect(),
        },
        SharedTaggedPatternKind::Slice(spec) => MirPatternKind::Slice(convert_slice_pattern(spec)),
        SharedTaggedPatternKind::Range {
            start,
            end,
            inclusive,
        } => MirPatternKind::Range {
            start: start.map(|value| Box::new(convert_pattern(*value))),
            end: end.map(|value| Box::new(convert_pattern(*value))),
            inclusive,
        },
        SharedTaggedPatternKind::Regex { pattern } => MirPatternKind::Regex { pattern },
    }
}

/// Converts a slice pattern to its internal representation.
fn convert_slice_pattern(pattern: SharedSlicePattern) -> MirSlicePattern {
    MirSlicePattern {
        head: pattern.head.into_iter().map(convert_pattern).collect(),
        rest: pattern.rest.map(|rest| MirSliceRest {
            binding: rest.binding,
        }),
        tail: pattern.tail.into_iter().map(convert_pattern).collect(),
    }
}

/// Formats the branch plan for a match expression.
fn extract_match_plans(exprs: &[MirExpr]) -> Vec<String> {
    let mut plans = Vec::new();
    for expr in exprs {
        if let MirExprKind::Match { arms, lowering, .. } = &expr.kind {
            let pattern_labels: Vec<String> = arms
                .iter()
                .map(|arm| summarize_pattern(&arm.pattern))
                .collect();
            let lowering_label = lowering
                .as_ref()
                .and_then(|l| l.target_type.clone())
                .unwrap_or_else(|| "unknown".into());
            let arm_with_guard = arms.iter().filter(|arm| arm.guard.is_some()).count();
            let plan = format!(
                "match#{} ty={} arms={} guard_arms={} patterns=[{}]",
                expr.id,
                lowering_label,
                arms.len(),
                arm_with_guard,
                pattern_labels.join("|")
            );
            plans.push(plan);
        }
    }
    plans
}

/// Formats a value summary for logging.
fn value_summary(value: Value) -> String {
    match value {
        Value::String(text) => text,
        Value::Number(num) => num.to_string(),
        Value::Bool(flag) => flag.to_string(),
        other => other.to_string(),
    }
}

/// Converts a handler declaration to its internal representation.
fn convert_handler_decl(handler: SharedHandlerDecl) -> MirHandlerDecl {
    MirHandlerDecl {
        name: handler.owner.unwrap_or(handler.name),
        entries: handler
            .entries
            .into_iter()
            .map(convert_handler_entry)
            .collect(),
    }
}

/// Converts a handler entry to its internal representation.
fn convert_handler_entry(entry: SharedHandlerEntry) -> MirHandlerEntry {
    match entry {
        SharedHandlerEntry::Operation {
            name, params, body, ..
        } => MirHandlerEntry::Operation {
            name,
            params: params
                .into_iter()
                .map(|param| MirHandlerParam {
                    name: param.name,
                    ty: param.ty,
                })
                .collect(),
            body,
        },
        SharedHandlerEntry::Return {
            value_ident, body, ..
        } => MirHandlerEntry::Return { value_ident, body },
    }
}

fn convert_asm_outputs(outputs: Vec<SharedAsmOutput>) -> Vec<MirAsmOutput> {
    outputs
        .into_iter()
        .map(|output| MirAsmOutput {
            constraint: output.constraint,
            target: output.target,
            operand_type: output.operand_type,
            writeback: output.writeback,
        })
        .collect()
}

fn convert_asm_inputs(inputs: Vec<SharedAsmInput>) -> Vec<MirAsmInput> {
    inputs
        .into_iter()
        .map(|input| MirAsmInput {
            constraint: input.constraint,
            expr: input.expr,
            operand_type: input.operand_type,
        })
        .collect()
}

fn convert_asm_options(options: Vec<SharedAsmOption>) -> Vec<String> {
    options
        .into_iter()
        .map(|option| {
            match option {
                SharedAsmOption::Volatile => "volatile",
                SharedAsmOption::SideEffect => "sideeffect",
                SharedAsmOption::AlignStack => "alignstack",
                SharedAsmOption::AlignStackAlias => "align_stack",
            }
            .to_string()
        })
        .collect()
}

fn convert_lambda_params(params: Vec<SharedLambdaParam>) -> Vec<MirLambdaParam> {
    params
        .into_iter()
        .map(|param| MirLambdaParam {
            name: param.name,
            ty: param.ty,
        })
        .collect()
}

fn convert_lambda_captures(captures: Vec<SharedLambdaCapture>) -> Vec<MirLambdaCapture> {
    captures
        .into_iter()
        .map(|capture| MirLambdaCapture {
            name: capture.name,
            ty: capture.ty,
            mutable: capture.mutable,
        })
        .collect()
}

fn convert_wire_literal(value: Value) -> MirExprKind {
    match serde_json::from_value(value.clone()) {
        Ok(literal) => convert_pilot_expr_kind(MirPilotExprKind::Literal { value: literal }),
        Err(_) if is_deferred_composite_literal(&value) => MirExprKind::Literal {
            summary: value_summary(value),
        },
        Err(_) => MirExprKind::Unknown,
    }
}

fn convert_ffi_signature(binding: &SharedExternBinding) -> FfiCallSignature {
    FfiCallSignature {
        name: binding.symbol.clone(),
        calling_conv: binding
            .calling_convention
            .clone()
            .unwrap_or_else(|| "c".to_string()),
        args: binding
            .params
            .iter()
            .map(|param| parse_reml_type(&param.ty))
            .collect(),
        ret: binding
            .return_type
            .as_deref()
            .filter(|ty| {
                reml_mir::c_scalar::CReturnType::from_type_token(ty)
                    != Some(reml_mir::c_scalar::CReturnType::Void)
            })
            .map(parse_reml_type),
        variadic: binding.varargs,
        ownership_contracts: binding.ownership_contracts.clone(),
    }
}

fn attach_referenced_externs(
    mut builder: MirFunction,
    exprs: &[MirExprJson],
    externs: &[SharedExternBinding],
    c_structs: &[super::CStructDeclaration],
) -> MirFunction {
    let referenced_externs = exprs
        .iter()
        .filter_map(|expr| match &expr.kind {
            MirExprKindJson::Call {
                extern_binding: Some(binding),
                ..
            } => Some(binding.as_str()),
            MirExprKindJson::ExternAddress { binding } => Some(binding.as_str()),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    for binding in externs.iter().filter(|binding| {
        referenced_externs.contains(binding.name.as_str())
            && !binding.varargs
            && unsupported_extern_contract_reason(binding, c_structs).is_none()
    }) {
        if super::aggregate_ffi::AggregateCall::describe(binding, c_structs).is_none() {
            builder = builder.with_ffi_call(convert_ffi_signature(binding));
        }
    }
    builder
}

fn collect_extern_callees<'a>(
    exprs: &[MirExprJson],
    externs: &'a [SharedExternBinding],
    c_structs: &[super::CStructDeclaration],
) -> BTreeMap<usize, &'a SharedExternBinding> {
    let supported = externs
        .iter()
        .filter(|binding| unsupported_extern_contract_reason(binding, c_structs).is_none())
        .map(|binding| (binding.name.as_str(), binding))
        .collect::<BTreeMap<_, _>>();
    exprs
        .iter()
        .filter_map(|expr| match &expr.kind {
            MirExprKindJson::Call {
                callee,
                extern_binding: Some(binding),
                ..
            } => supported
                .get(binding.as_str())
                .map(|binding| (*callee, *binding)),
            MirExprKindJson::ExternAddress { binding } => supported
                .get(binding.as_str())
                .filter(|binding| binding.c_address_signature().is_some())
                .map(|binding| (expr.id, *binding)),
            _ => None,
        })
        .collect::<BTreeMap<_, _>>()
}

fn convert_expr(
    expr: MirExprJson,
    external: Option<&SharedExternBinding>,
    c_structs: &[super::CStructDeclaration],
) -> MirExpr {
    use reml_mir::c_scalar::{CObjectPointer, CParameterType};

    let id = expr.id;
    let kind = match (expr.kind, external) {
        (
            MirExprKindJson::Identifier { .. } | MirExprKindJson::ExternAddress { .. },
            Some(binding),
        ) => MirExprKind::ExternCallee {
            aggregate: super::aggregate_ffi::AggregateCall::describe(binding, c_structs).map(Box::new),
            signature: Box::new(convert_ffi_signature(binding)),
            owned: super::owned_extern_return(binding),
            address_result: binding.return_type.as_deref().and_then(|token| {
                use reml_mir::c_scalar::{c_address_nullability, CObjectPointer};
                CObjectPointer::from_type_token(token)
                    .or_else(|| c_address_nullability(token).map(CObjectPointer::opaque))
            }),
            checked_function_pointer_result: binding.return_type.as_deref().is_some_and(|token| {
                reml_mir::c_scalar::CFunctionPointer::from_type_token(token).is_some()
            }),
            pointer_arguments: binding
                .params
                .iter()
                .enumerate()
                .filter_map(
                    |(index, _)| match super::extern_parameter(binding, index, c_structs)? {
                        CParameterType::Scalar(_) => None,
                        // 関数の番地も、C ポインタと同じ番地として渡す。
                        CParameterType::FunctionPointer(_) => {
                            Some((index, CParameterType::Address(CObjectPointer::opaque(false))))
                        }
                        CParameterType::NullableFunctionPointer(_) => {
                            Some((index, CParameterType::Address(CObjectPointer::opaque(true))))
                        }
                        pointer => Some((index, pointer)),
                    },
                )
                .collect(),
        },
        (kind, _) => convert_expr_kind(kind),
    };
    MirExpr {
        id,
        span: expr.span.map(MirSourceSpan::from),
        ty: expr.ty,
        std_api_id: expr.std_api_id,
        runtime_call_id: expr.runtime_call_id,
        kind,
    }
}

impl MirModuleSpec {
    /// Builds a list of MIR functions from the JSON specification.
    pub(super) fn into_functions(self) -> Result<Vec<MirFunction>, MirPilotSubsetError> {
        let externs = self.externs;
        let c_structs = self.c_structs;
        let mut functions = self
            .functions
            .into_iter()
            .map(|function| Ok(function_envelope_into_mir(function, &externs, &c_structs)))
            .collect::<Result<Vec<_>, MirPilotSubsetError>>()?;
        append_unique_active_patterns(&mut functions, self.active_patterns, &externs, &c_structs);
        Ok(functions)
    }
}

fn append_unique_active_patterns(
    functions: &mut Vec<MirFunction>,
    active_patterns: Vec<SharedActivePatternEnvelope<MirExprJson>>,
    externs: &[SharedExternBinding],
    c_structs: &[super::CStructDeclaration],
) {
    let mut names = BTreeSet::new();
    for function in functions.iter() {
        names.insert(function.name.clone());
    }
    for active in active_patterns {
        let function = active_pattern_into_mir(active, externs, c_structs);
        if names.insert(function.name.clone()) {
            functions.push(function);
        }
    }
}
