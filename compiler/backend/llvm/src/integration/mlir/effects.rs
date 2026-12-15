//! 字句的に解決できる末尾再開と、ランタイムのタスク呼び出し。
use super::*;
use reml_api_ids::EffectOpId;
use reml_mir::{MirEffectCall, MirHandlerDecl, MirHandlerEntry};

// ハンドラにより解決済みの操作の証拠だけを許す。通常の型クラス辞書は引き続き拒否する。
pub(super) fn check_dictionaries(spec: &MirModuleSpec) -> Result<(), String> {
    let mut handled = HashSet::new();
    for function in &spec.functions {
        for expression in &function.exprs {
            if let MirWireExprKind::PerformCall { call } = &expression.kind {
                for &id in &expression.dict_ref_ids {
                    handled.insert((id, call.effect.name.as_str()));
                }
            }
        }
    }
    let mut ids = HashSet::new();
    for dict in &spec.dict_refs {
        let (Some(id), Some(name)) = (dict.id, dict.impl_id.as_deref()) else {
            return Err("未解決の辞書参照があります".into());
        };
        if !ids.insert(id)
            || !dict.requirements.is_empty()
            || !handled.contains(&(id, name))
            || !matches!(dict.ty.as_deref(), Some("Unit" | "Int" | "Int64" | "i64"))
        {
            return Err(format!("未対応の辞書参照です {name}"));
        }
    }
    for f in &spec.functions {
        if f.dict_ref_ids
            .iter()
            .chain(f.exprs.iter().flat_map(|e| &e.dict_ref_ids))
            .any(|id| !ids.contains(id))
        {
            return Err("未解決の辞書参照があります".into());
        }
    }
    Ok(())
}

// 入れ子のハンドラでは処理済みの操作名が効果行に残る場合がある。
// 対応する節があっても、各 perform の位置で有効なハンドラを改めて確認する。
pub(super) fn has_handler(function: &Function, effect: &str) -> bool {
    function.exprs.iter().any(|expr| {
        let MirWireExprKind::Handle{handler,..} = &expr.kind else {return false};
        handler.entries.iter().any(|entry| matches!(entry,
            MirHandlerEntry::Operation{name,..} if format!("{}::{name}", handler.name).eq_ignore_ascii_case(effect)))
    })
}

pub(super) fn is_join(id: Option<StdApiId>) -> bool {
    id == Some(StdApiId::from_canonical_path(
        "std.concurrency.task.join_task",
    ))
}

pub(super) fn is_cancel(id: Option<StdApiId>) -> bool {
    id == Some(StdApiId::from_canonical_path("std.concurrency.task.cancel"))
}

#[derive(Clone)]
pub(super) struct Handler<'a> {
    decl: &'a MirHandlerDecl,
    locals: Scope<'a>,
}

impl<'a> FunctionEmitter<'a, '_> {
    fn single_expression(&self, id: usize) -> Emit<&'a MirWireExpr> {
        let expression = self.expression(id)?;
        if let MirWireExprKind::Block {
            statements,
            defers,
            defer_lifo,
            tail: Some(tail),
        } = &expression.kind
        {
            if statements.is_empty() && defers.is_empty() && defer_lifo.is_empty() {
                return Ok(self.expression(*tail)?);
            }
        }
        Ok(expression)
    }

    pub(super) fn spawn_task(
        &mut self,
        expr: &MirWireExpr,
        call: &MirEffectCall,
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        if !self.runtime.options.poll_cancellation
            || call.effect.name != "effect.async.spawn"
            || call.effect_op_id != EffectOpId::from_manifest_key("effect.async.spawn.v1")
        {
            return Err(self.error(expr, "未対応の spawn 呼び出しです"));
        }
        let closure = self.closure(self.expression(call.argument)?, locals, true)?;
        let name = self.string_address("effect.async.spawn");
        let task = self.fresh(ValueType::TaskI64);
        self.line(format_args!("{task} = llvm.call @reml_perform1({name}, {closure}) : (!llvm.ptr, !llvm.ptr) -> !llvm.ptr"));
        // キューの参照とは別に、生成時に得た参照を返す。
        self.line(format_args!(
            "llvm.call @dec_ref({closure}) : (!llvm.ptr) -> ()"
        ));
        Ok(self.track_managed(task))
    }

    pub(super) fn cancel_task(
        &mut self,
        expr: &MirWireExpr,
        args: &[usize],
        locals: &Scope<'a>,
    ) -> Emit<()> {
        let [task, reason] = args else {
            return Err(self.error(expr, "cancel にはタスクと理由が必要です"));
        };
        let task = self.value(*task, locals)?;
        let reason = if matches!(&self.expression(*reason)?.kind, MirWireExprKind::Identifier {ident}
            if ident["name"]=="None" && !locals.contains_key("None"))
        {
            self.option_none(ValueType::Option(Box::new(ValueType::Text)))
        } else {
            self.value(*reason, locals)?
        };
        if task.ty != ValueType::TaskI64
            || reason.ty != ValueType::Option(Box::new(ValueType::Text))
        {
            return Err(self.error(expr, "cancel には Task<i64> と Option<Str> が必要です"));
        }
        self.line(format_args!("llvm.call @reml_std_concurrency_task_cancel({task}, {reason}) : (!llvm.ptr, !llvm.ptr) -> ()"));
        Ok(())
    }

    pub(super) fn join_task(
        &mut self,
        expr: &MirWireExpr,
        args: &[usize],
        locals: &Scope<'a>,
        ty: &ValueType,
    ) -> Emit<Value> {
        let [task] = args else {
            return Err(self.error(expr, "join の引数は一つです"));
        };
        let task = self.value(*task, locals)?;
        if task.ty != ValueType::TaskI64
            || !matches!(ty, ValueType::Result{ok,err} if **ok==I64 && **err==ValueType::AsyncError)
        {
            return Err(self.error(expr, "join の対象は Task<i64> に限ります"));
        }
        self.runtime.result = true;
        let result = self.fresh(ty.clone());
        self.line(format_args!("{result} = llvm.call @reml_std_concurrency_task_join_task({task}) : (!llvm.ptr) -> !llvm.ptr"));
        Ok(self.track_managed(result))
    }

    pub(super) fn handle_operation(
        &mut self,
        expr: &MirWireExpr,
        target: usize,
        handler: &'a MirHandlerDecl,
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let [MirHandlerEntry::Operation { params, body, .. }, MirHandlerEntry::Return {
            value_ident,
            body: returned,
            ..
        }] = handler.entries.as_slice()
        else {
            return Err(self.error(expr, "操作節と戻り節が一つずつ必要です"));
        };
        if handler.owner.is_some()
            || handler.effect_meta.is_some()
            || !matches!(params.len(), 1 | 2)
            || params.last().is_none_or(|p| p.name != "resume")
            || !matches!(
                self.single_expression(*body)?.kind,
                MirWireExprKind::Resume { .. }
            )
        {
            return Err(self.error(expr, "操作節は末尾で一度だけ再開する形に限ります"));
        }
        // 対象のブロック全体を通常どおり変換する。再開後の式や defer を飛ばさない。
        self.handlers.push(Handler {
            decl: handler,
            locals: locals.clone(),
        });
        let result = self.value(target, locals);
        self.handlers.pop();
        let result = result?;
        if result.ty != I64 {
            return Err(self.error(expr, "ハンドラ本体の結果は i64 に限ります"));
        }
        let mut bindings = locals.clone();
        bindings.insert(value_ident, Binding::Ssa(result));
        self.value(*returned, &bindings)
    }

    pub(super) fn perform_local(
        &mut self,
        expr: &MirWireExpr,
        call: &MirEffectCall,
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let index = self.handlers.iter().rposition(|h| matches!(&h.decl.entries[0],MirHandlerEntry::Operation{name,..}
            if call.effect.name==format!("{}::{name}",h.decl.name) && call.owner.as_ref().is_none_or(|owner|owner==&h.decl.name)))
            .ok_or_else(||self.error(expr,"操作を処理するハンドラがありません"))?;
        let handler = self.handlers[index].clone();
        let MirHandlerEntry::Operation { params, body, .. } = &handler.decl.entries[0] else {
            unreachable!()
        };
        if call.effect_op_id != EffectOpId::from_manifest_key(&call.effect.name) {
            return Err(self.error(expr, "操作 ID が一致しません"));
        }
        let argument = self.value(call.argument, locals)?;
        let mut bindings = handler.locals;
        match params.as_slice() {
            [_] if argument.ty == ValueType::Unit => {}
            [param, _]
                if argument.ty == I64
                    && TypeParser::new(self.sum_types).parse(&param.ty) == Ok(I64) =>
            {
                bindings.insert(param.name.as_str(), Binding::Ssa(argument));
            }
            _ => return Err(self.error(expr, "操作の引数型が一致しません")),
        }
        let MirWireExprKind::Resume { value } = self.single_expression(*body)?.kind else {
            unreachable!()
        };
        // 操作節の式はハンドラの定義側の環境で評価する。末尾再開なので、
        // 再開値を perform の位置に戻すだけで残りの継続を一度実行できる。
        let inner = self.handlers.split_off(index);
        let resumed = self.value(value, &bindings);
        self.handlers.extend(inner);
        let resumed = resumed?;
        if resumed.ty != I64 {
            return Err(self.error(expr, "再開値は i64 に限ります"));
        }
        Ok(resumed)
    }
}
