//! 別のタスクで動く処理に、ハンドラのない操作が残っていないかを調べる。
//!
//! 子のタスクは、起動した側の `handle` を使えない。操作ごとに、それを囲む `handle` を確かめ、
//! 同じモジュールの関数の呼び出しもたどる。ラムダは書かれた位置で呼ばれるものとみなす。
//! `Task.race` などへ渡した計算も、同じように別のタスクで動く。
//! 取り込んだ関数と、関数の値の中身は分からないので、残った操作は実行時に失敗する。
use super::*;
use typed::{TypedExpr, TypedExprKind as ExprKind, TypedHandlerDecl, TypedHandlerEntry};

type Operations = BTreeSet<String>;

/// 式から出ていく操作と呼び出し。囲む `handle` は、内側から外側へ番号でつなぐ。
#[derive(Default)]
struct Body<'a> {
    handlers: Vec<(Option<usize>, &'a TypedHandlerDecl)>,
    operations: Vec<(String, Option<usize>)>,
    calls: Vec<(String, Option<usize>)>,
}

impl<'a> Body<'a> {
    fn new(
        root: &'a TypedExpr,
        declared: &HashSet<&str>,
        functions: &HashMap<&str, usize>,
        locals: Option<&HashSet<Span>>,
    ) -> Self {
        let mut body = Self::default();
        let root = match &root.kind {
            ExprKind::TaskBody { body, .. } | ExprKind::Lambda { body, .. } => body,
            _ => root,
        };
        let mut work = vec![(root, None)];
        let mut children = Vec::new();
        while let Some((expr, within)) = work.pop() {
            let mut call = None;
            match &expr.kind {
                // 起動した処理の操作は、起動した側へは伝わらない。
                ExprKind::TaskBody { .. } => continue,
                ExprKind::Handle { target, handler } => {
                    body.handlers.push((within, handler));
                    work.push((target, Some(body.handlers.len() - 1)));
                    work.extend(handler.entries.iter().map(|entry| match entry {
                        TypedHandlerEntry::Operation { body, .. }
                        | TypedHandlerEntry::Return { body, .. } => (body, within),
                    }));
                    continue;
                }
                ExprKind::PerformCall { call }
                    if call.owner.as_deref()
                        != Some(reml_contracts::stdlib_api::STANDARD_IO_EFFECT_OWNER)
                        && !reml_contracts::stdlib_api::is_time_sleep_effect(&call.effect.name) =>
                {
                    let (owner, _) = effect_owner_operation(&call.effect.name);
                    if owner.is_some_and(|owner| declared.contains(owner.as_str())) {
                        body.operations.push((call.effect.name.clone(), within));
                    }
                }
                ExprKind::Call {
                    callee, qualified, ..
                } => {
                    call =
                        typed_call_name(callee, qualified.as_ref()).map(|name| (name, callee.span))
                }
                ExprKind::Identifier { ident } => call = Some((ident.name.clone(), expr.span)),
                _ => {}
            }
            let starts_tasks = started_works(expr).is_some();
            if let Some((name, span)) = call {
                let local = locals.is_some_and(|locals| locals.contains(&span));
                if !local && functions.contains_key(name.as_str()) {
                    body.calls.push((name, within));
                }
            }
            push_typed_expr_children(expr, true, &mut children);
            if starts_tasks {
                children.retain(|child| {
                    !matches!(child.kind, ExprKind::Lambda { .. } | ExprKind::Array { .. })
                });
            }
            work.extend(children.drain(..).map(|child| (child, within)));
        }
        body
    }

    fn handles(&self, mut within: Option<usize>, operation: &str) -> bool {
        let (owner, name) = effect_owner_operation(operation);
        while let Some((outer, handler)) = within.map(|index| &self.handlers[index]) {
            let handled = owner.as_deref() == Some(handler.name.name.as_str())
                && handler.entries.iter().any(|entry| {
                    matches!(entry, TypedHandlerEntry::Operation { name: own, .. } if own.name == name)
                });
            if handled {
                return true;
            }
            within = *outer;
        }
        false
    }

    fn unhandled(&self, functions: &HashMap<&str, usize>, known: &[Operations]) -> Operations {
        let called = self.calls.iter().flat_map(|(name, within)| {
            known[functions[name.as_str()]]
                .iter()
                .map(|operation| (operation, *within))
        });
        self.operations
            .iter()
            .map(|(operation, within)| (operation, *within))
            .chain(called)
            .filter(|(operation, within)| !self.handles(*within, operation))
            .map(|(operation, _)| operation.clone())
            .collect()
    }
}

/// 別のタスクで計算を動かす標準の関数なら、その計算を返す。
fn started_works(expr: &TypedExpr) -> Option<Vec<&TypedExpr>> {
    const STARTERS: [&str; 5] = [
        "std.concurrency.task.first_ok",
        "std.concurrency.task.race",
        "std.concurrency.task.spawn_supervised",
        "std.concurrency.task.task_scope.spawn",
        "std.concurrency.task.timeout",
    ];
    let ExprKind::Call { callee, args, .. } = &expr.kind else {
        return None;
    };
    let api = expr.std_api_id.or(callee.std_api_id)?;
    if !STARTERS
        .iter()
        .any(|path| api == StdApiId::from_canonical_path(path))
    {
        return None;
    }
    let mut works = Vec::new();
    for argument in args {
        match &argument.kind {
            ExprKind::Array { elements } => works.extend(elements),
            _ if argument.ty.starts_with("()") && argument.ty.contains("->") => {
                works.push(argument);
            }
            _ => {}
        }
    }
    Some(works)
}

pub(super) fn unhandled_in_tasks(
    module: &typed::TypedModule,
    local_references: &HashMap<String, HashSet<Span>>,
) -> Vec<TypecheckViolation> {
    let declared: HashSet<_> = module
        .effect_declarations
        .iter()
        .map(|effect| effect.name.as_str())
        .collect();
    let mut started = Vec::new();
    {
        let mut find = |body, locals| {
            visit_typed_expr(body, &mut |expr| match &expr.kind {
                ExprKind::Spawn { expr: child }
                | ExprKind::TaskOp {
                    operation: typed::TaskOperation::RaceArm,
                    argument: Some(child),
                } => started.push((expr.span, child.as_ref(), locals)),
                _ => started.extend(
                    started_works(expr)
                        .into_iter()
                        .flatten()
                        .map(|child| (expr.span, child, locals)),
                ),
            });
        };
        for function in &module.functions {
            find(&function.body, local_references.get(&function.name));
        }
        for test in &module.tests {
            find(&test.body, None);
        }
    }
    if started.is_empty() || declared.is_empty() {
        return Vec::new();
    }

    let functions: HashMap<_, _> = module
        .functions
        .iter()
        .enumerate()
        .map(|(index, function)| (function.name.as_str(), index))
        .collect();
    let bodies: Vec<_> = module
        .functions
        .iter()
        .map(|function| {
            let locals = local_references.get(&function.name);
            Body::new(&function.body, &declared, &functions, locals)
        })
        .collect();
    let mut known = vec![Operations::new(); bodies.len()];
    loop {
        let next: Vec<_> = bodies
            .iter()
            .map(|body| body.unhandled(&functions, &known))
            .collect();
        if next == known {
            break;
        }
        known = next;
    }

    let mut violations = Vec::new();
    for (span, child, locals) in started {
        let body = Body::new(child, &declared, &functions, locals);
        for operation in body.unhandled(&functions, &known) {
            let mut violation = TypecheckViolation::record_field_error(
                span,
                "language.task.unhandled_effect",
                format!("別のタスクで動く処理に、ハンドラのない操作 `{operation}` が残っています。`spawn` と `race` の枝は、外側のハンドラを引き継ぎません。その処理の中を `handle` で囲んでください"),
            );
            violation.notes.clear();
            violations.push(violation);
        }
    }
    violations
}
