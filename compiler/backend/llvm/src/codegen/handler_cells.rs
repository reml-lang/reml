//! 効果ハンドラと外側のコードが共有する可変変数を、ヒープ上のセルに置く。
//!
//! 継続の再開はスタックを写しから書き戻すため、スタックスロットへの代入は失われる。
//! ハンドラから参照する `var` は宣言時からセルに置き、環境にはセルの番地だけを入れる。
//! 格納した値の所有権は変数を宣言したスコープが持ち、セルは番地の参照カウントだけを持つ。

use super::*;

const MEM_ALLOC: &str = "@mem_alloc";

/// 宣言したスコープが持つセルの参照。
#[derive(Clone, Debug)]
pub(super) struct Owner {
    cell: String,
    /// 放棄された継続の後始末に使うスロットと登録。Wasm では使わない。
    registration: Option<(String, String)>,
}

/// `handle` の対象式か節から参照される外側の名前を集める。
fn captured_names(expr_map: &HashMap<MirExprId, &MirExpr>) -> HashSet<String> {
    let mut captured = HashSet::new();
    for expr in expr_map.values() {
        if let MirExprKind::Handle { target, handler } = &expr.kind {
            captured.extend(collect_handle_free_names(*target, handler, expr_map));
        }
    }
    captured
}

fn mutable_names(expr_map: &HashMap<MirExprId, &MirExpr>) -> HashSet<String> {
    let mut mutable = HashSet::new();
    for expr in expr_map.values() {
        let MirExprKind::Block { statements, .. } = &expr.kind else {
            continue;
        };
        for statement in statements {
            if let MirStmtKind::Let {
                pattern,
                mutable: true,
                ..
            } = &statement.kind
            {
                collect_pattern_bindings(pattern, &mut mutable);
            }
        }
    }
    mutable
}

/// `&write` で渡す式の根にある変数の名前を集める。
fn write_borrowed_names(expr_map: &HashMap<MirExprId, &MirExpr>) -> HashSet<String> {
    expr_map
        .values()
        .filter(|expr| expr.ty.starts_with("&write "))
        .filter_map(|expr| {
            let mut id = expr.id;
            loop {
                match &expr_map.get(&id)?.kind {
                    MirExprKind::FieldAccess { target, .. }
                    | MirExprKind::TupleAccess { target, .. }
                    | MirExprKind::Index { target, .. } => id = *target,
                    _ => return direct_local_name(id, expr_map),
                }
            }
        })
        .collect()
}

/// 受け取った `&write` の借用をハンドラが参照する関数があるか。
///
/// 借用先は呼び出し元の変数なので、あるときは呼び出し元でもセルが要る。
pub(super) fn capture_write_borrow(functions: &[MirFunction]) -> bool {
    functions.iter().any(|function| {
        if !function
            .exprs
            .iter()
            .any(|expr| matches!(expr.kind, MirExprKind::Handle { .. }))
        {
            return false;
        }
        let expr_map = function.exprs.iter().map(|expr| (expr.id, expr)).collect();
        let local = mutable_names(&expr_map);
        let borrowed = write_borrowed_names(&expr_map);
        captured_names(&expr_map)
            .iter()
            .any(|name| borrowed.contains(name) && !local.contains(name))
    })
}

/// セルに置く `var` の名前を集める。
pub(super) fn shared_names(
    expr_map: &HashMap<MirExprId, &MirExpr>,
    share_write_borrows: bool,
) -> HashSet<String> {
    let mut shared = captured_names(expr_map);
    if share_write_borrows {
        shared.extend(write_borrowed_names(expr_map));
    }
    if !shared.is_empty() {
        let mutable = mutable_names(expr_map);
        shared.retain(|name| mutable.contains(name));
    }
    shared
}

fn allocate(cell: &str, ty: &str, ssa: &mut LlvmBuilder) -> LlvmInstr {
    let size_ty = ssa.target_sized_integer_type();
    let pointer = ssa.pointer_type();
    ssa.register_decl(format!("declare {pointer} {MEM_ALLOC}({size_ty})"));
    LlvmInstr::Call {
        result: Some(cell.into()),
        ret_ty: pointer,
        callee: MEM_ALLOC.into(),
        args: vec![(
            size_ty.clone(),
            format!("ptrtoint (ptr getelementptr ({ty}, ptr null, i32 1) to {size_ty})"),
        )],
    }
}

/// 借用として宣言された名前の型。
pub(super) fn borrow_type(
    name: &str,
    source_ty: Option<&str>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
) -> Option<String> {
    if let Some(ty) = source_ty {
        return ty.starts_with('&').then(|| ty.to_owned());
    }
    expr_map
        .values()
        .find(|expr| {
            expr.ty.starts_with('&')
                && direct_local_name(expr.id, expr_map).as_deref() == Some(name)
        })
        .map(|expr| expr.ty.clone())
}

/// 借用の番地や区間を、環境が解放できるセルに包む。
///
/// 番地そのものは参照カウントを持たないため、環境へ直接入れると手前の領域を書き換える。
pub(super) fn wrap_borrow(value: EmittedValue, ssa: &mut LlvmBuilder) -> EmittedValue {
    let cell = ssa.new_tmp("borrow_cell");
    let mut instrs = value.instrs;
    instrs.push(allocate(&cell, &value.ty, ssa));
    instrs.push(LlvmInstr::Store {
        ty: value.ty,
        ptr: cell.clone(),
        value: value.operand,
    });
    EmittedValue {
        ty: ssa.pointer_type(),
        operand: cell,
        instrs,
    }
}

/// 束縛の格納先を作る。共有する変数にはセル、それ以外にはスタックスロットを使う。
pub(super) fn binding_slot(
    name: &str,
    ptr: &str,
    ty: &str,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmInstr> {
    if !ssa.handler_shared_names.contains(name) {
        return vec![ssa.scoped_stack_slot(ptr.into(), ty.into())];
    }
    let pointer = ssa.pointer_type();
    let mut instrs = vec![allocate(ptr, ty, ssa)];
    let registration = (!ssa.is_wasm_target()).then(|| {
        let slot = ssa.new_tmp("handler_cell_owner");
        let record = ssa.new_tmp("handler_cell_defer");
        instrs.push(LlvmInstr::EntryAlloca {
            result: slot.clone(),
            ty: pointer.clone(),
        });
        instrs.push(LlvmInstr::Store {
            ty: pointer,
            ptr: slot.clone(),
            value: ptr.into(),
        });
        effect_defer::register_owner_slot(&slot, &record, ssa, &mut instrs);
        (slot, record)
    });
    ssa.handler_cells.insert(ptr.into());
    ssa.return_scopes
        .last_mut()
        .expect("有効なスコープ")
        .handler_cells
        .push(Owner {
            cell: ptr.into(),
            registration,
        });
    instrs
}

/// 現在のスコープが宣言したセルを解放する。格納した値の解放より後に置く。
pub(super) fn release_current_scope(ssa: &mut LlvmBuilder) -> Vec<LlvmInstr> {
    let owners = ssa
        .return_scopes
        .last()
        .map(|scope| scope.handler_cells.clone())
        .unwrap_or_default();
    owners
        .into_iter()
        .rev()
        .flat_map(|owner| match owner.registration {
            Some((slot, record)) => effect_defer::release_registered_owner(&slot, &record, ssa),
            None => vec![release_inline_arc(owner.cell, ssa)],
        })
        .collect()
}
