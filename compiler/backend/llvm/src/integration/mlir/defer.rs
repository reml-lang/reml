//! スコープを抜ける制御フローと、到達済みの defer の順序を扱う。

use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct ScopeMark {
    owners: usize,
    defers: usize,
    depth: usize,
}

#[derive(Clone, Copy)]
enum ScopeExit<'a> {
    Normal {
        retained: Option<&'a Value>,
        is_return: bool,
    },
    Panic,
}

pub(super) struct DeferredFunction<'a> {
    pub(super) function: &'a Function,
    helper: usize,
    expr: usize,
    captures: Vec<(&'a str, Binding)>,
    ancestors: HashSet<usize>,
}

impl Binding {
    fn operand(&self) -> &Value {
        match self {
            Self::Ssa(value) | Self::Slot { address: value, .. } => value,
        }
    }

    fn parameter_type(&self) -> String {
        match self {
            Self::Ssa(value) => value.ty.to_string(),
            Self::Slot { .. } => "!llvm.ptr".into(),
        }
    }

    fn with_parameter_index(mut self, index: usize) -> Self {
        match &mut self {
            Self::Ssa(value) | Self::Slot { address: value, .. } => value.index = index,
        }
        self
    }
}

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn register_defer(&mut self, expr: usize, locals: &Scope<'a>) {
        let helper = self.runtime.defer_helpers;
        self.runtime.defer_helpers += 1;
        let mut captures: Vec<_> = locals
            .iter()
            .map(|(&name, binding)| (name, binding.clone()))
            .collect();
        captures.sort_unstable_by_key(|(name, _)| *name);
        // 登録時の束縛を渡し、可変束縛は後始末の実行時に同じスロットから読む。
        let args = captures
            .iter()
            .map(|(_, binding)| binding.operand().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let types = captures
            .iter()
            .map(|(_, binding)| binding.parameter_type())
            .collect::<Vec<_>>()
            .join(", ");
        self.active_defers.push(format!(
            "func.call @reml_mlir_defer{helper}({args}) : ({types}) -> ()"
        ));
        self.deferred.push_back(DeferredFunction {
            function: self.function,
            helper,
            expr,
            captures,
            ancestors: self.active.clone(),
        });
    }

    pub(super) fn emit_deferred(
        mut self,
        action: DeferredFunction<'a>,
        module: &mut String,
    ) -> Result<(), String> {
        self.result_type = None;
        self.result_return_positions.clear();
        self.next_value = action.captures.len();
        self.active = action.ancestors;
        let mut locals = Scope::new();
        let mut params = Vec::new();
        for (index, (name, binding)) in action.captures.into_iter().enumerate() {
            let binding = binding.with_parameter_index(index);
            params.push(format!(
                "{}: {}",
                binding.operand(),
                binding.parameter_type()
            ));
            locals.insert(name, binding);
        }
        match self.in_scope(|emitter| emitter.discard(action.expr, &locals)) {
            Ok(()) => self.line(format_args!("func.return")),
            Err(Exit::Terminated) => {}
            Err(Exit::Diagnostic(message)) => return Err(message),
        }
        self.write_function(
            module,
            &format!("@reml_mlir_defer{}", action.helper),
            &params,
            None,
        );
        Ok(())
    }

    pub(super) fn scope_mark(&self) -> ScopeMark {
        ScopeMark {
            owners: self.active_owners.len(),
            defers: self.active_defers.len(),
            depth: self.active_scopes.len(),
        }
    }

    fn enter_scope(&mut self) -> ScopeMark {
        let mark = self.scope_mark();
        self.active_scopes.push(mark);
        mark
    }

    pub(super) fn in_scope<T>(&mut self, emit: impl FnOnce(&mut Self) -> Emit<T>) -> Emit<T> {
        let mark = self.enter_scope();
        let result = emit(self);
        self.close_scope(mark, result)
    }

    pub(super) fn close_scope<T>(&mut self, mark: ScopeMark, result: Emit<T>) -> Emit<T> {
        if result.is_ok() {
            self.cleanup_scope(mark);
        }
        self.truncate_scope(mark);
        result
    }

    pub(super) fn in_value_scope(
        &mut self,
        emit: impl FnOnce(&mut Self) -> Emit<Value>,
    ) -> Emit<Value> {
        self.in_value_scope_inner(false, emit)
    }

    pub(super) fn in_block_value_scope(
        &mut self,
        id: usize,
        emit: impl FnOnce(&mut Self) -> Emit<Value>,
    ) -> Emit<Value> {
        self.in_value_scope_inner(self.result_return_positions.contains(&id), emit)
    }

    fn in_value_scope_inner(
        &mut self,
        is_return: bool,
        emit: impl FnOnce(&mut Self) -> Emit<Value>,
    ) -> Emit<Value> {
        let mark = self.enter_scope();
        let result = emit(self);
        if let Ok(value) = &result {
            self.retain_managed(value);
            self.finish_scope(mark, Some(value), is_return);
        }
        self.truncate_scope(mark);
        result
    }

    pub(super) fn truncate_scope(&mut self, mark: ScopeMark) {
        self.active_defers.truncate(mark.defers);
        self.active_owners.truncate(mark.owners);
        self.active_scopes.truncate(mark.depth);
    }

    pub(super) fn cleanup_scope(&mut self, mark: ScopeMark) {
        self.finish_scope(mark, None, false);
    }

    pub(super) fn cleanup_scope_retaining(&mut self, mark: ScopeMark, value: &Value) {
        self.retain_managed(value);
        self.finish_scope(mark, Some(value), false);
    }

    pub(super) fn cleanup_return(&mut self, value: &Value) {
        self.retain_managed(value);
        self.finish_scope(ScopeMark::default(), Some(value), true);
    }

    fn finish_scope(&mut self, mark: ScopeMark, retained: Option<&Value>, is_return: bool) {
        self.emit_scope_exits(
            mark,
            self.scope_mark(),
            ScopeExit::Normal {
                retained,
                is_return,
            },
        );
    }

    pub(super) fn unwind_scopes(&mut self, pending: ScopeMark) {
        self.emit_scope_exits(ScopeMark::default(), pending, ScopeExit::Panic);
    }

    fn emit_scope_exits(&mut self, mark: ScopeMark, mut end: ScopeMark, exit: ScopeExit<'_>) {
        // 外側の後始末に移る前に、内側で取得した借用を解放する。
        for depth in (mark.depth..end.depth).rev() {
            let boundary = self.active_scopes[depth];
            self.emit_scope_exit(boundary, end, exit);
            end = boundary;
        }
        self.emit_scope_exit(mark, end, exit);
    }

    fn emit_scope_exit(&mut self, mark: ScopeMark, end: ScopeMark, exit: ScopeExit<'_>) {
        let checkpoint = match exit {
            ScopeExit::Normal {
                retained,
                is_return,
            } if end.defers > mark.defers => Some((self.panic_generation(), retained, is_return)),
            _ => None,
        };
        // 呼び出し先で panic が起きても戻るので、残りの予約をここで順に実行する。
        for index in (mark.defers..end.defers).rev() {
            let call = self.active_defers[index].clone();
            self.line(format_args!(
                "llvm.call @reml_panic_cleanup_enter() : () -> ()"
            ));
            self.line(format_args!("{call}"));
            self.line(format_args!(
                "llvm.call @reml_panic_cleanup_leave() : () -> ()"
            ));
        }
        self.release_owners(mark.owners..end.owners);
        if let Some((before, retained, is_return)) = checkpoint {
            self.check_panic(&before, mark, retained, is_return);
        }
    }
}
