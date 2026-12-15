//! ラムダとタスクはランタイムの環境付きクロージャ ABI を共有する。
use super::*;
pub(super) fn has_callback(function: &Function) -> bool {
    function.exprs.iter().any(|expr| {
        matches!(
            expr.kind,
            MirWireExprKind::Identifier { .. }
                | MirWireExprKind::Lambda { .. }
                | MirWireExprKind::Call { .. }
        ) && TypeParser::new(&[]).parse(&expr.ty) == Ok(ValueType::Callback)
    })
}
pub(super) struct Entry {
    symbol: String,
    lambda: bool,
    task: bool,
}

#[derive(Default)]
pub(super) struct Closures {
    entries: Vec<Entry>,
    bodies: String,
    indirect: bool,
}

impl Closures {
    pub(super) fn declare(&self, module: &mut String) {
        if self.indirect {
            module.push_str(
                "  llvm.func @reml_call_propagating(!llvm.ptr, i64, !llvm.ptr) -> !llvm.ptr\n",
            );
        }
        if self.entries.is_empty() {
            return;
        }
        if self.entries.iter().any(|e| e.task) {
            module.push_str("  llvm.func @reml_std_concurrency_task_cancel(!llvm.ptr, !llvm.ptr)\n  llvm.func @reml_perform1(!llvm.ptr, !llvm.ptr) -> !llvm.ptr\n  llvm.func @reml_std_concurrency_task_join_task(!llvm.ptr) -> !llvm.ptr\n");
        }
        module.push_str("  llvm.func @reml_closure_new(!llvm.ptr, !llvm.ptr) -> !llvm.ptr\n");
        module.push_str(&self.bodies);
        for (index, entry) in self.entries.iter().enumerate() {
            let (args, types) = match (entry.task, entry.lambda) {
                (true, _) => ("%env", "!llvm.ptr"),
                (false, true) => ("%env, %arg", "!llvm.ptr, i64"),
                (false, false) => ("%arg", "i64"),
            };
            writeln!(module, "  llvm.func internal @reml_mlir_callback{index}(%env: !llvm.ptr, %argc: i64, %args: !llvm.ptr) -> !llvm.ptr {{").unwrap();
            if !entry.task {
                module.push_str("    %boxed_arg = llvm.load %args : !llvm.ptr -> !llvm.ptr\n    %arg = llvm.call @reml_unbox_i64(%boxed_arg) : (!llvm.ptr) -> i64\n");
            }
            let symbol = &entry.symbol;
            writeln!(
                module,
                r#"    %before = llvm.call @reml_panic_generation() : () -> i64
    %value = func.call {symbol}({args}) : ({types}) -> i64
    %after = llvm.call @reml_panic_generation() : () -> i64
    %failed = llvm.icmp "ne" %before, %after : i64
    llvm.cond_br %failed, ^failed, ^ok
  ^failed:
    %null = llvm.mlir.zero : !llvm.ptr
    llvm.return %null : !llvm.ptr
  ^ok:
    %boxed = llvm.call @reml_box_i64(%value) : (i64) -> !llvm.ptr
    llvm.return %boxed : !llvm.ptr
  }}"#
            )
            .unwrap();
        }
    }
}

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn closure(
        &mut self,
        expr: &'a MirWireExpr,
        locals: &Scope<'a>,
        task: bool,
    ) -> Emit<Value> {
        let index = self.runtime.closures.entries.len();
        self.runtime.runtime_values = true;
        self.runtime.panic_checkpoint = true;
        let mut fields = Vec::new();
        match &expr.kind {
            MirWireExprKind::Identifier { ident } if !task => {
                let signature = ident["name"]
                    .as_str()
                    .and_then(|s| self.signatures.get(s))
                    .filter(|s| s.params == [I64] && s.result == I64)
                    .ok_or_else(|| self.error(expr, "関数値は (i64) -> i64 に限ります"))?;
                self.runtime.closures.entries.push(Entry {
                    symbol: signature.symbol.clone(),
                    lambda: false,
                    task,
                });
            }
            MirWireExprKind::Lambda {
                body,
                params,
                captures,
            } => {
                if params.len() != usize::from(!task)
                    || params
                        .iter()
                        .any(|p| TypeParser::new(self.sum_types).parse(&p.ty) != Ok(I64))
                {
                    return Err(self.error(expr, "ラムダの引数型が一致しません"));
                }
                for capture in captures {
                    let ty = TypeParser::new(self.sum_types)
                        .parse_owned(&capture.ty)
                        .map_err(|e| self.error(expr, e))?;
                    let binding = locals
                        .get(capture.name.as_str())
                        .ok_or_else(|| self.error(expr, "捕捉元がありません"))?;
                    if capture.mutable
                        || matches!(binding, Binding::Slot { mutable: true, .. })
                        || !(ty == I64 || (!task && ty == ValueType::Text))
                    {
                        return Err(
                            self.error(expr, "捕捉は不変の i64 と同期ラムダの文字列に限ります")
                        );
                    }
                    let value = self.read_binding(binding);
                    if ty != value.ty {
                        return Err(self.error(expr, "捕捉型が一致しません"));
                    }
                    fields.push(value);
                }
                let symbol = format!("@reml_mlir_lambda{index}");
                self.runtime.closures.entries.push(Entry {
                    symbol: symbol.clone(),
                    lambda: true,
                    task,
                });
                let mut output = String::new();
                let mut nested = FunctionEmitter::new(
                    self.function,
                    self.signatures,
                    self.sum_types,
                    self.globals,
                    self.runtime,
                    self.deferred,
                )
                .map_err(Exit::Diagnostic)?;
                nested.active.clone_from(&self.active);
                nested.active.insert(expr.id);
                nested.result_type = Some(I64);
                nested.result_return_positions.clear();
                nested.in_unsafe = self.in_unsafe;
                nested.next_value = 0;
                let mut scope = Scope::new();
                let mut arguments = vec!["%env: !llvm.ptr".to_owned()];
                if let Some(param) = params.first() {
                    let value = nested.fresh(I64);
                    arguments.push(format!("{value}: i64"));
                    scope.insert(param.name.as_str(), Binding::Ssa(value));
                }
                for (i, (capture, field)) in captures.iter().zip(&fields).enumerate() {
                    let value = nested.tuple_item("%env", i as i64, &field.ty);
                    if scope
                        .insert(capture.name.as_str(), Binding::Ssa(value))
                        .is_some()
                    {
                        return Err(nested.error(expr, "ラムダの束縛が重複しています"));
                    }
                }
                match nested.value(*body, &scope) {
                    Ok(result) if result.ty == I64 => nested.emit_return_value(&result),
                    Ok(_) => return Err(nested.error(expr, "ラムダの戻り値は i64 に限ります")),
                    Err(Exit::Terminated) => {}
                    Err(e) => return Err(e),
                }
                nested.write_function(&mut output, &symbol, &arguments, Some(&I64));
                self.runtime.closures.bodies.push_str(&output);
            }
            _ => return Err(self.error(expr, "未対応の関数値です")),
        }
        let env = if fields.is_empty() {
            let null = self.fresh(ValueType::Unit);
            self.line(format_args!("{null} = llvm.mlir.zero : !llvm.ptr"));
            null
        } else {
            let tuple = self.make_tuple(
                &fields,
                ValueType::Tuple(fields.iter().map(|f| f.ty.clone()).collect()),
            );
            self.track_managed(tuple)
        };
        let address = self.fresh(ValueType::Unit);
        let closure = self.fresh(ValueType::Callback);
        self.line(format_args!(
            "{address} = llvm.mlir.addressof @reml_mlir_callback{index} : !llvm.ptr"
        ));
        self.line(format_args!("{closure} = llvm.call @reml_closure_new({env}, {address}) : (!llvm.ptr, !llvm.ptr) -> !llvm.ptr"));
        // タスク用の一時参照は spawn 完了直後に呼び出し側で解放する。
        Ok(if task {
            closure
        } else {
            self.track_managed(closure)
        })
    }

    pub(super) fn indirect_call(
        &mut self,
        expr: &MirWireExpr,
        callee: usize,
        args: &[usize],
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let [id] = args else {
            return Err(self.error(expr, "間接呼び出しには引数が一つ必要です"));
        };
        let function = self.value(callee, locals)?;
        let arg = self.value(*id, locals)?;
        if function.ty != ValueType::Callback || arg.ty != I64 {
            return Err(self.error(expr, "間接呼び出しの署名が一致しません"));
        }
        self.runtime.closures.indirect = true;
        let (boxed, _) = self.box_runtime_value(&arg);
        let argv = self.fresh(ValueType::Unit);
        self.slots.push(argv.clone());
        self.line(format_args!(
            "llvm.store {boxed}, {argv} : !llvm.ptr, !llvm.ptr"
        ));
        let one = self.integer_constant(1, I64);
        let raw = self.checked_runtime_call(|emitter|{
            let raw = emitter.fresh(I64);
            emitter.line(format_args!("{raw} = llvm.call @reml_call_propagating({function}, {one}, {argv}) : (!llvm.ptr, i64, !llvm.ptr) -> !llvm.ptr"));
            emitter.line(format_args!("llvm.call @dec_ref({boxed}) : (!llvm.ptr) -> ()"));
            raw
        });
        let result = self.unbox_runtime_value(raw.clone());
        self.line(format_args!(
            "llvm.call @dec_ref({raw}) : (!llvm.ptr) -> ()"
        ));
        Ok(result)
    }
}
