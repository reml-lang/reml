//! 固定幅整数の借用スライスを、長さと元の配列へのアドレスで表す。

use super::*;
use reml_analysis_model::fixed_integer_semantics::FixedIntegerArrayType;

pub(super) const SLICE_ABI: &str = "!llvm.struct<(i64, ptr)>";

pub(super) fn can_reborrow(source: &ValueType, target: &ValueType) -> bool {
    matches!(
        (source, target),
        (
            ValueType::Slice { element: source, mutable: true },
            ValueType::Slice { element: target, mutable: false },
        ) if source == target
    )
}

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn slice_argument(
        &mut self,
        id: usize,
        expected: &ValueType,
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let expr = self.expression(id)?;
        let Some((shape, writable)) = FixedIntegerArrayType::borrow_from_type_token(&expr.ty)
        else {
            let mut slice = self.value(id, locals)?;
            if can_reborrow(&slice.ty, expected) {
                slice.ty = expected.clone();
            }
            return Ok(slice);
        };
        self.check_expression_contract(expr)?;
        let ValueType::Slice { element, mutable } = expected else {
            unreachable!("借用スライスの引数型が必要です");
        };
        if *element != shape.element || (*mutable && !writable) {
            return Err(self.error(expr, "借用スライスと配列の型が一致しません"));
        }
        let length = i64::try_from(shape.length)
            .map_err(|_| self.error(expr, "借用する配列の長さが i64 の範囲外です"))?;
        let array_ty = ValueType::Array {
            element: Box::new(ValueType::Int(shape.element)),
            length,
        };
        let address = match Self::local_binding(expr, locals) {
            Some(Binding::Slot {
                address,
                mutable: local_mutable,
            }) if address.ty == array_ty && (!mutable || *local_mutable) => address.clone(),
            Some(Binding::Ssa(value)) if !mutable && value.ty == array_ty => {
                self.store_in_slot(value)
            }
            None if !mutable => {
                let MirWireExprKind::Array { elements } = &expr.kind else {
                    return Err(
                        self.error(expr, "スライスには局所配列か配列リテラルの借用が必要です")
                    );
                };
                let value = self.array_literal(expr, &array_ty, elements, locals)?;
                self.store_in_slot(&value)
            }
            _ => return Err(self.error(expr, "スライスとして借用できる局所配列が必要です")),
        };
        let length = self.integer_constant(length, I64);
        let empty = self.fresh(expected.clone());
        let with_length = self.fresh(expected.clone());
        let slice = self.fresh(expected.clone());
        self.line(format_args!("{empty} = llvm.mlir.undef : {SLICE_ABI}"));
        self.line(format_args!(
            "{with_length} = llvm.insertvalue {length}, {empty}[0] : {SLICE_ABI}"
        ));
        self.line(format_args!(
            "{slice} = llvm.insertvalue {address}, {with_length}[1] : {SLICE_ABI}"
        ));
        Ok(slice)
    }

    pub(super) fn slice_length(&mut self, slice: &Value) -> Value {
        let length = self.fresh(I64);
        self.line(format_args!(
            "{length} = llvm.extractvalue {slice}[0] : {SLICE_ABI}"
        ));
        length
    }

    pub(super) fn slice_data(&mut self, slice: &Value) -> String {
        let address = format!("%slice_data_{}", self.new_value_index());
        self.line(format_args!(
            "{address} = llvm.extractvalue {slice}[1] : {SLICE_ABI}"
        ));
        address
    }

    // 左辺の添字を確定した直後に、同じ束縛の読み取りが必ず実行される形だけ扱う。
    // 関数呼び出し、ブロック、条件分岐をまたいで証明を持ち越さない。
    fn starts_with_same_read(
        &self,
        target: usize,
        index: usize,
        mut rhs: usize,
        locals: &Scope<'a>,
    ) -> Emit<bool> {
        let same_local = |a, b| -> Emit<bool> {
            let a = Self::local_binding(self.expression(a)?, locals);
            let b = Self::local_binding(self.expression(b)?, locals);
            Ok(matches!((a, b), (Some(x), Some(y)) if std::ptr::eq(x, y)))
        };
        // 不正な循環 MIR でも無限にたどらない。
        for _ in 0..self.expressions.len() {
            match &self.expression(rhs)?.kind {
                MirWireExprKind::Binary { operator, left, .. }
                    if matches!(operator.as_str(), "+" | "-" | "*" | "/" | "%") =>
                {
                    rhs = *left
                }
                MirWireExprKind::Index {
                    target: read,
                    index: position,
                } => {
                    return Ok(same_local(target, *read)? && same_local(index, *position)?);
                }
                _ => return Ok(false),
            }
        }
        Ok(false)
    }

    pub(super) fn write_slice(
        &mut self,
        target: usize,
        index: usize,
        value: usize,
        locals: &Scope<'a>,
    ) -> Emit<()> {
        let slice = self.value(target, locals)?;
        let ValueType::Slice {
            element,
            mutable: true,
        } = slice.ty
        else {
            return Err(self.error(
                self.expression(target)?,
                "添字代入には可変の整数スライスが必要です",
            ));
        };
        let address = self.slice_data(&slice);
        let reuse = self.runtime.options.reuse_slice_check
            && self.starts_with_same_read(target, index, value, locals)?;
        let length = (!reuse).then(|| self.slice_length(&slice));
        let index = self.value(index, locals)?;
        let value = self.value(value, locals)?;
        if index.ty != I64 || value.ty != ValueType::Int(element) {
            return Err(self.error(
                self.expression(target)?,
                "スライスの添字型または要素型が一致しません",
            ));
        }
        if let Some(length) = length {
            self.check_array_bounds(&index, &length);
        }
        let destination = format!("%slice_element_{}", self.new_value_index());
        self.line(format_args!(
            "{destination} = llvm.getelementptr {address}[{index}] : (!llvm.ptr, i64) -> !llvm.ptr, {}",
            value.ty
        ));
        self.line(format_args!(
            "llvm.store {value}, {destination} : {}, !llvm.ptr",
            value.ty
        ));
        Ok(())
    }
}
