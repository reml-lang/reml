//! ループのキャンセル確認を、一定の反復ごとにまとめる。
//!
//! 呼び出しを反復ごとに置くと、そのループはベクトル化されず、呼び出し自体の
//! 時間も支配的になる。1回の反復の仕事量が定数で抑えられるループに限って
//! まとめるので、キャンセルに応じるまでの遅れにも上限が残る。

use super::*;

/// まとめて実行する反復の最大数。
const INTERVAL: u32 = 1024;

/// 条件と本体が、呼び出し・確保・内側のループを含まないかを判定する。
/// 仕事量が分からない式は、ここに列挙せず反復ごとの確認を残す。
pub(super) fn batchable(
    condition: Option<MirExprId>,
    body: MirExprId,
    expr_map: &HashMap<MirExprId, &MirExpr>,
) -> bool {
    condition.is_none_or(|id| bounded(id, expr_map)) && bounded(body, expr_map)
}

fn scalar(ty: &str) -> bool {
    matches!(
        ty,
        "i8" | "i16"
            | "i32"
            | "i64"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "usize"
            | "f32"
            | "f64"
            | "Int"
            | "UInt"
            | "Float"
            | "Int64"
            | "Bool"
            | "Char"
            | "()"
            | "Unit"
    )
}

/// 固定長配列か slice。借用の有無は問わない。
fn contiguous(ty: &str) -> bool {
    ty.strip_prefix("&write ")
        .or_else(|| ty.strip_prefix('&'))
        .unwrap_or(ty)
        .starts_with('[')
}

fn array_name(id: MirExprId, expr_map: &HashMap<MirExprId, &MirExpr>) -> bool {
    expr_map.get(&id).is_some_and(|expr| {
        matches!(expr.kind, MirExprKind::Identifier { .. }) && contiguous(&expr.ty)
    })
}

fn bounded(id: MirExprId, expr_map: &HashMap<MirExprId, &MirExpr>) -> bool {
    let Some(expr) = expr_map.get(&id) else {
        return false;
    };
    if expr.std_api_id.is_some() || expr.runtime_call_id.is_some() {
        return false;
    }
    // `break` と `continue` は値の型を持たないため、型の検査より先に扱う。
    match expr.kind {
        MirExprKind::LoopControl { .. } => return true,
        MirExprKind::BreakValue { value } => return bounded(value, expr_map),
        _ => {}
    }
    if !scalar(&expr.ty) {
        return false;
    }
    let go = |id| bounded(id, expr_map);
    match &expr.kind {
        MirExprKind::Literal { .. } | MirExprKind::Identifier { .. } => true,
        MirExprKind::AsCast { expr, .. } => go(*expr),
        MirExprKind::Binary { left, right, .. } => go(*left) && go(*right),
        MirExprKind::Index { target, index } => array_name(*target, expr_map) && go(*index),
        MirExprKind::ArrayLength { target } => array_name(*target, expr_map),
        MirExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => go(*condition) && go(*then_branch) && go(*else_branch),
        MirExprKind::Block {
            statements,
            tail,
            defers,
            defer_lifo,
        } => {
            defers.is_empty()
                && defer_lifo.is_empty()
                && statements.iter().all(|stmt| match &stmt.kind {
                    MirStmtKind::Let { pattern, value, .. } => {
                        matches!(pattern.kind, MirPatternKind::Var { .. }) && go(*value)
                    }
                    MirStmtKind::Expr { expr } => go(*expr),
                    MirStmtKind::Assign { target, value } => go(*target) && go(*value),
                    MirStmtKind::Defer { .. } => false,
                })
                && tail.is_none_or(go)
        }
        _ => false,
    }
}

/// ループ先頭の確認と、残りの反復数を数える合流点。
pub(super) struct Batch {
    slot: String,
    refill: String,
    pub(super) latch: String,
}

impl Batch {
    pub(super) fn new(head: &str, ssa: &mut LlvmBuilder) -> Self {
        Self {
            slot: ssa.new_tmp("poll_budget_slot"),
            refill: format!("{head}.refill"),
            latch: format!("{head}.latch"),
        }
    }

    pub(super) fn slot_instr(&self, ssa: &LlvmBuilder) -> LlvmInstr {
        ssa.scoped_stack_slot(self.slot.clone(), "i32".into())
    }

    /// 確認を通った後に残りの反復数を戻し、条件の評価へ進む。
    pub(super) fn refill(&self, test: &str) -> (String, LlvmBlock) {
        let block = LlvmBlock {
            label: self.refill.clone(),
            instrs: vec![LlvmInstr::Store {
                ty: "i32".into(),
                ptr: self.slot.clone(),
                value: INTERVAL.to_string(),
            }],
            terminator: LlvmTerminator::Br {
                target: test.into(),
            },
        };
        (self.refill.clone(), block)
    }

    /// 本体の末尾と `continue` の合流点。数え終えたら先頭の確認へ戻る。
    pub(super) fn latch_block(&self, head: &str, test: &str, ssa: &mut LlvmBuilder) -> LlvmBlock {
        let current = ssa.new_tmp("poll_budget");
        let next = ssa.new_tmp("poll_budget_next");
        let done = ssa.new_tmp("poll_budget_done");
        LlvmBlock {
            label: self.latch.clone(),
            instrs: vec![
                LlvmInstr::Load {
                    result: current.clone(),
                    ty: "i32".into(),
                    ptr: self.slot.clone(),
                },
                LlvmInstr::BinOp {
                    result: next.clone(),
                    op: "sub".into(),
                    ty: "i32".into(),
                    lhs: current,
                    rhs: "1".into(),
                },
                LlvmInstr::Store {
                    ty: "i32".into(),
                    ptr: self.slot.clone(),
                    value: next.clone(),
                },
                LlvmInstr::Icmp {
                    result: done.clone(),
                    pred: "eq".into(),
                    ty: "i32".into(),
                    lhs: next,
                    rhs: "0".into(),
                },
            ],
            terminator: LlvmTerminator::BrCond {
                cond: done,
                then_bb: head.into(),
                else_bb: test.into(),
            },
        }
    }
}
