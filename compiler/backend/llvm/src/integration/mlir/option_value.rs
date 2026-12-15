//! 組み込みの Option を既存ランタイムの値表現で扱う。

use super::*;

pub(super) const RUNTIME_DECLARATIONS: &str = concat!(
    "  llvm.func @reml_option_some(!llvm.ptr) -> !llvm.ptr\n",
    "  llvm.func @reml_option_payload(!llvm.ptr) -> !llvm.ptr\n",
);

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn option_none(&mut self, ty: ValueType) -> Value {
        let result = self.fresh(ty);
        self.line(format_args!("{result} = llvm.mlir.zero : !llvm.ptr"));
        result
    }

    pub(super) fn option_some(
        &mut self,
        expr: &MirWireExpr,
        ty: &ValueType,
        args: &[usize],
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let (ValueType::Option(element), [item]) = (ty, args) else {
            return Err(self.error(expr, "Some には要素が一つ必要です"));
        };
        let item = self.constructor_payload(expr, *item, element, locals)?;
        self.runtime.option = true;
        let (boxed, owns_box) = self.box_runtime_value(&item);
        // Some はペイロードの所有権を受け取る。管理値は現在の所有参照とは別に渡す。
        if !owns_box {
            self.retain_managed(&item);
        }
        let result = self.fresh(ty.clone());
        self.line(format_args!(
            "{result} = llvm.call @reml_option_some({boxed}) : (!llvm.ptr) -> !llvm.ptr"
        ));
        Ok(self.track_managed(result))
    }

    pub(super) fn option_payload(&mut self, option: &Value, element: &ValueType) -> Value {
        self.runtime.option = true;
        let payload = self.fresh(element.clone());
        self.line(format_args!(
            "{payload} = llvm.call @reml_option_payload({option}) : (!llvm.ptr) -> !llvm.ptr"
        ));
        self.unbox_runtime_value(payload)
    }

    pub(super) fn option_is_some(&mut self, option: &Value) -> Value {
        let none = self.option_none(option.ty.clone());
        let result = self.fresh(ValueType::Bool);
        self.line(format_args!(
            "{result} = llvm.icmp \"ne\" {option}, {none} : !llvm.ptr"
        ));
        result
    }
}
