//! 文字列は所有参照で渡し、ランタイムの処理中だけ UTF-8 データとバイト長を借りる。
use super::*;

pub(super) fn declare(module: &mut String) {
    writeln!(
        module,
        "  llvm.func @reml_box_string({STRING_ABI}) -> !llvm.ptr
  llvm.func @reml_unbox_string(!llvm.ptr) -> {STRING_ABI}
  llvm.func @reml_str_concat({STRING_ABI}, {STRING_ABI}) -> {STRING_ABI}
  llvm.func @reml_std_text_unicode_eq_bytes({STRING_ABI}, {STRING_ABI}) -> i1"
    )
    .unwrap();
}

impl FunctionEmitter<'_, '_> {
    pub(super) fn box_text_literal(&mut self, text: &str) -> Value {
        let address = self.string_address(text);
        let length = self.integer_constant(text.len(), I64);
        let n = self.new_value_index();
        self.line(format_args!("%undef_{n} = llvm.mlir.undef : {STRING_ABI}"));
        self.line(format_args!(
            "%data_{n} = llvm.insertvalue {address}, %undef_{n}[0] : {STRING_ABI}"
        ));
        self.line(format_args!(
            "%str_{n} = llvm.insertvalue {length}, %data_{n}[1] : {STRING_ABI}"
        ));
        self.box_text(n)
    }

    fn box_text(&mut self, n: usize) -> Value {
        self.runtime.text = true;
        let result = self.fresh(ValueType::Text);
        self.line(format_args!(
            "{result} = llvm.call @reml_box_string(%str_{n}) : ({STRING_ABI}) -> !llvm.ptr"
        ));
        self.track_managed(result)
    }

    pub(super) fn text_binary(
        &mut self,
        expr: &MirWireExpr,
        op: &str,
        left: &Value,
        right: &Value,
    ) -> Emit<Value> {
        self.runtime.text = true;
        let n = self.new_value_index();
        self.line(format_args!(
            "%lhs_{n} = llvm.call @reml_unbox_string({left}) : (!llvm.ptr) -> {STRING_ABI}"
        ));
        self.line(format_args!(
            "%rhs_{n} = llvm.call @reml_unbox_string({right}) : (!llvm.ptr) -> {STRING_ABI}"
        ));
        match op {
            "+" => {
                // 片側が空で記憶域を共有する場合も、連結結果の所有権を箱へ一度だけ渡す。
                self.line(format_args!("%str_{n} = llvm.call @reml_str_concat(%lhs_{n}, %rhs_{n}) : ({STRING_ABI}, {STRING_ABI}) -> {STRING_ABI}"));
                Ok(self.box_text(n))
            }
            "==" | "!=" => {
                let equal = self.fresh(ValueType::Bool);
                self.line(format_args!("{equal} = llvm.call @reml_std_text_unicode_eq_bytes(%lhs_{n}, %rhs_{n}) : ({STRING_ABI}, {STRING_ABI}) -> i1"));
                if op == "==" {
                    Ok(equal)
                } else {
                    Ok(self.integer_equal_constant(&equal, 0))
                }
            }
            _ => Err(self.error(expr, "未対応の文字列演算です")),
        }
    }
}
