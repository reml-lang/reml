//! 読んだ後に変数が書き換わる値を、使い終わるまで保持する。
//!
//! `match p with | Some(a) -> { p = None; a }` や `f(a, { a = g(); a })` では、変数を読んだ値を
//! 使い終わる前に、同じ変数への代入が古い値を解放する。変数の読み取りは参照数を増やさないので、
//! そのままでは解放済みの値を使う。読み取りを `{ let held = p; held }` に置き換え、値の所有者を
//! 一つ増やす。欄や添字の読み取りは自分で参照数を増やすので、対象にしない。

use super::*;
use std::collections::BTreeSet;

type Names = Rc<BTreeSet<String>>;

pub(super) fn hold(function: &mut MirFunction, registry: &CtorRegistry) {
    let assigns = function.exprs.iter().any(|expr| {
        matches!(&expr.kind, MirExprKind::Block { statements, .. }
            if statements.iter().any(|stmt| matches!(stmt.kind, MirStmtKind::Assign { .. })))
    });
    if !assigns {
        return;
    }
    let mut next = function
        .exprs
        .iter()
        .map(|expr| expr.id + 1)
        .max()
        .unwrap_or_default();
    let mut added = Vec::new();
    let mut replaced = Vec::new();
    {
        let by_id: HashMap<_, _> = function.exprs.iter().map(|expr| (expr.id, expr)).collect();
        let mut assigned = HashMap::new();
        for (parent, expr) in function.exprs.iter().enumerate() {
            let operands = operands(&expr.kind);
            if operands.len() < 2 {
                continue;
            }
            // 後ろから見て、その位置より後で代入される変数を集める。
            let mut later = BTreeSet::new();
            for (position, id) in operands.iter().enumerate().rev() {
                if let Some((read, name)) = by_id.get(id).and_then(|read| {
                    let MirExprKind::Identifier { summary } = &read.kind else {
                        return None;
                    };
                    Some((*read, extract_local_name_from_summary(summary)?))
                }) {
                    if later.contains(&name) && shares(&read.ty, registry) {
                        replaced.push((parent, position, next + 1));
                        added.extend(held_read(read, next));
                        next += 2;
                    }
                }
                later.extend(assigned_names(*id, &by_id, &mut assigned).iter().cloned());
            }
        }
    }
    for (parent, position, id) in replaced {
        if let Some(operand) = operands_mut(&mut function.exprs[parent].kind)
            .into_iter()
            .nth(position)
        {
            *operand = id;
        }
    }
    function.exprs.append(&mut added);
}

/// `{ let held = <読み取り>; held }` を作る。`next` はブロックの末尾、`next + 1` はブロックの番号。
fn held_read(read: &MirExpr, next: MirExprId) -> [MirExpr; 2] {
    let name = format!("__reml_held_{next}");
    let node = |id, kind| MirExpr {
        id,
        span: read.span,
        ty: read.ty.clone(),
        std_api_id: None,
        runtime_call_id: None,
        kind,
    };
    [
        node(
            next,
            MirExprKind::Identifier {
                summary: name.clone(),
            },
        ),
        node(
            next + 1,
            MirExprKind::Block {
                statements: vec![MirStmt {
                    kind: MirStmtKind::Let {
                        pattern: MirPattern {
                            ty: Some(read.ty.clone()),
                            kind: MirPatternKind::Var { name },
                        },
                        value: read.id,
                        mutable: false,
                    },
                }],
                tail: Some(next),
                defers: Vec::new(),
                defer_lifo: Vec::new(),
            },
        ),
    ]
}

/// 代入で解放される値で、所有者を増やせる型か。
fn shares(ty: &str, registry: &CtorRegistry) -> bool {
    let scalar = matches!(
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
    );
    // 持ち主が1つの値は、読み取りが所有権を移す。
    !scalar
        && !ty.starts_with('&')
        && !registry.owns_resource(ty)
        && !registry.owns_storage(ty)
        && !ty
            .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
            .any(|name| {
                is_resource_owner_type(name) && !registry.declares_sum(name)
                    || matches!(name, "Slot" | "Buffer" | "Queue" | "ReadView" | "Table")
                        && !registry.declares_sum(name)
            })
}

/// 評価する順の子の式。自分より前の値を使い終わらないうちに評価するものだけを並べる。
fn operands(kind: &MirExprKind) -> Vec<MirExprId> {
    match kind {
        MirExprKind::Match { target, arms, .. } => std::iter::once(*target)
            .chain(
                arms.iter()
                    .flat_map(|arm| arm.guard.into_iter().chain([arm.body])),
            )
            .collect(),
        MirExprKind::Call { callee, args } => std::iter::once(*callee)
            .chain(args.iter().copied())
            .collect(),
        MirExprKind::Binary { left, right, .. } => vec![*left, *right],
        MirExprKind::Index { target, index } => vec![*target, *index],
        MirExprKind::FormatCall { args, .. }
        | MirExprKind::Tuple { elements: args }
        | MirExprKind::Array { elements: args } => args.clone(),
        MirExprKind::Record { fields, .. } => fields.iter().map(|field| field.value).collect(),
        _ => Vec::new(),
    }
}

/// `operands` と同じ順の書き換え先。
fn operands_mut(kind: &mut MirExprKind) -> Vec<&mut MirExprId> {
    match kind {
        MirExprKind::Match { target, arms, .. } => std::iter::once(target)
            .chain(
                arms.iter_mut()
                    .flat_map(|arm| arm.guard.iter_mut().chain([&mut arm.body])),
            )
            .collect(),
        MirExprKind::Call { callee, args } => std::iter::once(callee).chain(args).collect(),
        MirExprKind::Binary { left, right, .. } => vec![left, right],
        MirExprKind::Index { target, index } => vec![target, index],
        MirExprKind::FormatCall { args, .. }
        | MirExprKind::Tuple { elements: args }
        | MirExprKind::Array { elements: args } => args.iter_mut().collect(),
        MirExprKind::Record { fields, .. } => {
            fields.iter_mut().map(|field| &mut field.value).collect()
        }
        _ => Vec::new(),
    }
}

/// 式の評価中に代入されうる局所変数の名前。
fn assigned_names(
    id: MirExprId,
    by_id: &HashMap<MirExprId, &MirExpr>,
    known: &mut HashMap<MirExprId, Names>,
) -> Names {
    if let Some(names) = known.get(&id) {
        return names.clone();
    }
    // 循環した入力でも止まるよう、先に空の結果を置く。
    known.insert(id, Names::default());
    let Some(expr) = by_id.get(&id) else {
        return Names::default();
    };
    let mut names = BTreeSet::new();
    let mut children = operands(&expr.kind);
    match &expr.kind {
        MirExprKind::Block {
            statements,
            tail,
            defers,
            ..
        } => {
            for stmt in statements {
                match &stmt.kind {
                    MirStmtKind::Let { value, .. }
                    | MirStmtKind::Expr { expr: value }
                    | MirStmtKind::Defer { expr: value } => children.push(*value),
                    MirStmtKind::Assign { target, value } => {
                        names.extend(assigned_root(*target, by_id));
                        children.extend([*target, *value]);
                    }
                }
            }
            children.extend(tail);
            children.extend(defers);
        }
        MirExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => children.extend([*condition, *then_branch, *else_branch]),
        MirExprKind::While { condition, body } => children.extend([*condition, *body]),
        MirExprKind::EffectBlock { body: child }
        | MirExprKind::Unsafe { body: child }
        | MirExprKind::Loop { body: child }
        | MirExprKind::WhileMatch { matched: child }
        | MirExprKind::IterOpen { source: child }
        | MirExprKind::IterNext { cursor: child }
        | MirExprKind::BreakValue { value: child }
        | MirExprKind::AsCast { expr: child, .. }
        | MirExprKind::ArrayLength { target: child }
        | MirExprKind::ArrayRepeat { value: child, .. }
        | MirExprKind::Propagate { expr: child }
        | MirExprKind::FieldAccess { target: child, .. }
        | MirExprKind::TupleAccess { target: child, .. }
        | MirExprKind::PerformCall {
            argument: child, ..
        }
        | MirExprKind::Resume { value: child } => children.push(*child),
        MirExprKind::Return { value } | MirExprKind::Panic { argument: value } => {
            children.extend(value);
        }
        MirExprKind::Handle { target, handler } => {
            children.push(*target);
            children.extend(handler.entries.iter().map(|entry| match entry {
                MirHandlerEntry::Operation { body, .. } | MirHandlerEntry::Return { body, .. } => {
                    *body
                }
            }));
        }
        MirExprKind::LlvmIr { inputs, .. } => children.extend(inputs),
        MirExprKind::Asm {
            inputs, outputs, ..
        } => {
            children.extend(inputs.iter().map(|input| input.expr));
            for output in outputs {
                names.extend(assigned_root(output.target, by_id));
            }
        }
        // クロージャは外の変数に代入できない。
        _ => {}
    }
    for child in children {
        names.extend(assigned_names(child, by_id, known).iter().cloned());
    }
    let names = Rc::new(names);
    known.insert(id, names.clone());
    names
}

/// 代入先の変数。欄や要素への代入なら、その根元の変数。
fn assigned_root(mut id: MirExprId, by_id: &HashMap<MirExprId, &MirExpr>) -> Option<String> {
    loop {
        match &by_id.get(&id)?.kind {
            MirExprKind::Identifier { summary } => return extract_local_name_from_summary(summary),
            MirExprKind::FieldAccess { target, .. }
            | MirExprKind::TupleAccess { target, .. }
            | MirExprKind::Index { target, .. } => id = *target,
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expr(id: MirExprId, ty: &str, kind: MirExprKind) -> MirExpr {
        MirExpr {
            id,
            span: None,
            ty: ty.into(),
            std_api_id: None,
            runtime_call_id: None,
            kind,
        }
    }

    fn read(id: MirExprId, name: &str, ty: &str) -> MirExpr {
        expr(
            id,
            ty,
            MirExprKind::Identifier {
                summary: name.into(),
            },
        )
    }

    /// `(a, { <target> = b })` または、順を入れ替えた組。
    fn pair(ty: &str, target: &str, assign_first: bool) -> MirFunction {
        let mut function = MirFunction::new("pair", "ccc");
        let assignment = MirExprKind::Block {
            statements: vec![MirStmt {
                kind: MirStmtKind::Assign {
                    target: 2,
                    value: 3,
                },
            }],
            tail: None,
            defers: Vec::new(),
            defer_lifo: Vec::new(),
        };
        let elements = if assign_first { vec![4, 1] } else { vec![1, 4] };
        function.exprs = vec![
            read(1, "a", ty),
            read(2, target, ty),
            read(3, "b", ty),
            expr(4, "()", assignment),
            expr(5, "Unknown", MirExprKind::Tuple { elements }),
        ];
        function.body = Some(5);
        function
    }

    fn held(mut function: MirFunction) -> bool {
        hold(&mut function, &CtorRegistry::default());
        let MirExprKind::Tuple { elements } = &function.exprs[4].kind else {
            panic!("組の式が残る");
        };
        let held = elements.iter().any(|id| *id > 5);
        assert_eq!(function.exprs.len(), if held { 7 } else { 5 });
        held
    }

    #[test]
    fn only_reads_before_an_assignment_are_held() {
        assert!(held(pair("Str", "a", false)));
        assert!(!held(pair("Str", "a", true)));
        assert!(!held(pair("Str", "c", false)));
    }

    #[test]
    fn scalars_borrows_and_single_owners_are_not_held() {
        for ty in ["i64", "Bool", "&Str", "File", "Option<File>", "Buffer<i64>"] {
            assert!(!held(pair(ty, "a", false)), "{ty}");
        }
    }
}
