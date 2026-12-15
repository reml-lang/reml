//! ネイティブランタイムのタプルを構築し、要素を型付きの値として取り出す。

use super::*;
use reml_mir::MirPattern;

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn make_tuple(&mut self, items: &[Value], ty: ValueType) -> Value {
        self.runtime.tuple_construction = true;
        self.boxed_aggregate(items, ty, "reml_tuple_from")
    }

    pub(super) fn tuple_literal(
        &mut self,
        expr: &MirWireExpr,
        ty: &ValueType,
        elements: &[usize],
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let ValueType::Tuple(types) = ty else {
            return Err(self.error(expr, "タプルの型が必要です"));
        };
        if elements.len() != types.len() {
            return Err(self.error(expr, "タプルの要素数が型と一致しません"));
        }
        let mut items = Vec::with_capacity(elements.len());
        for (&element, ty) in elements.iter().zip(types) {
            items.push(self.constructor_payload(expr, element, ty, locals)?);
        }
        let tuple = self.make_tuple(&items, ty.clone());
        Ok(self.track_managed(tuple))
    }

    pub(super) fn tuple_element(
        &mut self,
        expr: &MirWireExpr,
        value: &Value,
        index: usize,
    ) -> Emit<Value> {
        match &value.ty {
            ValueType::Tuple(types) => {
                let ty = types
                    .get(index)
                    .ok_or_else(|| self.error(expr, "タプルの要素番号が範囲外です"))?;
                Ok(self.tuple_item(&value.to_string(), index as i64, ty))
            }
            ValueType::Range(endpoint) => {
                if index > 1 {
                    return Err(self.error(expr, "整数範囲の端点は 0 または 1 を指定してください"));
                }
                let result = self.fresh(ValueType::Int(*endpoint));
                self.line(format_args!(
                    "{result} = llvm.extractvalue {value}[{index}] : {}",
                    value.ty
                ));
                Ok(result)
            }
            _ => Err(self.error(expr, "要素の取り出しにはタプルまたは整数範囲が必要です")),
        }
    }

    pub(super) fn tuple_pattern(
        &mut self,
        expr: &MirWireExpr,
        elements: &'a [MirPattern],
        value: &Value,
        miss: BlockLabel,
        bindings: &mut Scope<'a>,
    ) -> Emit<bool> {
        let ValueType::Tuple(types) = &value.ty else {
            return Err(self.error(expr, "タプルパターンにはタプルが必要です"));
        };
        if elements.len() != types.len() {
            return Err(self.error(expr, "タプルパターンの要素数が型と一致しません"));
        }
        let tuple = value.to_string();
        let mut can_fail = false;
        for (index, (pattern, ty)) in elements.iter().zip(types).enumerate() {
            if matches!(
                pattern.kind,
                MirPatternKind::Tagged(MirTaggedPatternKind::Wildcard)
            ) {
                continue;
            }
            let item = self.tuple_item(&tuple, index as i64, ty);
            can_fail |= self.bind_pattern(expr, pattern, &item, miss, bindings)?;
        }
        Ok(can_fail)
    }
}
