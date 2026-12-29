//! Converts function values to the existing runtime closure ABI.

use super::*;
use std::collections::BTreeSet;

pub(super) fn split_callable_type(token: &str) -> Option<(&str, &str)> {
    let params = token.strip_prefix('(')?;
    let mut depth = 0;
    for (index, character) in params.char_indices() {
        match character {
            '(' => depth += 1,
            ')' if depth == 0 => {
                let result = params[index + 1..].trim_start().strip_prefix("->")?;
                return Some((&params[..index], result.trim()));
            }
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

impl Lowerer<'_> {
    pub(super) fn callable(&self, id: usize, ty: ScalarType) -> Result<CallableType, LowerError> {
        match ty {
            ScalarType::Closure(layout) => Ok(self.module.types.callables[layout].clone()),
            _ => Err(self.error(id, "クロージャに関数型が必要です")),
        }
    }

    pub(super) fn named_closure(
        &mut self,
        id: usize,
        ty: ScalarType,
        signature: &Signature,
    ) -> Result<Value, LowerError> {
        let callable = self.callable(id, ty)?;
        if callable.params != signature.params || callable.result != signature.result {
            return Err(self.error(id, "関数値の型が宣言と一致しません"));
        }
        let entry = if let Some(index) = self.module.generated.named_wrappers.get(&signature.index)
        {
            *index
        } else {
            let index = self.closure_entry(callable.params.len(), callable.result, |wrapper| {
                let args = callable
                    .params
                    .iter()
                    .enumerate()
                    .map(|(index, ty)| wrapper.closure_argument(index, *ty))
                    .collect();
                let value = wrapper.value(callable.result);
                wrapper.call_operation(Operation::Call(value, signature.index, args))?;
                Ok((value, callable.result))
            })?;
            self.module
                .generated
                .named_wrappers
                .insert(signature.index, index);
            index
        };
        let environment = self.constant(0, ScalarType::Boxed);
        Ok(self.new_closure(ty, environment, entry))
    }

    pub(super) fn lambda(
        &mut self,
        expr: &MirWireExpr,
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let MirWireExprKind::Lambda {
            params,
            body,
            captures,
        } = &expr.kind
        else {
            unreachable!("ラムダの lowering は Lambda ノードを受け取る");
        };
        let id = expr.id;
        let callable = self.callable(id, ty)?;
        if params.len() != callable.params.len() {
            return Err(self.error(id, "ラムダの引数の個数が型と一致しません"));
        }
        let mut names = BTreeSet::new();
        for (param, &ty) in params.iter().zip(&callable.params) {
            let actual = self.parse_type(id, &param.ty)?;
            self.check_type(id, actual, ty)?;
            if !is_binding_name(&param.name) || !names.insert(param.name.as_str()) {
                return Err(self.error(id, "ラムダの引数パターンまたは重複した引数名は未対応です"));
            }
        }
        let mut captured = Vec::with_capacity(captures.len());
        for capture in captures {
            if capture.mutable {
                return Err(self.error(
                    id,
                    format!("可変束縛 {} のキャプチャは未対応です", capture.name),
                ));
            }
            let binding = scope.get(&capture.name).ok_or_else(|| {
                self.error(
                    id,
                    format!("キャプチャする束縛 {} がありません", capture.name),
                )
            })?;
            let ty = self.parse_type(id, &capture.ty)?;
            if matches!(ty, ScalarType::CFunctionPointer(_)) {
                return Err(self.error(
                    id,
                    "クロージャに捕まえた C の関数ポインタには LLVM AOT を指定してください",
                ));
            }
            if matches!(ty, ScalarType::RawPointer(_)) {
                return Err(self.error(id, "raw ポインタのクロージャ捕捉は未対応です"));
            }
            self.check_type(id, binding.ty, ty)?;
            if !names.insert(&capture.name) {
                return Err(self.error(id, "ラムダのキャプチャ名が重複しています"));
            }
            let value = self.load(binding.slot);
            self.retain(value);
            captured.push((capture.name.as_str(), ty, self.box_field(value, ty)));
        }

        let entry = self.closure_entry(params.len(), callable.result, |wrapper| {
            let mut scope = Scope::new();
            for (index, &(name, ty, _)) in captured.iter().enumerate() {
                let boxed = wrapper.value(Self::field_storage_type(ty));
                wrapper.push(Operation::AggregateGet(
                    boxed,
                    AggregateKind::Tuple,
                    0,
                    index,
                ));
                let value = wrapper.unbox_borrowed(boxed, ty);
                wrapper.bind_borrowed(&mut scope, name, ty, value);
            }
            for (index, (param, ty)) in params.iter().zip(callable.params).enumerate() {
                let value = wrapper.closure_argument(index, ty);
                wrapper.bind_borrowed(&mut scope, &param.name, ty, value);
            }
            wrapper.expression(*body, &scope, depth)
        })?;
        let environment = if captured.is_empty() {
            self.constant(0, ScalarType::Boxed)
        } else {
            self.aggregate(
                ScalarType::Boxed,
                AggregateKind::Tuple,
                captured.into_iter().map(|(_, _, value)| value).collect(),
            )
        };
        Ok(self.new_closure(ty, environment, entry))
    }

    fn closure_entry(
        &mut self,
        arity: usize,
        result_type: ScalarType,
        body: impl FnOnce(&mut Self) -> Result<(Value, ScalarType), LowerError>,
    ) -> Result<usize, LowerError> {
        // Use the same environment, argument count, and argument vector ABI as the runtime's `reml_call`.
        let old_function = std::mem::replace(
            &mut self.function,
            Function::new(
                vec![ScalarType::Boxed, ScalarType::Int(INT64), ScalarType::Boxed],
                ScalarType::Boxed,
            ),
        );
        let old_block = std::mem::replace(&mut self.block, 0);
        let old_return_type = std::mem::replace(&mut self.return_type, result_type);
        let old_owners = std::mem::take(&mut self.owners);
        let old_scopes = std::mem::take(&mut self.cleanup_scopes);
        let old_exit_values = std::mem::take(&mut self.exit_values);
        let old_lowering_defer = std::mem::replace(&mut self.lowering_defer, false);
        let old_defer_exit = self.defer_exit.take();
        let ok = self.new_block();
        let invalid = self.new_block();
        let expected = self.constant(arity as i64, ScalarType::Int(INT64));
        let test = self.value(ScalarType::Bool);
        self.push(Operation::Compare(test, Comparison::Eq, 1, expected));
        self.terminate(Terminator::Branch(test, ok, invalid));
        self.block = invalid;
        self.terminate(Terminator::Trap);
        self.block = ok;
        let result = body(self);
        let finished = self.finish_body(self.wire.body, result);
        self.block = old_block;
        self.return_type = old_return_type;
        self.owners = old_owners;
        self.cleanup_scopes = old_scopes;
        self.exit_values = old_exit_values;
        self.lowering_defer = old_lowering_defer;
        self.defer_exit = old_defer_exit;
        let entry = std::mem::replace(&mut self.function, old_function);
        finished?;
        let index = self.module.generated.reserve();
        self.module.generated.define(index, entry);
        Ok(index)
    }

    fn new_closure(&mut self, ty: ScalarType, environment: Value, entry: usize) -> Value {
        let value = self.value(ty);
        self.push(Operation::ClosureNew(value, environment, entry));
        self.release(environment);
        value
    }

    fn closure_argument(&mut self, index: usize, ty: ScalarType) -> Value {
        let boxed = self.value(Self::field_storage_type(ty));
        self.push(Operation::ClosureArgument(boxed, 2, index));
        self.unbox_borrowed(boxed, ty)
    }

    fn bind_borrowed(&mut self, scope: &mut Scope, name: &str, ty: ScalarType, value: Value) {
        let slot = self.slot(ty);
        self.push(Operation::Store(slot, value));
        scope.insert(
            name.into(),
            Binding {
                slot,
                ty,
                mutable: false,
            },
        );
    }

    pub(super) fn call_closure(
        &mut self,
        id: usize,
        callee: usize,
        args: &[usize],
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let (callee, callee_ty) = self.expression(callee, scope, depth)?;
        self.track_temporary(callee);
        let callable = self.callable(id, callee_ty)?;
        self.check_type(id, callable.result, ty)?;
        if callable.params.len() != args.len() {
            return Err(self.error(id, "間接呼び出しの引数の個数が型と一致しません"));
        }
        let mut arguments = Vec::with_capacity(args.len());
        for (&argument, expected) in args.iter().zip(callable.params) {
            let (value, actual) = self.expression(argument, scope, depth)?;
            self.check_type(argument, actual, expected)?;
            let boxed = self.box_field(value, actual);
            arguments.push(self.track_temporary(boxed));
        }
        let boxed = self.value(Self::field_storage_type(ty));
        self.call_operation(Operation::ClosureCall(boxed, callee, arguments.clone()))?;
        for argument in arguments.into_iter().rev() {
            self.release(argument);
        }
        self.release(callee);
        if ty.is_aggregate() {
            Ok(boxed)
        } else {
            let value = self.unbox_borrowed(boxed, ty);
            self.retain(value);
            self.release(boxed);
            Ok(value)
        }
    }

    pub(super) fn unbox_borrowed(&mut self, boxed: Value, ty: ScalarType) -> Value {
        if ty.is_aggregate() {
            boxed
        } else if ty == ScalarType::Unit {
            self.constant(0, ty)
        } else {
            let value = self.value(ty);
            self.push(Operation::Unbox(value, boxed));
            value
        }
    }
}

fn is_binding_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
}
