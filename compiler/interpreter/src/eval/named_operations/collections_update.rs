//! 更新関数を一度だけ呼ぶ `Map.update` と `Table.update`。

use super::super::*;
use reml_contracts::stdlib::v3::{MAP_UPDATE, TABLE_INSERT, TABLE_REMOVE, TABLE_UPDATE};

impl Machine<'_> {
    pub(in crate::eval) fn call_collection_update(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: &[MirValue],
    ) -> Option<Evaluation> {
        match (name, args) {
            (MAP_UPDATE, [MirValue::Map(entries), key, transform]) => {
                let current = entries
                    .iter()
                    .find(|(stored, _)| mir_collection_value_eq(stored, key))
                    .map(|(_, value)| value.clone());
                let (entries, key, expression) = (entries.clone(), key.clone(), expr.clone());
                let next = self.invoke_callable(
                    function,
                    expr,
                    transform.clone(),
                    vec![mir_option(current)],
                );
                Some(self.after_value(next.map(Flow::Continue), move |machine, next| {
                    let map = MirValue::Map(entries);
                    let (operation, args) = match adt_payload(&next, "Some").flatten() {
                        Some(value) => ("std.collections.map.insert", vec![map, key, value]),
                        None => ("std.collections.map.remove", vec![map, key]),
                    };
                    let result =
                        machine.call_named_operation(function, &expression, operation, args)?;
                    Ok(Flow::Continue(match result {
                        MirValue::Tuple(mut fields) if fields.len() == 2 => fields.remove(1),
                        map => map,
                    }))
                }))
            }
            (TABLE_UPDATE, [MirValue::Table(table), key, transform]) => {
                // 値だけを取り出し、項目の位置は更新関数が終わるまで残す。
                // 書き込みの借用は、下の継続が `table` とともに保つ。
                let current = match table.write(|entries| {
                    entries
                        .iter_mut()
                        .find(|(stored, _)| mir_collection_value_eq(stored, key))
                        .map(|(_, value)| std::mem::replace(value, MirValue::Unit))
                }) {
                    Ok(current) => current,
                    Err(error) => {
                        return Some(Err(self.storage_borrow_diagnostic(function, expr.id, error)))
                    }
                };
                let (table, key, expression) = (table.clone(), key.clone(), expr.clone());
                let next = self.invoke_callable(
                    function,
                    expr,
                    transform.clone(),
                    vec![mir_option(current)],
                );
                Some(self.after_evaluation(next.map(Flow::Continue), move |machine, next| {
                    let table = MirValue::Table(table);
                    if let Ok(Flow::Continue(value)) = &next {
                        if let Some(value) = adt_payload(value, "Some").flatten() {
                            let args = vec![table, key, value];
                            return machine
                                .call_named_operation(function, &expression, TABLE_INSERT, args)
                                .map(Flow::Continue);
                        }
                    }
                    let args = vec![table, key];
                    machine.call_named_operation(function, &expression, TABLE_REMOVE, args)?;
                    next.map(|flow| match flow {
                        Flow::Continue(_) => Flow::Continue(MirValue::Unit),
                        flow => flow,
                    })
                }))
            }
            _ => None,
        }
    }

    /// 両方にあるキーだけ、`base` と `delta` の値を結合関数へ渡す。
    pub(in crate::eval) fn merge_maps(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let [MirValue::Map(base), MirValue::Map(delta), resolve] = args.as_slice() else {
            return Err(self.expr_error(
                function,
                expr.id,
                "execution.mir.type_contract_missing",
                "std.collections.map.merge argument mismatch",
            ));
        };
        let mut merged = base.clone();
        for (key, value) in delta {
            let current = merged
                .iter()
                .position(|(stored, _)| mir_collection_value_eq(stored, key));
            if let Some(index) = current {
                let args = vec![merged[index].1.clone(), value.clone()];
                merged[index].1 = self.invoke_callable(function, expr, resolve.clone(), args)?;
            } else {
                merged.push((key.clone(), value.clone()));
            }
        }
        merged.sort_by(|(left, _), (right, _)| mir_collection_value_cmp(left, right));
        self.allocate(MirValue::Map(merged))
    }
}
