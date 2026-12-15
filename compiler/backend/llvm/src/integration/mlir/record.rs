//! 構造的レコードをフィールド名順のランタイム値として構築・分解する。

use super::*;
use reml_mir::{MirPatternRecordField, MirRecordField};

pub(super) const RUNTIME_DECLARATIONS: &str = concat!(
    "  llvm.func @reml_record_from(i64, !llvm.ptr) -> !llvm.ptr\n",
    "  llvm.func @reml_record_get(!llvm.ptr, i64) -> !llvm.ptr\n",
    "  llvm.func @reml_source_metadata_register_record(!llvm.ptr, !llvm.ptr, i64)\n",
);

fn field_layout<'a>(
    layout: &'a [(String, ValueType)],
    name: &str,
) -> Option<(usize, &'a ValueType)> {
    let index = layout
        .binary_search_by(|(field, _)| field.as_str().cmp(name))
        .ok()?;
    Some((index, &layout[index].1))
}

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn record_literal(
        &mut self,
        expr: &MirWireExpr,
        ty: &ValueType,
        fields: &[MirRecordField],
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let ValueType::Record(layout) = ty else {
            return Err(self.error(expr, "構造的レコードの型が必要です"));
        };
        // 式は記述順に評価し、得られた値はフィールド名順に格納する。
        let mut values = vec![None; layout.len()];
        for field in fields {
            let (index, field_ty) = field_layout(layout, &field.name).ok_or_else(|| {
                self.error(
                    expr,
                    format!("レコードにフィールド {} がありません", field.name),
                )
            })?;
            if values[index].is_some() {
                return Err(self.error(
                    expr,
                    format!("レコードのフィールド {} が重複しています", field.name),
                ));
            }
            values[index] = Some(self.constructor_payload(expr, field.value, field_ty, locals)?);
        }
        let values = values
            .into_iter()
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| self.error(expr, "レコードに必要なフィールドがありません"))?;
        self.runtime.record = true;
        let result = self.boxed_aggregate(&values, ty.clone(), "reml_record_from");
        let schema = layout
            .iter()
            .map(|(field, _)| field.as_str())
            .collect::<Vec<_>>()
            .join("\u{1f}");
        let address = self.string_address(&schema);
        let length = self.integer_constant(schema.len(), I64);
        self.line(format_args!(
            "llvm.call @reml_source_metadata_register_record({result}, {address}, {length}) : (!llvm.ptr, !llvm.ptr, i64) -> ()"
        ));
        Ok(self.track_managed(result))
    }

    pub(super) fn record_field(
        &mut self,
        expr: &MirWireExpr,
        record: &Value,
        name: &str,
    ) -> Emit<Value> {
        let (index, ty) = match (&record.ty, name) {
            // join_task から受け取ったネイティブ AsyncError の先頭2フィールド。
            (ValueType::AsyncError, "kind") => (0, &ValueType::AsyncErrorKind),
            (ValueType::AsyncError, "message") => (1, &ValueType::Text),
            (ValueType::Record(layout), _) => field_layout(layout, name).ok_or_else(|| {
                self.error(expr, format!("レコードにフィールド {name} がありません"))
            })?,
            _ => return Err(self.error(expr, "未対応のフィールド参照です")),
        };
        self.runtime.record = true;
        let index = self.integer_constant(index, I64);
        let boxed = self.fresh(ty.clone());
        self.line(format_args!(
            "{boxed} = llvm.call @reml_record_get({record}, {index}) : (!llvm.ptr, i64) -> !llvm.ptr"
        ));
        Ok(self.unbox_runtime_value(boxed))
    }

    pub(super) fn record_pattern(
        &mut self,
        expr: &MirWireExpr,
        fields: &'a [MirPatternRecordField],
        record: &Value,
        miss: BlockLabel,
        bindings: &mut Scope<'a>,
    ) -> Emit<bool> {
        if !matches!(record.ty, ValueType::Record(_)) {
            return Err(self.error(expr, "レコードパターンには構造的レコードが必要です"));
        }
        let mut can_fail = false;
        for field in fields {
            if field.value.as_ref().is_some_and(|pattern| {
                matches!(
                    pattern.kind,
                    MirPatternKind::Tagged(MirTaggedPatternKind::Wildcard)
                )
            }) {
                continue;
            }
            let value = self.record_field(expr, record, &field.key)?;
            if let Some(pattern) = &field.value {
                can_fail |= self.bind_pattern(expr, pattern, &value, miss, bindings)?;
            } else {
                bindings.insert(field.key.as_str(), Binding::Ssa(value));
            }
        }
        Ok(can_fail)
    }
}
