//! 配列と List のパターンを位置ごとの照合と残り部分の束縛に変換する。

use super::*;
use reml_mir::{MirPattern, MirSlicePattern};

pub(super) const RUNTIME_DECLARATIONS: &str = concat!(
    "  llvm.func @reml_array_from(i64, !llvm.ptr) -> !llvm.ptr\n",
    "  llvm.func @reml_array_length(!llvm.ptr) -> i64\n",
    "  llvm.func @reml_array_get(!llvm.ptr, i64) -> !llvm.ptr\n",
    "  llvm.func @reml_array_slice(!llvm.ptr, i64, i64) -> !llvm.ptr\n",
);

struct SequenceRuntime {
    length: &'static str,
    item: &'static str,
    slice: &'static str,
}

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn slice_pattern(
        &mut self,
        expr: &MirWireExpr,
        pattern: &'a MirSlicePattern,
        sequence: &Value,
        miss: BlockLabel,
        bindings: &mut Scope<'a>,
    ) -> Emit<bool> {
        let prefix = pattern.head.len() as i64;
        let suffix = pattern.tail.len() as i64;
        let required = prefix + suffix;
        let rest_name = pattern
            .rest
            .as_ref()
            .and_then(|rest| rest.binding.as_deref());
        let (rest, can_fail) = match &sequence.ty {
            ValueType::Array { element, length } => {
                let mut can_fail =
                    *length < required || pattern.rest.is_none() && *length != required;
                if can_fail {
                    let impossible = self.integer_constant(0, ValueType::Bool);
                    self.branch_on_pattern(&impossible, true, miss);
                }
                for (position, item) in positions(pattern) {
                    let index = if position < 0 {
                        *length + position
                    } else {
                        position
                    };
                    let value = self.fixed_array_item(sequence, index, element, *length);
                    can_fail |= self.bind_pattern(expr, item, &value, miss, bindings)?;
                }
                let rest = rest_name.map(|_| {
                    self.runtime.array_slice = true;
                    let items = (prefix..*length - suffix)
                        .map(|index| self.fixed_array_item(sequence, index, element, *length))
                        .collect::<Vec<_>>();
                    self.boxed_aggregate(
                        &items,
                        ValueType::OwnedSlice(element.clone()),
                        "reml_array_from",
                    )
                });
                (rest, can_fail)
            }
            ValueType::OwnedSlice(element) | ValueType::List(element) => {
                let length = self.sequence_length(sequence);
                let required = self.integer_constant(required, I64);
                let valid = self.fresh(ValueType::Bool);
                let predicate = if pattern.rest.is_some() { "uge" } else { "eq" };
                self.line(format_args!(
                    "{valid} = arith.cmpi {predicate}, {length}, {required} : i64"
                ));
                self.branch_on_pattern(&valid, true, miss);
                for (position, item) in positions(pattern) {
                    let index = if position < 0 {
                        let offset = self.integer_constant(-position, I64);
                        let index = self.fresh(I64);
                        self.line(format_args!(
                            "{index} = arith.subi {length}, {offset} : i64"
                        ));
                        index
                    } else {
                        self.integer_constant(position, I64)
                    };
                    let value = self.sequence_item(sequence, &index, element);
                    self.bind_pattern(expr, item, &value, miss, bindings)?;
                }
                let rest = rest_name.map(|_| {
                    let front = self.integer_constant(prefix, I64);
                    let back = self.integer_constant(suffix, I64);
                    let rest = self.fresh(sequence.ty.clone());
                    let slice = self.sequence_runtime(&sequence.ty).slice;
                    self.line(format_args!(
                        "{rest} = llvm.call @{slice}({sequence}, {front}, {back}) : (!llvm.ptr, i64, i64) -> !llvm.ptr"
                    ));
                    rest
                });
                (rest, true)
            }
            _ => {
                return Err(self.error(
                    expr,
                    "このパターンには固定長配列、その残り部分、List のいずれかが必要です",
                ))
            }
        };
        if let Some((name, rest)) = rest_name.zip(rest) {
            bindings.insert(name, Binding::Ssa(self.track_managed(rest)));
        }
        Ok(can_fail)
    }

    fn fixed_array_item(
        &mut self,
        array: &Value,
        position: i64,
        element: &ValueType,
        length: i64,
    ) -> Value {
        let item = self.fresh(element.clone());
        if (0..length).contains(&position) {
            self.line(format_args!(
                "{item} = llvm.extractvalue {array}[{position}] : {}",
                array.ty
            ));
        } else {
            // 長さで不一致になるアームの到達不能な経路では、範囲外の読み取りを生成しない。
            self.line(format_args!("{item} = llvm.mlir.undef : {element}"));
        }
        item
    }

    fn sequence_runtime(&mut self, ty: &ValueType) -> SequenceRuntime {
        match ty {
            ValueType::OwnedSlice(_) => {
                self.runtime.array_slice = true;
                SequenceRuntime {
                    length: "reml_array_length",
                    item: "reml_array_get",
                    slice: "reml_array_slice",
                }
            }
            ValueType::List(_) => {
                self.runtime.list = true;
                SequenceRuntime {
                    length: "reml_std_collections_list_len",
                    item: "reml_list_index_v1",
                    slice: "reml_list_slice_v1",
                }
            }
            _ => unreachable!("ランタイムの配列または List が必要です"),
        }
    }

    pub(super) fn sequence_length(&mut self, sequence: &Value) -> Value {
        let symbol = self.sequence_runtime(&sequence.ty).length;
        let length = self.fresh(I64);
        self.line(format_args!(
            "{length} = llvm.call @{symbol}({sequence}) : (!llvm.ptr) -> i64"
        ));
        length
    }

    pub(super) fn sequence_item(
        &mut self,
        sequence: &Value,
        index: &Value,
        element: &ValueType,
    ) -> Value {
        let symbol = self.sequence_runtime(&sequence.ty).item;
        let boxed = self.fresh(element.clone());
        self.line(format_args!(
            "{boxed} = llvm.call @{symbol}({sequence}, {index}) : (!llvm.ptr, i64) -> !llvm.ptr"
        ));
        self.unbox_runtime_value(boxed)
    }
}

fn positions(pattern: &MirSlicePattern) -> impl Iterator<Item = (i64, &MirPattern)> {
    pattern
        .head
        .iter()
        .enumerate()
        .map(|(index, item)| (index as i64, item))
        .chain(
            pattern
                .tail
                .iter()
                .enumerate()
                .map(|(index, item)| (index as i64 - pattern.tail.len() as i64, item)),
        )
        .filter(|(_, item)| {
            !matches!(
                item.kind,
                MirPatternKind::Tagged(MirTaggedPatternKind::Wildcard)
            )
        })
}
