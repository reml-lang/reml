//! Iter の for が生成したカーソル操作と分岐をランタイム ABI に変換する。

use super::*;
use reml_mir::{ITER_FOR_NEXT_SYMBOL, ITER_FOR_OPEN_SYMBOL};

const EMPTY: StdApiId = StdApiId::from_canonical_path("std.collections.iter.empty");
const ONCE: StdApiId = StdApiId::from_canonical_path("std.collections.iter.once");
const TO_ITER: StdApiId = StdApiId::from_canonical_path("std.collections.list.to_iter");

pub(super) enum Source {
    Empty,
    Once,
    List,
}

impl Source {
    pub(super) fn from_id(id: Option<StdApiId>) -> Option<Self> {
        match id {
            Some(EMPTY) => Some(Self::Empty),
            Some(ONCE) => Some(Self::Once),
            Some(TO_ITER) => Some(Self::List),
            _ => None,
        }
    }
}

pub(super) fn declare_runtime(module: &mut String) {
    module.push_str("  llvm.func @reml_std_collections_iter_empty() -> !llvm.ptr\n");
    for symbol in [
        ITER_FOR_OPEN_SYMBOL,
        ITER_FOR_NEXT_SYMBOL,
        "reml_std_collections_iter_once",
        "reml_std_collections_list_to_iter",
    ] {
        writeln!(module, "  llvm.func @{symbol}(!llvm.ptr) -> !llvm.ptr").unwrap();
    }
}

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn iter_source(
        &mut self,
        expr: &'a MirWireExpr,
        ty: &ValueType,
        source: Source,
        callee: &'a MirWireExpr,
        args: &[usize],
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        self.check_expression_contract(callee)?;
        if expr.std_api_id != callee.std_api_id
            || !matches!(callee.kind, MirWireExprKind::Identifier { .. })
        {
            return Err(self.error(expr, "Iter の生成関数の呼び出し先が一致しません"));
        }
        let ValueType::Iter(element) = ty else {
            return Err(self.error(expr, "Iter の生成関数には Iter の戻り値が必要です"));
        };
        self.runtime.iter = true;
        let result = self.fresh(ty.clone());
        match (source, args) {
            (Source::Empty, []) => self.line(format_args!(
                "{result} = llvm.call @reml_std_collections_iter_empty() : () -> !llvm.ptr"
            )),
            (Source::Once, [item]) => {
                let item = self.value(*item, locals)?;
                if item.ty != **element {
                    return Err(self.error(expr, "Iter.once の要素型が一致しません"));
                }
                let (boxed, owns_box) = self.box_runtime_value(&item);
                self.line(format_args!(
                    "{result} = llvm.call @reml_std_collections_iter_once({boxed}) : (!llvm.ptr) -> !llvm.ptr"
                ));
                if owns_box {
                    self.line(format_args!(
                        "llvm.call @dec_ref({boxed}) : (!llvm.ptr) -> ()"
                    ));
                }
            }
            (Source::List, [list]) => {
                let list = self.value(*list, locals)?;
                if !matches!(&list.ty, ValueType::List(item) if item == element) {
                    return Err(self.error(expr, "List.to_iter の要素型が一致しません"));
                }
                self.line(format_args!(
                    "{result} = llvm.call @reml_std_collections_list_to_iter({list}) : (!llvm.ptr) -> !llvm.ptr"
                ));
            }
            _ => return Err(self.error(expr, "Iter の生成関数の引数が一致しません")),
        }
        Ok(self.track_managed(result))
    }

    pub(super) fn iter_open(
        &mut self,
        expr: &'a MirWireExpr,
        source: usize,
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let source = self.value(source, locals)?;
        if !matches!(source.ty, ValueType::Iter(_)) {
            return Err(self.error(expr, "カーソルを開くには Iter が必要です"));
        }
        let result = self.fresh(source.ty.clone());
        self.call_iter_cursor(ITER_FOR_OPEN_SYMBOL, &result, &source);
        Ok(self.track_managed(result))
    }

    pub(super) fn iter_next(
        &mut self,
        expr: &MirWireExpr,
        cursor: usize,
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let result = self.in_scope(|emitter| {
            let cursor = emitter.value(cursor, locals)?;
            let ValueType::Iter(element) = &cursor.ty else {
                return Err(emitter.error(expr, "次の要素を読むには Iter のカーソルが必要です"));
            };
            let result = emitter.fresh(ValueType::Option(element.clone()));
            emitter.call_iter_cursor(ITER_FOR_NEXT_SYMBOL, &result, &cursor);
            Ok(result)
        })?;
        Ok(self.track_managed(result))
    }

    fn call_iter_cursor(&mut self, symbol: &str, result: &impl fmt::Display, cursor: &Value) {
        self.runtime.iter = true;
        self.checked_runtime_call(|emitter| {
            emitter.line(format_args!(
                "{result} = llvm.call @{symbol}({cursor}) : (!llvm.ptr) -> !llvm.ptr"
            ));
        });
    }
}
