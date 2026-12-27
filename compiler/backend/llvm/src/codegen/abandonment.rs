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
    let known: HashSet<&str> = functions.iter().map(|function| function.name.as_str()).collect();
    let mut suspending = HashSet::new();
    let mut callees = Vec::new();
    for function in functions {
        let by_id: HashMap<_, _> = function.exprs.iter().map(|expr| (expr.id, expr)).collect();
        let mut called = HashSet::new();
        let mut direct = false;
        for expr in &function.exprs {
            match &expr.kind {
                MirExprKind::PerformCall { effect, .. } => {
                    let owner = effect.rsplit_once("::").map_or(effect.as_str(), |(owner, _)| owner);
                    direct |= handled.contains(owner);
                }
                MirExprKind::Call { callee, .. } if expr.std_api_id.is_none() => {
                    let callee = by_id.get(callee);
                    match callee.and_then(|callee| direct_local_name(callee.id, &by_id)) {
                        Some(name) if known.contains(name.as_str()) => {
                            called.insert(name);
                        }
                        // クロージャの呼び出し先は分からないため、中断しうるとみなす。
                        _ => direct |= callee.is_none_or(|callee| {
                            callee.std_api_id.is_none() && is_closure_type_token(&callee.ty)
                        }),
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
            if !suspending.contains(*name) && called.iter().any(|callee| suspending.contains(callee)) {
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
    ssa.return_scopes.last().map_or_else(Vec::new, |scope| {
        scope
            .abandon_defers
            .iter()
            .rev()
            .map(|record| effect_defer::remove_registration(record, ssa))
            .collect()
    })
}
