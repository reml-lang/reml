//! 既存ランタイムの panic を呼び出し元へ伝え、予約済みの後始末を実行する。

use super::*;

pub(super) fn needs_panic_unwind(function: &Function) -> bool {
    function.exprs.iter().any(|expr| match &expr.kind {
        MirWireExprKind::Panic { .. } | MirWireExprKind::AsCast { .. } => true,
        MirWireExprKind::Block { statements, .. } => statements
            .iter()
            .any(|stmt| matches!(stmt.kind, MirWireStmtKind::Defer { .. })),
        _ => false,
    })
}

impl FunctionEmitter<'_, '_> {
    pub(super) fn cancellation_checkpoint(&mut self) {
        // 後始末の実行中は、直接 LLVM と同様に取消しを再確認しない。
        if !self.runtime.options.poll_cancellation || self.result_type.is_none() {
            return;
        }
        let cancelled = self.fresh(ValueType::Bool);
        self.line(format_args!(
            "{cancelled} = llvm.call @reml_native_task_poll_cancellation_v1() : () -> i1"
        ));
        // ランタイムが取消しの理由を登録済みなので、新しい panic を発生させない。
        self.panic_if(&cancelled, self.scope_mark(), None, |_| {});
    }

    pub(super) fn raise_panic(&mut self, argument: Option<usize>) -> Emit<()> {
        let (data, length) = if let Some(id) = argument {
            let literal = self.expression(id)?;
            let text = self.string_literal(literal)?;
            (self.string_address(text), text.len())
        } else {
            let null = format!("%panic_null_{}", self.new_value_index());
            self.line(format_args!("{null} = llvm.mlir.zero : !llvm.ptr"));
            (null, 0)
        };
        self.raise_message(&data, length);
        self.emit_panic_exit(self.scope_mark(), None);
        Err(Exit::Terminated)
    }

    pub(super) fn raise_message(&mut self, data: &str, length: usize) {
        let length = self.integer_constant(length, I64);
        self.raise_message_with_length(data, &length);
    }

    pub(super) fn raise_message_with_length(&mut self, data: &str, length: &Value) {
        self.runtime.panic_raise = true;
        self.line(format_args!(
            "llvm.call @reml_panic_raise({data}, {length}) : (!llvm.ptr, i64) -> ()"
        ));
    }

    pub(super) fn panic_generation(&mut self) -> Value {
        self.runtime.panic_checkpoint = true;
        let value = self.fresh(I64);
        self.line(format_args!(
            "{value} = llvm.call @reml_panic_generation() : () -> i64"
        ));
        value
    }

    pub(super) fn checked_runtime_call<T>(&mut self, emit: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.panic_generation();
        let result = emit(self);
        self.check_panic(&before, self.scope_mark(), None, false);
        result
    }

    pub(super) fn check_panic(
        &mut self,
        before: &Value,
        pending: defer::ScopeMark,
        retained: Option<&Value>,
        is_return: bool,
    ) {
        let after = self.panic_generation();
        let failed = self.fresh(ValueType::Bool);
        self.line(format_args!(
            "{failed} = arith.cmpi ne, {before}, {after} : i64"
        ));
        self.panic_if(&failed, pending, retained, |emitter| {
            if is_return {
                if let Some(value) = retained.filter(|value| matches!(value.ty, ValueType::Result { .. })) {
                    emitter.runtime.result = true;
                    emitter.line(format_args!("llvm.call @reml_panic_keep_returned_error_v1({value}, {before}) : (!llvm.ptr, i64) -> ()"));
                }
            }
        });
    }

    pub(super) fn panic_if(
        &mut self,
        failed: &Value,
        pending: defer::ScopeMark,
        retained: Option<&Value>,
        raise: impl FnOnce(&mut Self),
    ) {
        if self.runtime.propagate_panic {
            let failure = self.new_label();
            let success = self.new_label();
            self.line(format_args!("cf.cond_br {failed}, {failure}, {success}"));
            self.line(format_args!("{failure}:"));
            raise(self);
            self.emit_panic_exit(pending, retained);
            self.line(format_args!("{success}:"));
        } else {
            self.line(format_args!("scf.if {failed} {{"));
            self.indent += 2;
            raise(self);
            self.finish_panic_in_region();
            self.indent -= 2;
            self.line(format_args!("}}"));
        }
    }

    pub(super) fn panic_if_value(
        &mut self,
        failed: &Value,
        ty: &ValueType,
        raise: impl FnOnce(&mut Self),
        success: impl FnOnce(&mut Self) -> Value,
    ) -> Value {
        if self.runtime.propagate_panic {
            self.panic_if(failed, self.scope_mark(), None, raise);
            return success(self);
        }
        // ランタイムを呼ぶ分岐と、正常値を計算する分岐を分ける。
        let result = self.fresh(ty.clone());
        self.line(format_args!("{result} = scf.if {failed} -> ({ty}) {{"));
        self.indent += 2;
        raise(self);
        self.finish_panic_in_region();
        let zero = self.fresh(ty.clone());
        self.line(format_args!("{zero} = llvm.mlir.zero : {ty}"));
        self.line(format_args!("scf.yield {zero} : {ty}"));
        self.indent -= 2;
        self.line(format_args!("}} else {{"));
        self.indent += 2;
        let value = success(self);
        self.line(format_args!("scf.yield {value} : {ty}"));
        self.indent -= 2;
        self.line(format_args!("}}"));
        result
    }

    fn finish_panic_in_region(&mut self) {
        self.release_owners(0..self.active_owners.len());
        self.line(format_args!("llvm.call @reml_panic_finish() : () -> ()"));
    }

    pub(super) fn emit_panic_exit(&mut self, pending: defer::ScopeMark, retained: Option<&Value>) {
        if let Some(value) = retained.filter(|value| value.ty.is_managed()) {
            self.line(format_args!(
                "llvm.call @dec_ref({value}) : (!llvm.ptr) -> ()"
            ));
        }
        self.unwind_scopes(pending);
        // 呼び出し元は panic の世代を確認し、この仮の戻り値を使わずに巻き戻す。
        if let Some(ty) = self.result_type.clone().filter(|ty| *ty != ValueType::Unit) {
            let value = self.fresh(ty);
            self.line(format_args!("{value} = llvm.mlir.zero : {}", value.ty));
            self.line(format_args!("func.return {value} : {}", value.ty));
        } else {
            self.unit_terminator();
        }
    }
}
