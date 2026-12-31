//! Handles basic blocks and ownership for function exits and effect blocks.

use super::*;

#[derive(Clone, Debug)]
pub(super) enum ReturnAbi {
    Direct(String),
    Boxed,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Scope {
    pub(super) defers: Vec<MirExprId>,
    pub(super) effect_defers: HashMap<MirExprId, effect_defer::Registration>,
    pub(super) io_owner_defers: Vec<(String, String)>,
    pub(super) handler_cells: Vec<handler_cells::Owner>,
    pub(super) abandon_defers: Vec<String>,
    /// `temporaries` のうち、放棄に備えて登録したものの記録。
    pub(super) temporary_defers: Vec<String>,
    pub(super) storage_loan_defers: HashMap<String, (String, String)>,
    pub(super) temporaries: Vec<(MirExprId, String)>,
    pub(super) borrowed_bindings: bool,
    pub(super) owned_match_target: Option<String>,
    pub(super) match_payloads: BTreeMap<String, String>,
    pub(super) raw_owner_slot: Option<String>,
    pub(super) stack_owned_fields: Vec<String>,
}

pub(super) fn value_positions(
    body: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
) -> HashSet<MirExprId> {
    let mut pending = vec![body];
    pending.extend(expr_map.values().filter_map(|expr| match expr.kind {
        MirExprKind::Return { value } => value,
        _ => None,
    }));
    let mut positions = HashSet::new();
    while let Some(id) = pending.pop() {
        if !positions.insert(id) {
            continue;
        }
        match expr_map.get(&id).map(|expr| &expr.kind) {
            Some(MirExprKind::Block {
                tail: Some(tail), ..
            }) => pending.push(*tail),
            Some(MirExprKind::IfElse {
                then_branch,
                else_branch,
                ..
            }) => {
                pending.extend([*then_branch, *else_branch]);
            }
            Some(MirExprKind::Match { arms, .. }) => {
                pending.extend(arms.iter().map(|arm| arm.body));
            }
            Some(MirExprKind::EffectBlock { body } | MirExprKind::Unsafe { body }) => {
                pending.push(*body);
            }
            _ => {}
        }
    }
    positions
}

pub(super) fn unsupported(id: MirExprId, ssa: &LlvmBuilder) {
    ssa.record_recovery_error(
        "backend.lowering.return_context_unsupported",
        "関数から退出する制御フローの基本ブロック",
        &format!("MIR 式 {id}"),
        "この位置の早期退出は基本ブロックへ変換できません",
    );
}

pub(super) fn lower_condition(
    label: &mut String,
    id: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    blocks: &mut Vec<BasicBlock>,
    llvm_blocks: &mut Vec<LlvmBlock>,
) -> Option<(String, Vec<LlvmInstr>)> {
    if !requires_scope_blocks(id, expr_map, ssa) {
        return Some(emit_bool_expr(id, expr_map, ssa));
    }
    // Lower short-circuit conditions so the inner and outer conditions share the same entry.
    let tested = format!("{label}.expr{id}.test");
    let (condition_blocks, llvm_condition_blocks, operand, terminated) =
        lower_expr_to_operand_blocks(
            std::mem::replace(label, tested.clone()),
            id,
            expr_map,
            ssa,
            &tested,
            None,
        );
    blocks.extend(condition_blocks);
    llvm_blocks.extend(llvm_condition_blocks);
    if terminated {
        return None;
    }
    let (operand, ty) = recover_missing_body_operand(operand, ssa);
    let bool_type = ssa.bool_type();
    let value = coerce_emitted_value_to_llvm_type(
        EmittedValue {
            ty,
            operand,
            instrs: Vec::new(),
        },
        &bool_type,
        None,
        ssa,
        "condition",
    );
    Some((value.operand, value.instrs))
}

/// Evaluates subexpressions in source order and uses the existing value lowering on paths that continue.
pub(super) fn lower_operands(
    label: String,
    expr: &MirExpr,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    next_label: &str,
    defer_lifo: Option<&[MirExprId]>,
) -> Option<OperandBlockLowering> {
    let inputs = match &expr.kind {
        MirExprKind::Call { callee, args } => {
            value::call::operand_to_evaluate(*callee, expr.std_api_id, expr_map, ssa)
                .into_iter()
                .chain(
                    args.iter()
                        .copied()
                        .filter(|arg| !c_structs::is_memory_order(*callee, *arg, expr_map)),
                )
                .collect()
        }
        MirExprKind::Identifier { .. } if ssa.panic_propagation => Vec::new(),
        // The target is evaluated by the generated thunk after the handler is installed.
        MirExprKind::Handle { .. } => Vec::new(),
        MirExprKind::Binary {
            left,
            right,
            operator,
        } => {
            if matches!(operator.as_str(), "&&" | "and" | "||" | "or") {
                return Some(lower_short_circuit(
                    label, expr, *left, *right, expr_map, ssa, next_label,
                ));
            }
            vec![*left, *right]
        }
        MirExprKind::Index { target, index } => {
            inline_aggregate::element_operands(expr.id, expr_map, ssa)
                .unwrap_or_else(|| vec![*target, *index])
        }
        MirExprKind::AsCast { expr, .. }
        | MirExprKind::Propagate { expr }
        | MirExprKind::PerformCall { argument: expr, .. }
        | MirExprKind::Resume { value: expr }
        | MirExprKind::Panic {
            argument: Some(expr),
        }
        | MirExprKind::FieldAccess { target: expr, .. }
        | MirExprKind::ArrayLength { target: expr }
        | MirExprKind::ArrayRepeat { value: expr, .. }
        | MirExprKind::TupleAccess { target: expr, .. } => vec![*expr],
        MirExprKind::IterOpen { source } | MirExprKind::IterNext { cursor: source } => {
            vec![*source]
        }
        MirExprKind::FormatCall { args, .. }
        | MirExprKind::Tuple { elements: args }
        | MirExprKind::Array { elements: args } => args.clone(),
        MirExprKind::Record { fields, .. } => {
            inline_aggregate::literal_operands(&expr.ty, fields, expr_map, ssa)
        }
        _ => return None,
    };
    if inputs.iter().copied().collect::<HashSet<_>>().len() != inputs.len() {
        return None;
    }
    let mark = ssa
        .return_scopes
        .last()
        .expect("有効なスコープ")
        .temporaries
        .len();
    let mut step = label;
    let mut blocks = Vec::new();
    let mut llvm_blocks = Vec::new();
    let mut operands = HashMap::new();
    let registered = ssa
        .return_scopes
        .last()
        .expect("有効なスコープ")
        .temporary_defers
        .len();
    // 後の引数が中断しうるときだけ、評価済みの一時値を放棄に備えて登録する。
    let last_suspending = ssa
        .releases_when_abandoned
        .then(|| {
            inputs
                .iter()
                .rposition(|id| abandonment::may_suspend(*id, expr_map, ssa))
        })
        .flatten();
    for (index, id) in inputs.into_iter().enumerate() {
        let following = format!("{step}.expr{}.operand{index}", expr.id);
        let (child, llvm_child, operand, terminated) =
            lower_expr_to_operand_blocks(step, id, expr_map, ssa, &following, None);
        blocks.extend(child);
        llvm_blocks.extend(llvm_child);
        if terminated {
            let scope = ssa.return_scopes.last_mut().expect("有効なスコープ");
            scope.temporaries.truncate(mark);
            scope.temporary_defers.truncate(registered);
            return Some((blocks, llvm_blocks, None, true));
        }
        let (operand, ty) = recover_missing_body_operand(operand, ssa);
        ssa.return_scopes
            .last_mut()
            .expect("有効なスコープ")
            .temporaries
            .push((id, operand.clone()));
        if last_suspending.is_some_and(|last| index < last) {
            let instrs = abandonment::register_temporary(id, &operand, expr_map, ssa);
            if !instrs.is_empty() {
                let next = format!("{following}.held");
                blocks.push(BasicBlock {
                    label: following.clone(),
                    instrs: vec![format!("hold operand#{id}")],
                    terminator: format!("br {next}"),
                });
                llvm_blocks.push(LlvmBlock {
                    label: following,
                    instrs,
                    terminator: LlvmTerminator::Br {
                        target: next.clone(),
                    },
                });
                operands.insert(id, (ty, operand));
                step = next;
                continue;
            }
        }
        operands.insert(id, (ty, operand));
        step = following;
    }
    let held = ssa
        .return_scopes
        .last_mut()
        .expect("有効なスコープ")
        .temporary_defers
        .split_off(registered);
    if !held.is_empty() {
        let next = format!("{step}.evaluated");
        blocks.push(BasicBlock {
            label: step.clone(),
            instrs: vec![format!("release holds of expr#{}", expr.id)],
            terminator: format!("br {next}"),
        });
        llvm_blocks.push(LlvmBlock {
            label: step,
            instrs: abandonment::unregister(&held, ssa),
            terminator: LlvmTerminator::Br {
                target: next.clone(),
            },
        });
        step = next;
    }
    ssa.return_scopes
        .last_mut()
        .expect("有効なスコープ")
        .temporaries
        .truncate(mark);
    let outer = std::mem::replace(&mut ssa.evaluated_operands, operands);
    if matches!(
        expr.kind,
        MirExprKind::Panic { .. } | MirExprKind::Propagate { .. }
    ) {
        let (suffix, suffix_llvm, operand, terminated) =
            lower_expr_to_operand_blocks(step, expr.id, expr_map, ssa, next_label, defer_lifo);
        ssa.evaluated_operands = outer;
        blocks.extend(suffix);
        llvm_blocks.extend(suffix_llvm);
        return Some((blocks, llvm_blocks, operand, terminated));
    }
    if ssa.panic_propagation
        && (matches!(
            expr.kind,
            MirExprKind::Call { .. } | MirExprKind::Identifier { .. }
        ) || panic_flow::primitive_can_panic(expr))
    {
        let (suffix, code, result, terminated) =
            panic_flow::emit_checked_blocks(step, expr, expr_map, ssa, next_label);
        ssa.evaluated_operands = outer;
        blocks.extend(suffix);
        llvm_blocks.extend(code);
        return Some((blocks, llvm_blocks, result, terminated));
    }
    let mut value = emit_value_expr(expr.id, expr_map, ssa);
    abandonment::hold_across_calls(expr, &mut value.instrs, None, expr_map, ssa);
    ssa.evaluated_operands = outer;
    if expr.ty == "Never" {
        let terminal = LlvmBlock {
            label: step,
            instrs: value.instrs,
            terminator: LlvmTerminator::Unreachable.with_debug_expr_id(expr.id),
        };
        blocks.push(llvm_block_to_basic_block(&terminal));
        llvm_blocks.push(terminal);
        return Some((blocks, llvm_blocks, None, true));
    }
    blocks.push(BasicBlock {
        label: step.clone(),
        instrs: vec![format!("exec expr#{}", expr.id)],
        terminator: format!("br {next_label}"),
    });
    llvm_blocks.push(LlvmBlock {
        label: step,
        instrs: value.instrs,
        terminator: LlvmTerminator::Br {
            target: next_label.to_owned(),
        }
        .with_debug_expr_id(expr.id),
    });
    Some((blocks, llvm_blocks, Some((value.operand, value.ty)), false))
}

fn lower_short_circuit(
    label: String,
    expr: &MirExpr,
    left: MirExprId,
    right: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    next_label: &str,
) -> OperandBlockLowering {
    let MirExprKind::Binary { operator, .. } = &expr.kind else {
        unreachable!()
    };
    let is_or = matches!(operator.as_str(), "||" | "or");
    let id = (0..=usize::MAX)
        .rev()
        .find(|id| !expr_map.contains_key(id))
        .expect("空き式 ID");
    let literal = MirExpr {
        id,
        span: expr.span,
        ty: "Bool".into(),
        std_api_id: None,
        runtime_call_id: None,
        kind: MirExprKind::Literal {
            summary: format!(r#"{{"kind":"bool","value":{is_or}}}"#),
        },
    };
    let mut expr_map = expr_map.clone();
    expr_map.insert(id, &literal);
    let (then_branch, else_branch) = if is_or { (id, right) } else { (right, id) };
    lower_if_else_to_operand_blocks(
        IfElseOperandBlockInput {
            label,
            body: expr.id,
            condition: left,
            then_branch,
            else_branch,
            expr_map: &expr_map,
            next_label,
        },
        ssa,
    )
}

pub(super) fn contains_scoped_exit(
    root: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> bool {
    contains(root, expr_map, |expr| is_scoped_exit(expr, ssa))
}

pub(super) fn is_scoped_exit(expr: &MirExpr, ssa: &LlvmBuilder) -> bool {
    let kind = &expr.kind;
    matches!(
        kind,
        MirExprKind::Return { .. }
            | MirExprKind::LoopControl { .. }
            | MirExprKind::BreakValue { .. }
    ) || !ssa.is_wasm_target() && expr.ty == "Never" && matches!(kind, MirExprKind::Call { .. })
        || matches!(kind, MirExprKind::Propagate { .. })
        || ssa.panic_propagation
            && match kind {
                MirExprKind::Panic { .. } | MirExprKind::Call { .. } => true,
                MirExprKind::Identifier { summary } => extract_local_name_from_summary(summary)
                    .is_some_and(|name| ssa.resolve_module_binding(&name).is_some()),
                // 途中の一時値を登録できるよう、中断する前にブロックを分ける。
                MirExprKind::PerformCall { .. } if ssa.releases_when_abandoned => true,
                _ => panic_flow::primitive_can_panic(expr),
            }
}

pub(super) fn contains_effect_scope(
    root: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
) -> bool {
    contains(root, expr_map, |expr| {
        matches!(
            expr.kind,
            MirExprKind::EffectBlock { .. } | MirExprKind::Unsafe { .. }
        )
    })
}

pub(super) fn contains_block_lowered_value(
    root: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
) -> bool {
    contains(root, expr_map, |expr| {
        matches!(
            expr.kind,
            MirExprKind::Match { .. } | MirExprKind::Loop { .. } | MirExprKind::WhileMatch { .. }
        )
    })
}

pub(super) fn requires_scope_blocks(
    root: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> bool {
    contains(root, expr_map, |expr| {
        matches!(
            expr.kind,
            MirExprKind::Match { .. } | MirExprKind::Loop { .. } | MirExprKind::WhileMatch { .. }
        ) || (ssa.return_abi.is_some() && is_scoped_exit(expr, ssa))
    }) || (ssa.has_effect_scope && contains_effect_scope(root, expr_map))
}

pub(super) fn contains(
    root: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    predicate: impl Fn(&MirExpr) -> bool,
) -> bool {
    fn visit(
        id: MirExprId,
        expr_map: &HashMap<MirExprId, &MirExpr>,
        seen: &mut HashSet<MirExprId>,
        predicate: &impl Fn(&MirExpr) -> bool,
    ) -> bool {
        if !seen.insert(id) {
            return false;
        }
        let Some(expr) = expr_map.get(&id) else {
            return false;
        };
        if predicate(expr) {
            return true;
        }
        let mut child = |id| visit(id, expr_map, seen, predicate);
        match &expr.kind {
            MirExprKind::Block {
                statements, tail, ..
            } => {
                statements.iter().any(|stmt| match &stmt.kind {
                    MirStmtKind::Let { value, .. } | MirStmtKind::Expr { expr: value } => {
                        child(*value)
                    }
                    MirStmtKind::Assign { target, value } => child(*target) || child(*value),
                    MirStmtKind::Defer { .. } => false,
                }) || tail.is_some_and(child)
            }
            MirExprKind::IfElse {
                condition,
                then_branch,
                else_branch,
            } => child(*condition) || child(*then_branch) || child(*else_branch),
            MirExprKind::While { condition, body } => child(*condition) || child(*body),
            MirExprKind::Match { target, arms, .. } => {
                child(*target)
                    || arms
                        .iter()
                        .any(|arm| arm.guard.is_some_and(&mut child) || child(arm.body))
            }
            MirExprKind::Call { callee, args } => child(*callee) || args.iter().copied().any(child),
            MirExprKind::Binary { left, right, .. } => child(*left) || child(*right),
            MirExprKind::Index { target, index } => child(*target) || child(*index),
            MirExprKind::EffectBlock { body }
            | MirExprKind::Loop { body }
            | MirExprKind::WhileMatch { matched: body }
            | MirExprKind::IterOpen { source: body }
            | MirExprKind::IterNext { cursor: body }
            | MirExprKind::BreakValue { value: body }
            | MirExprKind::Unsafe { body }
            | MirExprKind::AsCast { expr: body, .. }
            | MirExprKind::ArrayLength { target: body }
            | MirExprKind::ArrayRepeat { value: body, .. }
            | MirExprKind::Propagate { expr: body }
            | MirExprKind::FieldAccess { target: body, .. }
            | MirExprKind::TupleAccess { target: body, .. }
            | MirExprKind::PerformCall { argument: body, .. }
            | MirExprKind::Resume { value: body }
            | MirExprKind::Handle { target: body, .. } => child(*body),
            MirExprKind::FormatCall { args, .. }
            | MirExprKind::Tuple { elements: args }
            | MirExprKind::Array { elements: args }
            | MirExprKind::LlvmIr { inputs: args, .. } => args.iter().copied().any(child),
            MirExprKind::Record { fields, .. } => fields.iter().any(|field| child(field.value)),
            MirExprKind::Asm { inputs, .. } => inputs.iter().any(|input| {
                // The statement checks the index of an element that it passes by address.
                match expr_map.get(&input.expr).map(|expr| &expr.kind) {
                    Some(MirExprKind::Index { target, index })
                        if input.constraint.starts_with('*') =>
                    {
                        child(*target) || child(*index)
                    }
                    _ => child(input.expr),
                }
            }),
            MirExprKind::Panic { argument } | MirExprKind::Return { value: argument } => {
                argument.is_some_and(child)
            }
            // Scan closure bodies as independent functions.
            _ => false,
        }
    }

    visit(root, expr_map, &mut HashSet::new(), &predicate)
}

pub(super) fn lower(
    label: String,
    expr_id: MirExprId,
    returned: Option<MirExprId>,
    kind: handle_escape::Kind,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> OperandBlockLowering {
    if ssa.return_abi.is_none() {
        ssa.record_recovery_error(
            "backend.lowering.return_context_unsupported",
            "関数の戻り先",
            "直接的な戻り先を持たない式",
            "この位置の return は制御フローへ変換できません",
        );
        return (Vec::new(), Vec::new(), None, true);
    };

    let mut exit_label = label.clone();
    let (mut blocks, mut llvm_blocks, mut value) = if let Some(id) = returned {
        exit_label = format!("{label}.return{expr_id}");
        let (blocks, llvm_blocks, operand, terminated) =
            lower_expr_to_operand_blocks(label, id, expr_map, ssa, &exit_label, None);
        if terminated {
            return (blocks, llvm_blocks, None, true);
        }
        let (operand, ty) = recover_missing_body_operand(operand, ssa);
        (
            blocks,
            llvm_blocks,
            EmittedValue {
                ty,
                operand,
                instrs: Vec::new(),
            },
        )
    } else {
        (Vec::new(), Vec::new(), emit_unit_value(ssa))
    };

    let source_ty = returned
        .and_then(|id| expr_map.get(&id))
        .map(|expr| expr.ty.as_str());
    let unique_local = returned
        .and_then(|id| direct_local_name(id, expr_map))
        .filter(|_| {
            source_ty.is_some_and(|ty| ssa.ctor_registry.owns_sync(ty))
                || source_ty
                    .and_then(|ty| type_lifecycle(ty, ssa))
                    .is_some_and(|lifecycle| lifecycle.is_declared_unique_pointer())
        });
    if returned.is_some_and(|id| expr_binding_requires_managed_retain(id, expr_map, ssa)) {
        if value.ty == ssa.string_type() {
            value
                .instrs
                .extend(emit_raw_string_owner_call(&value.operand, true, ssa));
        } else if unique_local.is_none() {
            value.instrs.extend(emit_returned_parameter_retain(
                &value.operand,
                &value.ty,
                source_ty,
                ssa,
            ));
        }
    }

    if !ssa.panic_propagation {
        cleanup(expr_map, ssa, unique_local.as_deref(), &mut value.instrs);
        let value = return_carrier(value, source_ty, ssa);
        let operand = (value.ty != "void").then(|| format!("{} {}", value.ty, value.operand));
        let terminator = LlvmTerminator::ExplicitReturn(operand);
        blocks.push(BasicBlock {
            label: exit_label.clone(),
            instrs: vec![format!("return expr#{expr_id}")],
            terminator: terminator.describe(),
        });
        llvm_blocks.push(LlvmBlock {
            label: exit_label,
            instrs: value.instrs,
            terminator: terminator.with_debug_expr_id(expr_id),
        });
        return (blocks, llvm_blocks, None, true);
    }
    llvm_blocks.extend(conclude_local(
        exit_label,
        expr_id,
        value,
        source_ty,
        unique_local.as_deref(),
        kind,
        expr_map,
        ssa,
    ));
    (
        llvm_blocks.iter().map(llvm_block_to_basic_block).collect(),
        llvm_blocks,
        None,
        true,
    )
}

/// 評価を終えた値を戻り値の形にする。
fn return_carrier(
    value: EmittedValue,
    source_ty: Option<&str>,
    ssa: &mut LlvmBuilder,
) -> EmittedValue {
    match ssa.return_abi.clone().expect("関数の戻り値 ABI") {
        ReturnAbi::Direct(ty) => {
            coerce_emitted_value_to_llvm_type(value, &ty, source_ty, ssa, "return")
        }
        ReturnAbi::Boxed => {
            let string_owner = (value.ty == ssa.string_type()).then(|| value.operand.clone());
            let mut boxed = ensure_typed_call_arg_pointer(value, source_ty, ssa);
            if let Some(owner) = string_owner {
                boxed
                    .instrs
                    .extend(emit_raw_string_owner_call(&owner, false, ssa));
            }
            boxed
        }
    }
}

/// 評価を終えた値を戻り値にして、後始末の後に関数から戻る。
pub(super) fn conclude(
    label: String,
    expr_id: MirExprId,
    value: EmittedValue,
    source_ty: Option<&str>,
    kind: handle_escape::Kind,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmBlock> {
    conclude_local(label, expr_id, value, source_ty, None, kind, expr_map, ssa)
}

#[allow(clippy::too_many_arguments)]
fn conclude_local(
    exit_label: String,
    expr_id: MirExprId,
    value: EmittedValue,
    source_ty: Option<&str>,
    unique_local: Option<&str>,
    kind: handle_escape::Kind,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmBlock> {
    let value = return_carrier(value, source_ty, ssa);
    let operand = (value.ty != "void").then(|| format!("{} {}", value.ty, value.operand));
    let cleanup_label = format!("{exit_label}.cleanup");
    let mark = ssa.pending_exit.len();
    if unique_local.is_none() {
        let carrier = if value.ty == ssa.pointer_type()
            && source_ty.and_then(result_ok_type_label).is_some()
        {
            panic_flow::PendingValue::ReturnedResult {
                value: value.operand,
                temporary: None,
            }
        } else if matches!(ssa.return_abi, Some(ReturnAbi::Boxed)) {
            panic_flow::PendingValue::Boxed(value.operand)
        } else {
            panic_flow::PendingValue::Owned(value.operand, source_ty.map(str::to_owned))
        };
        ssa.pending_exit.push(carrier);
    }
    let leave = handle_escape::leave(kind, operand, &cleanup_label, ssa);
    let mut blocks = vec![LlvmBlock {
        label: exit_label,
        instrs: value.instrs,
        terminator: LlvmTerminator::Br {
            target: cleanup_label.clone(),
        },
    }];
    blocks.extend(panic_flow::unwind(
        cleanup_label,
        expr_map,
        ssa,
        unique_local,
        leave.terminal.with_debug_expr_id(expr_id),
        false,
    ));
    ssa.pending_exit.truncate(mark);
    blocks.extend(leave.block);
    blocks
}

pub(super) fn cleanup(
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    mut unique_local: Option<&str>,
    instrs: &mut Vec<LlvmInstr>,
) {
    let mut exit = ssa.clone();
    exit.evaluated_operands.clear();
    loop {
        let scope = exit.return_scopes.last().cloned().expect("有効なスコープ");
        let defers = scope.defers.into_iter().rev().collect::<Vec<_>>();
        emit_defer_lifo_instrs(&defers, expr_map, &mut exit, instrs);
        let escaped = unique_local.filter(|name| {
            exit.scopes
                .last()
                .is_some_and(|scope| scope.contains_key(*name))
        });
        if escaped.is_some() {
            unique_local = None;
        }
        instrs.extend(scope_releases(expr_map, &mut exit, escaped));
        if exit.scopes.len() == 1 {
            break;
        }
        exit.pop_scope();
    }
    ssa.counter = exit.counter;
}

pub(super) fn scope_releases(
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    escaped: Option<&str>,
) -> Vec<LlvmInstr> {
    let scope = ssa.return_scopes.last().cloned().expect("有効なスコープ");
    let mut releases = if ssa.scopes.len() == 1 {
        let mut releases: Vec<_> = ssa.raw_scope_release().into_iter().collect();
        if ssa.owns_parameters {
            releases.extend(emit_current_scope_unique_releases(escaped, ssa));
        }
        releases
    } else if scope.borrowed_bindings {
        emit_current_scope_unique_releases(escaped, ssa)
    } else {
        emit_current_scope_managed_releases(escaped, ssa)
    };
    releases.extend(abandonment::unregister(&scope.temporary_defers, ssa));
    for (id, operand) in scope.temporaries.into_iter().rev() {
        releases.extend(release_borrowed_call_temporary(id, &operand, expr_map, ssa));
    }
    for payload in scope.match_payloads.into_values().rev() {
        releases.push(release_inline_arc(payload, ssa));
    }
    for field_owner in scope.stack_owned_fields.into_iter().rev() {
        releases.push(release_inline_arc(field_owner, ssa));
    }
    if let Some(target) = scope.owned_match_target {
        releases.push(release_inline_arc(target, ssa));
    }
    releases
}

/// Tail-position calls do not need a post-call TLS panic check when there
/// are no pending cleanups, defers, or owned bindings to release on panic.
/// The caller must still lower the call as panic-propagating, and must have no
/// instruction left that consumes the result of the call.
pub(super) fn can_elide_tail_panic_check(
    expr: &MirExpr,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> bool {
    if !matches!(expr.kind, MirExprKind::Call { .. })
        || !ssa.return_positions.contains(&expr.id)
        || expr.ty == "Never"
        || ssa.running_defer
        || ssa.defer_exit.is_some()
        || !ssa.pending_exit.is_empty()
        || ssa.rec_cell_in_use
        || ssa.owns_parameters
    {
        return false;
    }
    let mut probe = ssa.clone();
    probe.evaluated_operands.clear();
    loop {
        let Some(scope) = probe.return_scopes.last().cloned() else {
            return false;
        };
        if !scope.defers.is_empty()
            || !scope.effect_defers.is_empty()
            || !scope.io_owner_defers.is_empty()
            || !scope.handler_cells.is_empty()
            || !scope.abandon_defers.is_empty()
            || !scope.temporary_defers.is_empty()
            || !scope.storage_loan_defers.is_empty()
        {
            return false;
        }
        if !scope_releases(expr_map, &mut probe, None).is_empty() {
            return false;
        }
        if probe.scopes.len() <= 1 {
            break;
        }
        probe.pop_scope();
    }
    true
}
