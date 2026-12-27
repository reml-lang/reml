//! 再開されずに放棄された計算が所有するローカル変数を解放する。
//!
//! 操作節が `resume` を呼ばずに終わると、中断した関数はスコープの出口へ到達しない。
//! 放棄されうる関数だけ、所有する変数のスロットを `defer` と同じ列へ登録する。

use super::*;

const RELEASE_OWNER_SLOT: &str = "@reml_effect_release_owner_slot_v1";
const RELEASE_STRING_SLOT: &str = "@reml_effect_release_string_slot_v1";

/// 利用者のハンドラが処理する効果を、直接か呼び出し先で実行しうる関数の名前を集める。
pub(super) fn suspending_functions(functions: &[MirFunction]) -> HashSet<String> {
    let handled: HashSet<&str> = functions
        .iter()
        .flat_map(|function| &function.exprs)
        .filter_map(|expr| match &expr.kind {
            MirExprKind::Handle { handler, .. } => Some(handler.name.as_str()),
            _ => None,
        })
        .collect();
    if handled.is_empty() {
        return HashSet::new();
    }
    let known: HashSet<&str> = functions
        .iter()
        .map(|function| function.name.as_str())
        .collect();
    let mut suspending = HashSet::new();
    let mut callees = Vec::new();
    for function in functions {
        let by_id: HashMap<_, _> = function.exprs.iter().map(|expr| (expr.id, expr)).collect();
        let mut called = HashSet::new();
        let mut direct = false;
        for expr in &function.exprs {
            match &expr.kind {
                MirExprKind::PerformCall { effect, .. } => {
                    let owner = effect
                        .rsplit_once("::")
                        .map_or(effect.as_str(), |(owner, _)| owner);
                    direct |= handled.contains(owner);
                }
                MirExprKind::Call { callee, .. } if expr.std_api_id.is_none() => {
                    let callee = by_id.get(callee);
                    match callee.and_then(|callee| direct_local_name(callee.id, &by_id)) {
                        Some(name) if known.contains(name.as_str()) => {
                            called.insert(name);
                        }
                        // クロージャの呼び出し先は分からないため、中断しうるとみなす。
                        _ => {
                            direct |= callee.is_none_or(|callee| {
                                callee.std_api_id.is_none() && is_closure_type_token(&callee.ty)
                            })
                        }
                    }
                }
                _ => {}
            }
        }
        if direct {
            suspending.insert(function.name.clone());
        }
        callees.push((function.name.as_str(), called));
    }
    loop {
        let before = suspending.len();
        for (name, called) in &callees {
            if !suspending.contains(*name)
                && called.iter().any(|callee| suspending.contains(callee))
            {
                suspending.insert((*name).to_string());
            }
        }
        if suspending.len() == before {
            return suspending;
        }
    }
}

/// 束縛が所有する値のスロットを、放棄されたときの後始末として登録する。
pub(super) fn register_binding(
    slot: &str,
    llvm_ty: &str,
    source_ty: Option<&str>,
    ssa: &mut LlvmBuilder,
    instrs: &mut Vec<LlvmInstr>,
) {
    if !ssa.releases_when_abandoned || effect_defer::tracks_io_owner(slot, ssa) {
        return;
    }
    let action = if llvm_ty == ssa.string_type() {
        RELEASE_STRING_SLOT
    } else if llvm_ty == ssa.pointer_type()
        && source_ty.is_some_and(|ty| {
            !ssa.is_small_struct(ty) && (is_closure_type_token(ty) || ssa.uses_generic_refcount(ty))
        })
    {
        RELEASE_OWNER_SLOT
    } else {
        return;
    };
    let record = ssa.new_tmp("abandon_defer");
    effect_defer::register_slot(slot, &record, action, ssa, instrs);
    ssa.return_scopes
        .last_mut()
        .expect("有効なスコープ")
        .abandon_defers
        .push(record);
}

/// スコープを通常どおり抜けるときに登録を外す。値は従来の経路で解放か移動をする。
pub(super) fn unregister_current_scope(ssa: &LlvmBuilder) -> Vec<LlvmInstr> {
    ssa.return_scopes
        .last()
        .map_or_else(Vec::new, |scope| unregister(&scope.abandon_defers, ssa))
}

pub(super) fn unregister(records: &[String], ssa: &LlvmBuilder) -> Vec<LlvmInstr> {
    records
        .iter()
        .rev()
        .map(|record| effect_defer::remove_registration(record, ssa))
        .collect()
}

/// 式の評価中に、利用者のハンドラへ制御が移りうるか。
pub(super) fn may_suspend(
    root: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> bool {
    explicit_return::contains(root, expr_map, |expr| suspends(expr, expr_map, ssa))
}

fn suspends(expr: &MirExpr, expr_map: &HashMap<MirExprId, &MirExpr>, ssa: &LlvmBuilder) -> bool {
    match &expr.kind {
        MirExprKind::PerformCall { .. } | MirExprKind::Handle { .. } => true,
        MirExprKind::Call { callee, args } => {
            direct_local_name(*callee, expr_map)
                .is_some_and(|name| ssa.suspending_functions.contains(&name))
                || std::iter::once(callee).chain(args).any(|id| {
                    expr_map.get(id).is_some_and(|operand| {
                        is_closure_type_token(&operand.ty)
                            && !(id == callee && is_known_function(*id, expr_map, ssa))
                    })
                })
        }
        _ => false,
    }
}

fn is_known_function(
    callee: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> bool {
    expr_map
        .get(&callee)
        .is_some_and(|callee| callee.std_api_id.is_some())
        || direct_local_name(callee, expr_map)
            .is_some_and(|name| ssa.function_names.contains(&name))
}

/// 後の引数を評価する間、評価済みの一時値を登録する。
pub(super) fn register_temporary(
    id: MirExprId,
    operand: &str,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmInstr> {
    let release = release_borrowed_call_temporary(id, operand, expr_map, &mut ssa.clone());
    let Some(owned) = release.iter().find_map(released_value) else {
        return Vec::new();
    };
    let mut instrs = Vec::new();
    let record = hold(&owned, ssa, &mut instrs);
    ssa.return_scopes
        .last_mut()
        .expect("有効なスコープ")
        .temporary_defers
        .push(record);
    instrs
}

struct Held {
    ty: String,
    operand: String,
    action: &'static str,
}

/// 命令が共通の方法で解放する値。
fn released_value(instr: &LlvmInstr) -> Option<Held> {
    let LlvmInstr::Call { callee, args, .. } = long_arrays::inner(instr) else {
        return None;
    };
    let action = match callee.as_str() {
        INTRINSIC_DEC_REF => RELEASE_OWNER_SLOT,
        "@reml_string_release" => RELEASE_STRING_SLOT,
        _ => return None,
    };
    let [(ty, operand)] = args.as_slice() else {
        return None;
    };
    operand.starts_with('%').then(|| Held {
        ty: ty.clone(),
        operand: operand.clone(),
        action,
    })
}

fn retains(instr: &LlvmInstr, operand: &str) -> bool {
    matches!(long_arrays::inner(instr), LlvmInstr::Call { callee, args, .. }
        if matches!(callee.as_str(), INTRINSIC_INC_REF | "@reml_string_retain")
            && args.iter().any(|(_, value)| value == operand))
}

/// 値を専用のスロットへ写し、放棄されたときに解放するよう登録する。
fn hold(value: &Held, ssa: &mut LlvmBuilder, instrs: &mut Vec<LlvmInstr>) -> String {
    let slot = ssa.new_tmp("held_value");
    let record = ssa.new_tmp("held_defer");
    instrs.push(LlvmInstr::EntryAlloca {
        result: slot.clone(),
        ty: value.ty.clone(),
    });
    instrs.push(LlvmInstr::Store {
        ty: value.ty.clone(),
        ptr: slot.clone(),
        value: value.operand.clone(),
    });
    effect_defer::register_slot(&slot, &record, value.action, ssa, instrs);
    record
}

/// 値を作るか所有権を移すだけで、利用者のコードを実行しない呼び出しか。
fn never_suspends(callee: &str) -> bool {
    const PREFIXES: [&str; 12] = [
        "@llvm.",
        "@inc_ref",
        "@dec_ref",
        "@mem_",
        "@reml_box_",
        "@reml_unbox_",
        "@reml_string_",
        "@reml_tuple_",
        "@reml_array_",
        "@reml_record_",
        "@reml_panic_",
        "@reml_effect_defer_",
    ];
    PREFIXES.iter().any(|prefix| callee.starts_with(prefix))
}

/// 中断しうる呼び出しの後で解放する値を、呼び出しの間だけ登録する。
///
/// 呼び出しより後の最初の操作が解放である値は、呼び出しの時点で参照を一つ持っている。
pub(super) fn hold_across_calls(
    expr: &MirExpr,
    instrs: &mut Vec<LlvmInstr>,
    checkpoint: Option<&mut usize>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) {
    if !ssa.releases_when_abandoned || !suspends(expr, expr_map, ssa) {
        return;
    }
    let mut boundary = checkpoint;
    let mut index = 0;
    while index < instrs.len() {
        let suspending = matches!(long_arrays::inner(&instrs[index]), LlvmInstr::Call { callee, .. }
            if !never_suspends(callee));
        if !suspending {
            index += 1;
            continue;
        }
        let mut seen = HashSet::new();
        let mut values = Vec::new();
        for (position, instr) in instrs.iter().enumerate().skip(index + 1) {
            let Some(value) = released_value(instr) else {
                continue;
            };
            let defined = format!("{} = ", value.operand);
            if seen.insert(value.operand.clone())
                && !instrs[index + 1..position]
                    .iter()
                    .any(|instr| retains(instr, &value.operand))
                && !instrs[index..position]
                    .iter()
                    .any(|instr| instr.describe().trim_start().starts_with(&defined))
            {
                values.push(value);
            }
        }
        let mut before = Vec::new();
        let records: Vec<_> = values
            .iter()
            .map(|value| hold(value, ssa, &mut before))
            .collect();
        let after = unregister(&records, ssa);
        let call = index + before.len();
        let inserted = before.len() + after.len();
        if let Some(boundary) = boundary.as_deref_mut() {
            if *boundary > index {
                *boundary += inserted;
            }
        }
        instrs.splice(index + 1..index + 1, after);
        instrs.splice(index..index, before);
        index = call + (inserted - (call - index)) + 1;
    }
}

/// 腕の選択か本体の評価中に、利用者のハンドラへ制御が移りうるか。
pub(super) fn arm_may_suspend(
    arm: &MirMatchArm,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &LlvmBuilder,
) -> bool {
    ssa.releases_when_abandoned
        && (arm
            .guard
            .is_some_and(|guard| may_suspend(guard, expr_map, ssa))
            || may_suspend(arm.body, expr_map, ssa))
}

/// `match` が所有する対象を、腕の実行中だけ登録する。
pub(super) fn hold_match_target(
    target: MirExprId,
    arms: &[MirMatchArm],
    operand: &str,
    owned: bool,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
    instrs: &mut Vec<LlvmInstr>,
) -> Option<String> {
    if ssa.return_abi.is_none() || !arms.iter().any(|arm| arm_may_suspend(arm, expr_map, ssa)) {
        return None;
    }
    let releases = if owned {
        vec![release_inline_arc(operand.to_owned(), ssa)]
    } else {
        release_borrowed_call_temporary(target, operand, expr_map, &mut ssa.clone())
    };
    let value = releases.iter().find_map(released_value)?;
    Some(hold(&value, ssa, instrs))
}

/// 腕を抜けるときの解放命令から、腕が所有する値を登録する。
pub(super) fn hold_released(
    releases: Vec<LlvmInstr>,
    ssa: &mut LlvmBuilder,
    instrs: &mut Vec<LlvmInstr>,
) -> Vec<String> {
    let mut records = Vec::new();
    for instr in releases {
        if matches!(long_arrays::inner(&instr), LlvmInstr::Load { .. }) {
            instrs.push(instr);
        } else if let Some(value) = released_value(&instr) {
            records.push(hold(&value, ssa, instrs));
        }
    }
    ssa.return_scopes
        .last_mut()
        .expect("有効なスコープ")
        .temporary_defers
        .extend(records.iter().cloned());
    records
}
