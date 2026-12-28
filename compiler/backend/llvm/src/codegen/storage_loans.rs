//! 型付きの格納位置の借用を関数の入口と退出に接続する。

use super::*;

const ACQUIRE: &str = "@reml_storage_scope_acquire_v1";
const RELEASE: &str = "@reml_storage_scope_release_v1";
const PUSH: &str = "@reml_effect_defer_push";
const REMOVE: &str = "@reml_effect_defer_remove_v1";

pub(super) fn is_owner(token: &str) -> bool {
    token.split_once('<').is_some_and(|(name, arguments)| {
        matches!(name, "Slot" | "Buffer" | "Queue" | "ReadView" | "Table")
            && arguments.ends_with('>')
    })
}

/// 借用に書き込めるかどうかと、借用先の型を返す。
pub(super) fn borrow_mode(token: &str) -> Option<(bool, &str)> {
    let (writable, target) = match token.strip_prefix("&write ") {
        Some(target) => (true, target),
        None => (false, token.strip_prefix('&')?),
    };
    is_owner(target).then_some((writable, target))
}

/// 変数やその欄を指さず、格納型の値を所有する式か。
pub(super) fn makes_temporary<'a>(
    mut expr: &'a MirExpr,
    expr_map: &HashMap<MirExprId, &'a MirExpr>,
) -> bool {
    while let MirExprKind::FieldAccess { target, .. } | MirExprKind::TupleAccess { target, .. } =
        &expr.kind
    {
        let Some(target) = expr_map.get(target) else {
            return false;
        };
        expr = target;
    }
    matches!(
        &expr.kind,
        MirExprKind::Call { .. }
            | MirExprKind::Record { .. }
            | MirExprKind::Tuple { .. }
            | MirExprKind::Propagate { .. }
            | MirExprKind::Block { .. }
            | MirExprKind::IfElse { .. }
            | MirExprKind::Match { .. }
            | MirExprKind::Loop { .. }
            | MirExprKind::EffectBlock { .. }
            | MirExprKind::Unsafe { .. }
    ) && !is_projection(expr)
}

pub(super) fn is_projection(expr: &MirExpr) -> bool {
    matches!(&expr.kind, MirExprKind::Call { .. })
        && expr
            .std_api_id
            .is_some_and(reml_contracts::stdlib::v3::is_storage_projection)
}

pub(super) fn register_projection(
    operand: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    let slot = ssa.new_tmp("storage_loan_owner");
    instrs.push(LlvmInstr::EntryAlloca {
        result: slot.clone(),
        ty: ssa.pointer_type(),
    });
    instrs.push(LlvmInstr::Store {
        ty: ssa.pointer_type(),
        ptr: slot.clone(),
        value: operand.into(),
    });
    let record = ssa.new_tmp("storage_loan_defer");
    effect_defer::register_owner_slot(&slot, &record, ssa, instrs);
    ssa.return_scopes
        .last_mut()
        .expect("有効なスコープ")
        .storage_loan_defers
        .insert(operand.into(), (slot, record));
}

pub(super) fn release_projection(operand: &str, ssa: &mut LlvmBuilder) -> Vec<LlvmInstr> {
    if let Some((slot, record)) = ssa
        .return_scopes
        .iter()
        .rev()
        .find_map(|scope| scope.storage_loan_defers.get(operand))
    {
        return effect_defer::release_registered_owner(slot, record, ssa);
    }
    vec![release_inline_arc(operand.into(), ssa)]
}

pub(super) fn release_scope_projections(
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmInstr> {
    let Some(scope) = ssa.return_scopes.last_mut() else {
        return Vec::new();
    };
    let mut projected = Vec::new();
    scope.temporaries.retain(|(id, operand)| {
        if expr_map.get(id).is_some_and(|expr| is_projection(expr)) {
            projected.push(operand.clone());
            false
        } else {
            true
        }
    });
    projected
        .into_iter()
        .rev()
        .flat_map(|operand| release_projection(&operand, ssa))
        .collect()
}

pub(super) fn returns_boxed_element(symbol: &str) -> bool {
    matches!(
        symbol,
        "reml_slot_get_checked_v1"
            | "reml_slot_freeze_checked_v1"
            | "reml_buffer_get_checked_v1"
            | "reml_buffer_read_at_checked_v1"
            | "reml_read_view_get_checked_v1"
    )
}

pub(super) fn stored_value_argument(symbol: &str, index: usize) -> bool {
    matches!(
        (symbol, index),
        ("reml_slot_new_checked_v1", 0)
            | ("reml_slot_set_checked_v1", 1)
            | ("reml_buffer_set_checked_v1", 2)
            | ("reml_buffer_push_checked_v1", 1)
            | ("reml_queue_push_back_checked_v1", 1)
            | ("reml_table_insert_checked_v2", 1 | 2)
            | ("reml_table_remove_checked_v2", 1)
    )
}

struct EntryLoan {
    input: String,
    output: String,
    writable: bool,
}

pub(super) fn lower_function(mir: &MirFunction, llvm: &mut LlvmFunction, ssa: &mut LlvmBuilder) {
    if ssa.triple != Triple::AppleDarwinArm64 || llvm.blocks.is_empty() {
        return;
    }
    let mut loans = Vec::new();
    let mut failure_cleanup = Vec::new();
    for (index, (parameter, ty)) in llvm
        .params
        .iter_mut()
        .zip(&mir.param_type_tokens)
        .enumerate()
    {
        if let Some(writable) = ssa.ctor_registry.storage_borrow_mode(ty) {
            let name = parameter
                .split_once(' ')
                .expect("LLVM 借用引数の型と名前")
                .1;
            let input = format!("%__reml_storage_input_{index}");
            loans.push(EntryLoan {
                input: input.clone(),
                output: name.into(),
                writable,
            });
            *parameter = format!("ptr {input}");
        } else if ssa.ctor_registry.owns_language_parameter(ty) {
            let name = parameter
                .split_once(' ')
                .expect("LLVM 所有引数の型と名前")
                .1;
            failure_cleanup.push(release_inline_arc(name.into(), ssa));
        }
    }
    install(llvm, &loans, Vec::new(), Vec::new(), failure_cleanup, ssa);
}

pub(super) fn lower_lambda(
    params: &[MirLambdaParam],
    llvm: &mut LlvmFunction,
    ssa: &mut LlvmBuilder,
) {
    if ssa.triple != Triple::AppleDarwinArm64
        || !params
            .iter()
            .any(|param| ssa.ctor_registry.storage_borrow_mode(&param.ty).is_some())
    {
        return;
    }
    llvm.params[2] = "ptr %__reml_storage_input_argv".into();
    let mut prefix = vec![LlvmInstr::Alloca {
        result: "%argv".into(),
        ty: format!("[{} x ptr]", params.len()),
    }];
    let mut publish = Vec::new();
    let mut failure_cleanup = Vec::new();
    let mut loans = Vec::new();
    for (index, parameter) in params.iter().enumerate() {
        let input = load_argument("%__reml_storage_input_argv", index, "ptr", &mut prefix, ssa);
        let value = if let Some(writable) = ssa.ctor_registry.storage_borrow_mode(&parameter.ty) {
            let output = ssa.new_tmp("storage_lambda_loan");
            loans.push(EntryLoan {
                input,
                output: output.clone(),
                writable,
            });
            output
        } else {
            if ssa.ctor_registry.owns_language_parameter(&parameter.ty) {
                failure_cleanup.push(release_inline_arc(input.clone(), ssa));
            }
            input
        };
        store_argument("%argv", index, "ptr", value, &mut publish, ssa);
    }
    install(llvm, &loans, prefix, publish, failure_cleanup, ssa);
}

fn install(
    function: &mut LlvmFunction,
    loans: &[EntryLoan],
    mut acquire: Vec<LlvmInstr>,
    publish: Vec<LlvmInstr>,
    failure_cleanup: Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    if loans.is_empty() {
        return;
    }
    let count = loans.len();
    let owners = ssa.new_tmp("storage_owners");
    let tokens = ssa.new_tmp("storage_tokens");
    let modes = ssa.new_tmp("storage_modes");
    let scope = ssa.new_tmp("storage_scope");
    let defer = ssa.new_tmp("storage_defer");
    let ready = ssa.new_tmp("storage_ready");
    for (result, ty) in [(&owners, "ptr"), (&tokens, "ptr"), (&modes, "i8")] {
        acquire.push(LlvmInstr::Alloca {
            result: result.clone(),
            ty: format!("[{count} x {ty}]"),
        });
    }
    acquire.push(LlvmInstr::Alloca {
        result: defer.clone(),
        ty: "{ ptr, ptr, ptr }".into(),
    });
    for (index, loan) in loans.iter().enumerate() {
        store_argument(&owners, index, "ptr", loan.input.clone(), &mut acquire, ssa);
        store_argument(
            &modes,
            index,
            "i8",
            u8::from(loan.writable).to_string(),
            &mut acquire,
            ssa,
        );
    }
    ssa.register_decl(format!("declare ptr {ACQUIRE}(i64, ptr, ptr, ptr)"));
    ssa.register_decl(format!("declare void {RELEASE}(ptr)"));
    ssa.register_decl(format!("declare void {PUSH}(ptr, ptr, ptr)"));
    ssa.register_decl(format!("declare void {REMOVE}(ptr)"));
    acquire.push(LlvmInstr::Call {
        result: Some(scope.clone()),
        ret_ty: "ptr".into(),
        callee: ACQUIRE.into(),
        args: vec![
            ("i64".into(), count.to_string()),
            ("ptr".into(), owners),
            ("ptr".into(), modes),
            ("ptr".into(), tokens.clone()),
        ],
    });
    acquire.push(LlvmInstr::Icmp {
        result: ready.clone(),
        pred: "ne".into(),
        ty: "ptr".into(),
        lhs: scope.clone(),
        rhs: "null".into(),
    });
    let mut enter = vec![void_call(PUSH, &[&defer, RELEASE, &scope])];
    for (index, loan) in loans.iter().enumerate() {
        let slot = argument_slot(&tokens, index, "ptr", &mut enter, ssa);
        enter.push(LlvmInstr::Load {
            result: loan.output.clone(),
            ty: "ptr".into(),
            ptr: slot,
        });
    }
    enter.extend(publish);
    for block in &mut function.blocks {
        if returns(&block.terminator) {
            block.instrs.push(void_call(REMOVE, &[&defer]));
            block.instrs.push(void_call(RELEASE, &[&scope]));
        }
    }
    let body = function.blocks[0].label.clone();
    function.blocks.splice(
        0..0,
        [
            LlvmBlock {
                label: "storage.borrow".into(),
                instrs: acquire,
                terminator: LlvmTerminator::BrCond {
                    cond: ready,
                    then_bb: "storage.enter".into(),
                    else_bb: "storage.conflict".into(),
                },
            },
            LlvmBlock {
                label: "storage.conflict".into(),
                instrs: failure_cleanup,
                terminator: panic_flow::placeholder(&function.ret),
            },
            LlvmBlock {
                label: "storage.enter".into(),
                instrs: enter,
                terminator: LlvmTerminator::Br { target: body },
            },
        ],
    );
}

fn returns(terminator: &LlvmTerminator) -> bool {
    match terminator {
        LlvmTerminator::Ret(_) | LlvmTerminator::ExplicitReturn(_) => true,
        LlvmTerminator::Located { terminator, .. } => returns(terminator),
        _ => false,
    }
}

fn void_call(symbol: &str, args: &[&str]) -> LlvmInstr {
    LlvmInstr::Call {
        result: None,
        ret_ty: "void".into(),
        callee: symbol.into(),
        args: args
            .iter()
            .map(|arg| ("ptr".into(), (*arg).into()))
            .collect(),
    }
}

fn argument_slot(
    array: &str,
    index: usize,
    ty: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let slot = ssa.new_tmp("storage_arg");
    instrs.push(LlvmInstr::Raw(format!(
        "{slot} = getelementptr inbounds {ty}, ptr {array}, i64 {index}"
    )));
    slot
}

fn load_argument(
    array: &str,
    index: usize,
    ty: &str,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) -> String {
    let ptr = argument_slot(array, index, ty, instrs, ssa);
    let result = ssa.new_tmp("storage_input");
    instrs.push(LlvmInstr::Load {
        result: result.clone(),
        ty: ty.into(),
        ptr,
    });
    result
}

fn store_argument(
    array: &str,
    index: usize,
    ty: &str,
    value: String,
    instrs: &mut Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
) {
    let ptr = argument_slot(array, index, ty, instrs, ssa);
    instrs.push(LlvmInstr::Store {
        ty: ty.into(),
        ptr,
        value,
    });
}
