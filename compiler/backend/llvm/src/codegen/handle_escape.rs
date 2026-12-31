//! `handle` の対象の計算から、外側の関数やループへ抜ける制御を下ろす。
//!
//! 対象の計算は別の関数になるので、`return`・`try` の失敗・`break`・`continue` をその場では行えない。
//! 対象の側は自分の後始末を終えてから種類と値をランタイムへ渡し、再開を待つ操作節を `panic` と同じ
//! 経路で片付ける。`handle` を実行した側は種類を読み、外側の関数の中で同じ制御を行う。

use super::*;
use std::cell::RefCell;

const RUN: &str = "@reml_effect_handle_run_escaping_v1";
const ESCAPE: &str = "@reml_effect_handle_escape_v1";
const SCOPE_ERROR: &str = "@reml_effect_handle_escape_scope_error_v1";

/// 外側で行う制御。値はランタイムと共有する。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Kind {
    Return = 1,
    Propagate = 2,
    Break = 3,
    BreakValue = 4,
    Continue = 5,
}

/// 対象の計算から外へ出うる制御と、その値を表す式。
#[derive(Default)]
struct Exits {
    /// 値のない `return` は `None` を入れる。
    returned: Option<Option<MirExprId>>,
    propagated: Option<MirExprId>,
    scope_error: bool,
    break_plain: Option<MirExprId>,
    break_value: Option<(MirExprId, MirExprId)>,
    continued: Option<MirExprId>,
}

impl Exits {
    fn is_empty(&self) -> bool {
        self.returned.is_none()
            && self.propagated.is_none()
            && !self.scope_error
            && self.break_plain.is_none()
            && self.break_value.is_none()
            && self.continued.is_none()
    }
}

fn has_value(id: MirExprId, expr_map: &HashMap<MirExprId, &MirExpr>) -> bool {
    expr_map.get(&id).is_some_and(|expr| expr.ty != "Never")
}

fn scan(target: MirExprId, expr_map: &HashMap<MirExprId, &MirExpr>) -> Exits {
    let exits = RefCell::new(Exits::default());
    let loops = RefCell::new(Vec::new());
    explicit_return::contains(target, expr_map, |expr| {
        let mut exits = exits.borrow_mut();
        match &expr.kind {
            MirExprKind::Return { value } => {
                if value.is_none_or(|id| has_value(id, expr_map)) {
                    exits.returned.get_or_insert(*value);
                }
            }
            MirExprKind::Propagate { expr } => {
                exits.propagated.get_or_insert(*expr);
            }
            MirExprKind::PerformCall { effect, .. } if effect == "effect.async.scope_enter" => {
                exits.scope_error = true;
            }
            MirExprKind::While { body, .. }
            | MirExprKind::Loop { body }
            | MirExprKind::WhileMatch { matched: body } => loops.borrow_mut().push(*body),
            _ => {}
        }
        false
    });
    // 対象の中のループが受け取る `break` と `continue` は、外へ出ない。
    let inner = RefCell::new(HashSet::new());
    for body in loops.into_inner() {
        explicit_return::contains(body, expr_map, |expr| {
            if is_loop_exit(expr) {
                inner.borrow_mut().insert(expr.id);
            }
            false
        });
    }
    explicit_return::contains(target, expr_map, |expr| {
        if !is_loop_exit(expr) || inner.borrow().contains(&expr.id) {
            return false;
        }
        let mut exits = exits.borrow_mut();
        match expr.kind {
            MirExprKind::LoopControl {
                action: reml_mir::MirLoopAction::Continue,
            } => {
                exits.continued.get_or_insert(expr.id);
            }
            MirExprKind::BreakValue { value } => {
                if has_value(value, expr_map) {
                    exits.break_value.get_or_insert((expr.id, value));
                }
            }
            _ => {
                exits.break_plain.get_or_insert(expr.id);
            }
        }
        false
    });
    exits.into_inner()
}

fn is_loop_exit(expr: &MirExpr) -> bool {
    matches!(
        expr.kind,
        MirExprKind::LoopControl { .. } | MirExprKind::BreakValue { .. }
    )
}

/// 対象の計算から外側の関数やループへ抜ける `handle` か。
pub(super) fn escapes(expr: &MirExpr, expr_map: &HashMap<MirExprId, &MirExpr>) -> bool {
    matches!(&expr.kind, MirExprKind::Handle { target, .. } if !scan(*target, expr_map).is_empty())
}

/// 関数の中に、外側へ抜ける `handle` があるか。
pub(super) fn appears_in(function: &MirFunction) -> bool {
    let handles = |expr: &&MirExpr| matches!(expr.kind, MirExprKind::Handle { .. });
    if !function.exprs.iter().any(|expr| handles(&expr)) {
        return false;
    }
    let expr_map = function.exprs.iter().map(|expr| (expr.id, expr)).collect();
    function.exprs.iter().any(|expr| escapes(expr, &expr_map))
}

/// 対象の計算の関数を抜ける終端を作る。`block` は後始末の後に置く。
pub(super) struct Leave {
    pub(super) terminal: LlvmTerminator,
    pub(super) block: Option<LlvmBlock>,
}

/// `operand` は `型 値` の形で受け取る。対象の計算の外では、通常の関数の戻りになる。
pub(super) fn leave(
    kind: Kind,
    operand: Option<String>,
    label: &str,
    ssa: &mut LlvmBuilder,
) -> Leave {
    if !ssa.in_handle_target {
        return Leave {
            terminal: LlvmTerminator::ExplicitReturn(operand),
            block: None,
        };
    }
    let ptr = ssa.pointer_type();
    let value = operand
        .as_deref()
        .and_then(|operand| operand.strip_prefix(&format!("{ptr} ")))
        .unwrap_or("null")
        .to_owned();
    ssa.register_decl(format!("declare void {ESCAPE}({ptr}, i64, {ptr})"));
    let target = format!("{label}.escape");
    Leave {
        terminal: LlvmTerminator::Br {
            target: target.clone(),
        },
        block: Some(LlvmBlock {
            label: target,
            instrs: vec![LlvmInstr::Call {
                result: None,
                ret_ty: "void".into(),
                callee: ESCAPE.into(),
                args: vec![
                    (ptr.clone(), "%scope".into()),
                    ("i64".into(), (kind as u64).to_string()),
                    (ptr.clone(), value),
                ],
            }],
            terminator: LlvmTerminator::ExplicitReturn(Some(format!("{ptr} null"))),
        }),
    }
}

/// 対象の中の `scope` が `try spawn` の失敗で抜けたとき、その `Err` を外側の関数へ伝える。
pub(super) fn leave_scope_error(label: String, ssa: &mut LlvmBuilder) -> LlvmBlock {
    let ptr = ssa.pointer_type();
    ssa.register_decl(format!("declare void {SCOPE_ERROR}({ptr})"));
    LlvmBlock {
        label,
        instrs: vec![LlvmInstr::Call {
            result: None,
            ret_ty: "void".into(),
            callee: SCOPE_ERROR.into(),
            args: vec![(ptr.clone(), "%scope".into())],
        }],
        terminator: LlvmTerminator::ExplicitReturn(Some(format!("{ptr} null"))),
    }
}

/// 種類と値の受け取り先を用意し、対象を実行する呼び出しを返す。
pub(super) fn run(
    target: String,
    env: String,
    result: String,
    ssa: &mut LlvmBuilder,
) -> [LlvmInstr; 2] {
    let ptr = ssa.pointer_type();
    let slot = ssa.new_tmp("handle_escape");
    let allocated = ssa.scoped_stack_slot(slot.clone(), format!("{{ i64, {ptr} }}"));
    ssa.register_decl(format!("declare {ptr} {RUN}({ptr}, {ptr}, {ptr})"));
    ssa.handle_escape_slot = Some(slot.clone());
    [
        allocated,
        LlvmInstr::Call {
            result: Some(result),
            ret_ty: ptr.clone(),
            callee: RUN.into(),
            args: vec![(ptr.clone(), target), (ptr.clone(), env), (ptr, slot)],
        },
    ]
}

/// 実行を終えた `handle` の種類を調べ、外側で制御を行う。通常の完了は `completed` へ進む。
pub(super) fn dispatch(
    label: String,
    completed: String,
    slot: &str,
    expr: &MirExpr,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmBlock> {
    let MirExprKind::Handle { target, .. } = expr.kind else {
        unreachable!("脱出を受け取るのは handle だけである")
    };
    let exits = scan(target, expr_map);
    let mut kinds = Vec::new();
    if exits.returned.is_some() {
        kinds.push(Kind::Return);
    }
    if exits.propagated.is_some() || exits.scope_error && returns_pointer(ssa) {
        kinds.push(Kind::Propagate);
    }
    if exits.break_plain.is_some() {
        kinds.push(Kind::Break);
    }
    if exits.break_value.is_some() {
        kinds.push(Kind::BreakValue);
    }
    if exits.continued.is_some() {
        kinds.push(Kind::Continue);
    }
    let ptr = ssa.pointer_type();
    let kind = ssa.new_tmp("handle_escape_kind");
    let address = ssa.new_tmp("handle_escape_value_addr");
    let value = ssa.new_tmp("handle_escape_value");
    let mut instrs = vec![
        LlvmInstr::Raw(format!("{kind} = load i64, {ptr} {slot}")),
        LlvmInstr::Raw(format!(
            "{address} = getelementptr inbounds {{ i64, {ptr} }}, {ptr} {slot}, i32 0, i32 1"
        )),
        LlvmInstr::Raw(format!("{value} = load {ptr}, {ptr} {address}")),
    ];
    let mut blocks = Vec::new();
    let mut step = label.clone();
    for (index, expected) in kinds.iter().enumerate() {
        let taken = format!("{label}.escape{}", *expected as u64);
        let other = if index + 1 == kinds.len() {
            completed.clone()
        } else {
            format!("{label}.test{}", index + 1)
        };
        let matched = ssa.new_tmp("handle_escaped");
        instrs.push(LlvmInstr::Icmp {
            result: matched.clone(),
            pred: "eq".into(),
            ty: "i64".into(),
            lhs: kind.clone(),
            rhs: (*expected as u64).to_string(),
        });
        blocks.push(LlvmBlock {
            label: std::mem::replace(&mut step, other.clone()),
            instrs: std::mem::take(&mut instrs),
            terminator: LlvmTerminator::BrCond {
                cond: matched,
                then_bb: taken.clone(),
                else_bb: other,
            }
            .with_debug_expr_id(expr.id),
        });
        let escaped = match expected {
            Kind::Return => {
                let id = exits.returned.flatten();
                let (value, ty) = received(id, &value, expr_map, ssa);
                explicit_return::conclude(
                    taken,
                    expr.id,
                    value,
                    ty.as_deref(),
                    Kind::Return,
                    expr_map,
                    ssa,
                )
            }
            Kind::Propagate => {
                let flavor = match exits.propagated {
                    Some(id) => {
                        let hint = infer_expr_type_hint(id, expr_map, ssa);
                        infer_propagate_flavor(&hint, ssa)
                    }
                    None => PropagateFlavor::Result,
                };
                propagate_residual(taken, expr.id, &value, flavor, expr_map, ssa)
            }
            Kind::Break => jump(taken, exits.break_plain, None, expr_map, ssa),
            Kind::Continue => jump(taken, exits.continued, None, expr_map, ssa),
            Kind::BreakValue => {
                let (id, inner) = exits.break_value.expect("値付きの break を見つけている");
                let received = received(Some(inner), &value, expr_map, ssa);
                jump(taken, Some(id), Some(received), expr_map, ssa)
            }
        };
        blocks.extend(escaped);
    }
    if kinds.is_empty() {
        blocks.push(LlvmBlock {
            label,
            instrs: Vec::new(),
            terminator: LlvmTerminator::Br { target: completed },
        });
    }
    blocks
}

fn returns_pointer(ssa: &LlvmBuilder) -> bool {
    match ssa.return_abi.as_ref() {
        Some(explicit_return::ReturnAbi::Direct(ty)) => *ty == ssa.pointer_type(),
        Some(explicit_return::ReturnAbi::Boxed) => true,
        None => false,
    }
}

/// 箱に入れて渡された値を取り出す。
fn received(
    id: Option<MirExprId>,
    value: &str,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> (EmittedValue, Option<String>) {
    let ty = id
        .and_then(|id| expr_map.get(&id))
        .map(|expr| expr.ty.clone());
    let Some(id) = id.filter(|_| !matches!(ty.as_deref(), Some("Unit" | "()"))) else {
        return (emit_unit_value(ssa), ty);
    };
    let value = EmittedValue {
        ty: ssa.pointer_type(),
        operand: value.into(),
        instrs: Vec::new(),
    };
    let expected = infer_expr_llvm_type(id, expr_map, ssa);
    let value = value::effect::receive(expected, ty.as_deref(), value, "handle escape", ssa);
    (value, ty)
}

fn jump(
    label: String,
    id: Option<MirExprId>,
    value: Option<(EmittedValue, Option<String>)>,
    expr_map: &HashMap<MirExprId, &MirExpr>,
    ssa: &mut LlvmBuilder,
) -> Vec<LlvmBlock> {
    let id = id.expect("ループの制御を見つけている");
    let action = match expr_map.get(&id).map(|expr| &expr.kind) {
        Some(MirExprKind::LoopControl { action }) => *action,
        _ => reml_mir::MirLoopAction::Break,
    };
    let value = value.map(|(value, ty)| panic_flow::JumpValue::Received(value, ty));
    panic_flow::loop_jump(label, id, action, value, expr_map, ssa).1
}
