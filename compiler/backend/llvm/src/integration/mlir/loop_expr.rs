//! loop の繰り返しと break が渡す値を、基本ブロックで表す。

use super::*;

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn loop_head(&mut self, result: LoopResult) -> LoopTargets {
        let condition = self.new_label();
        let exit = self.new_label();
        self.line(format_args!("cf.br {condition}"));
        self.line(format_args!("{condition}:"));
        self.cancellation_checkpoint();
        LoopTargets {
            condition,
            exit,
            scope: self.scope_mark(),
            result,
            has_break: false,
        }
    }

    pub(super) fn emit_loop_body(
        &mut self,
        targets: LoopTargets,
        body: impl FnOnce(&mut Self) -> Emit<()>,
    ) -> Emit<LoopTargets> {
        self.loop_targets.push(targets);
        let result = body(self);
        let targets = self.loop_targets.pop().expect("ループの分岐先を登録済み");
        match self.close_scope(targets.scope, result) {
            Ok(()) => self.line(format_args!("cf.br {}", targets.condition)),
            Err(Exit::Terminated) => {}
            Err(error) => return Err(error),
        }
        Ok(targets)
    }

    pub(super) fn unconditional_loop(
        &mut self,
        body: usize,
        result: LoopResult,
        locals: &Scope<'a>,
    ) -> Emit<Option<Value>> {
        let targets = self.loop_head(result);
        let targets = self.emit_loop_body(targets, |emitter| emitter.discard(body, locals))?;
        if !targets.has_break {
            return Err(Exit::Terminated);
        }
        let exit = targets.exit;
        if let LoopResult::Value(result) = targets.result {
            self.line(format_args!("{exit}({result}: {}):", result.ty));
            Ok(Some(self.track_managed(result)))
        } else {
            self.line(format_args!("{exit}:"));
            Ok(None)
        }
    }

    pub(super) fn break_loop(
        &mut self,
        expr: &MirWireExpr,
        operand: Option<usize>,
        locals: &Scope<'a>,
    ) -> Emit<()> {
        let targets = self
            .loop_targets
            .last()
            .cloned()
            .ok_or_else(|| self.error(expr, "break に対応するループがありません"))?;
        if operand.is_some() && matches!(targets.result, LoopResult::Conditional) {
            return Err(self.error(expr, "値付きの break には loop が必要です"));
        }
        let value = if let Some(operand) = operand {
            let ty = &self.expression(operand)?.ty;
            if normalize_mir_type_label(ty) == "()" || ty == "Never" {
                self.discard(operand, locals)?;
                None
            } else {
                Some(self.value(operand, locals)?)
            }
        } else {
            None
        };
        match (&targets.result, &value) {
            (LoopResult::Value(result), Some(value)) if result.ty == value.ty => {
                // 脱出するスコープを解放する前に、結果として渡す参照を保持する。
                self.cleanup_scope_retaining(targets.scope, value);
            }
            (LoopResult::Conditional | LoopResult::Unit, None) => self.cleanup_scope(targets.scope),
            _ => return Err(self.error(expr, "break の値がループの結果型と一致しません")),
        }
        self.loop_targets
            .last_mut()
            .expect("現在のループ")
            .has_break = true;
        let exit = targets.exit;
        if let Some(value) = value {
            self.line(format_args!("cf.br {exit}({value} : {})", value.ty));
        } else {
            self.line(format_args!("cf.br {exit}"));
        }
        Err(Exit::Terminated)
    }

    pub(super) fn continue_loop(&mut self, expr: &MirWireExpr) -> Emit<()> {
        let targets = self
            .loop_targets
            .last()
            .ok_or_else(|| self.error(expr, "continue に対応するループがありません"))?;
        let head = targets.condition;
        self.cleanup_scope(targets.scope);
        self.line(format_args!("cf.br {head}"));
        Err(Exit::Terminated)
    }
}
