//! 既存ランタイムと値を受け渡すための所有参照と型消去。

use super::*;

pub(super) const RUNTIME_DECLARATIONS: &str = concat!(
    "  llvm.func @inc_ref(!llvm.ptr)\n",
    "  llvm.func @reml_box_i64(i64) -> !llvm.ptr\n",
    "  llvm.func @reml_box_u64(i64) -> !llvm.ptr\n",
    "  llvm.func @reml_unbox_i64(!llvm.ptr) -> i64\n",
    "  llvm.func @reml_box_bool(i8) -> !llvm.ptr\n",
    "  llvm.func @reml_unbox_bool(!llvm.ptr) -> i8\n",
    "  llvm.func @reml_box_float(f64) -> !llvm.ptr\n",
    "  llvm.func @reml_unbox_float(!llvm.ptr) -> f64\n",
    "  llvm.func @reml_box_char(i32) -> !llvm.ptr\n",
    "  llvm.func @reml_unbox_char(!llvm.ptr) -> i32\n",
    "  llvm.func @mem_alloc(i64) -> !llvm.ptr\n",
);

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn retain_managed(&mut self, value: &Value) {
        if value.ty.is_managed() {
            self.runtime.runtime_values = true;
            self.line(format_args!(
                "llvm.call @inc_ref({value}) : (!llvm.ptr) -> ()"
            ));
        }
    }

    pub(super) fn owned_slot(&mut self, value: &Value) -> Value {
        self.runtime.runtime_values = true;
        let slot = self.fresh(value.ty.clone());
        self.managed_slots.push(slot.clone());
        self.active_owners.push(slot.clone());
        self.store(&slot, value);
        slot
    }

    pub(super) fn track_managed(&mut self, value: Value) -> Value {
        if value.ty.is_managed() {
            self.owned_slot(&value);
        }
        value
    }

    pub(super) fn release_slot(&mut self, slot: &Value) {
        let value = self.fresh(slot.ty.clone());
        self.line(format_args!(
            "{value} = llvm.load {slot} : !llvm.ptr -> !llvm.ptr"
        ));
        self.line(format_args!(
            "llvm.call @dec_ref({value}) : (!llvm.ptr) -> ()"
        ));
        self.line(format_args!(
            "llvm.store %null_ref, {slot} : !llvm.ptr, !llvm.ptr"
        ));
    }

    pub(super) fn release_owners(&mut self, owners: std::ops::Range<usize>) {
        for index in owners.rev() {
            let slot = self.active_owners[index].clone();
            self.release_slot(&slot);
        }
    }

    pub(super) fn boxed_aggregate(
        &mut self,
        items: &[Value],
        ty: ValueType,
        constructor: &str,
    ) -> Value {
        let boxed = items
            .iter()
            .map(|item| self.box_runtime_value(item))
            .collect::<Vec<_>>();
        let storage = if boxed.is_empty() {
            let null = self.fresh(ValueType::Unit);
            self.line(format_args!("{null} = llvm.mlir.zero : !llvm.ptr"));
            null
        } else {
            // 作業用の配列は関数入口で確保し、ループ内では再利用する。
            let storage = self.fresh(ValueType::Array {
                element: Box::new(ValueType::Unit),
                length: items.len() as i64,
            });
            self.slots.push(storage.clone());
            for (index, (item, _)) in boxed.iter().enumerate() {
                let slot = self.fresh(ValueType::Unit);
                self.line(format_args!(
                    "{slot} = llvm.getelementptr {storage}[0, {index}] : (!llvm.ptr) -> !llvm.ptr, {}",
                    storage.ty
                ));
                self.line(format_args!(
                    "llvm.store {item}, {slot} : !llvm.ptr, !llvm.ptr"
                ));
            }
            storage
        };
        let length = self.integer_constant(items.len(), I64);
        let result = self.fresh(ty);
        self.line(format_args!(
            "{result} = llvm.call @{constructor}({length}, {storage}) : (i64, !llvm.ptr) -> !llvm.ptr"
        ));
        for (item, owns_box) in boxed {
            if owns_box {
                self.line(format_args!(
                    "llvm.call @dec_ref({item}) : (!llvm.ptr) -> ()"
                ));
            }
        }
        result
    }

    pub(super) fn tuple_item(&mut self, tuple: &str, position: i64, ty: &ValueType) -> Value {
        self.runtime.tuple_access = true;
        let boxed = self.fresh(ty.clone());
        let position = self.integer_constant(position, I64);
        self.line(format_args!(
            "{boxed} = llvm.call @reml_tuple_get({tuple}, {position}) : (!llvm.ptr, i64) -> !llvm.ptr"
        ));
        self.unbox_runtime_value(boxed)
    }

    pub(super) fn constructor_payload(
        &mut self,
        expr: &MirWireExpr,
        argument: usize,
        ty: &ValueType,
        locals: &Scope<'a>,
    ) -> Emit<Value> {
        let item = if ty == &ValueType::Unit {
            if normalize_mir_type_label(&self.expression(argument)?.ty) != "()" {
                return Err(self.error(expr, "コンストラクタの要素型が一致しません"));
            }
            self.discard(argument, locals)?;
            let unit = self.fresh(ValueType::Unit);
            self.line(format_args!("{unit} = llvm.mlir.zero : !llvm.ptr"));
            unit
        } else {
            self.value(argument, locals)?
        };
        if &item.ty != ty {
            return Err(self.error(expr, "コンストラクタの要素型が一致しません"));
        }
        Ok(item)
    }

    pub(super) fn box_runtime_value(&mut self, item: &Value) -> (String, bool) {
        self.runtime.runtime_values = true;
        let suffix = self.new_value_index();
        let boxed = format!("%boxed_{suffix}");
        match &item.ty {
            ValueType::Char => self.line(format_args!(
                "{boxed} = llvm.call @reml_box_char({item}) : (i32) -> !llvm.ptr"
            )),
            ValueType::F32 | ValueType::F64 => {
                let wide = if item.ty == ValueType::F32 {
                    self.convert_width(item, "extf", ValueType::F64)
                } else {
                    item.clone()
                };
                self.line(format_args!(
                    "{boxed} = llvm.call @reml_box_float({wide}) : (f64) -> !llvm.ptr"
                ));
            }
            ValueType::Unit
            | ValueType::Callback
            | ValueType::Text
            | ValueType::TaskI64
            | ValueType::AsyncErrorKind
            | ValueType::AsyncError
            | ValueType::Option(_)
            | ValueType::Result { .. }
            | ValueType::Adt { .. }
            | ValueType::Record(_)
            | ValueType::Tuple(_)
            | ValueType::List(_)
            | ValueType::Iter(_)
            | ValueType::Buffer(_)
            | ValueType::OwnedSlice(_) => {
                return (item.to_string(), false);
            }
            ValueType::Bool => {
                self.line(format_args!(
                    "%boxed_bool_{suffix} = arith.extui {item} : i1 to i8"
                ));
                self.line(format_args!(
                    "{boxed} = llvm.call @reml_box_bool(%boxed_bool_{suffix}) : (i8) -> !llvm.ptr"
                ));
            }
            ValueType::Int(integer) => {
                let wide = if integer.bits == 64 {
                    item.to_string()
                } else {
                    let wide = self.fresh(I64);
                    let extend = if integer.signed { "extsi" } else { "extui" };
                    self.line(format_args!(
                        "{wide} = arith.{extend} {item} : {} to i64",
                        item.ty
                    ));
                    wide.to_string()
                };
                let symbol = if integer.signed {
                    "reml_box_i64"
                } else {
                    "reml_box_u64"
                };
                self.line(format_args!(
                    "{boxed} = llvm.call @{symbol}({wide}) : (i64) -> !llvm.ptr"
                ));
            }
            ValueType::Range(_) | ValueType::Array { .. } => {
                let ty = &item.ty;
                // 値渡しの集約は子の所有参照を持たないため、格納領域だけを確保する。
                self.line(format_args!(
                    "%boxed_null_{suffix} = llvm.mlir.zero : !llvm.ptr"
                ));
                self.line(format_args!(
                    "%boxed_limit_{suffix} = llvm.getelementptr %boxed_null_{suffix}[1] : (!llvm.ptr) -> !llvm.ptr, {ty}"
                ));
                self.line(format_args!(
                    "%boxed_size_{suffix} = llvm.ptrtoint %boxed_limit_{suffix} : !llvm.ptr to i64"
                ));
                self.line(format_args!(
                    "{boxed} = llvm.call @mem_alloc(%boxed_size_{suffix}) : (i64) -> !llvm.ptr"
                ));
                self.line(format_args!("llvm.store {item}, {boxed} : {ty}, !llvm.ptr"));
            }
            ValueType::Slice { .. } => unreachable!("借用スライスは所有値に格納できません"),
        }
        (boxed, true)
    }

    pub(super) fn unbox_runtime_value(&mut self, boxed: Value) -> Value {
        let ty = &boxed.ty;
        if *ty == ValueType::Unit {
            return boxed;
        }
        if ty.is_managed() {
            // コンテナから借りた参照は、コンテナの解放に先立って保持する。
            self.retain_managed(&boxed);
            return self.track_managed(boxed);
        }
        self.runtime.runtime_values = true;
        let result = self.fresh(ty.clone());
        let suffix = result.index;
        match ty {
            ValueType::Char => self.line(format_args!(
                "{result} = llvm.call @reml_unbox_char({boxed}) : (!llvm.ptr) -> i32"
            )),
            ValueType::F32 | ValueType::F64 => {
                let wide = if *ty == ValueType::F32 {
                    self.fresh(ValueType::F64)
                } else {
                    result.clone()
                };
                self.line(format_args!(
                    "{wide} = llvm.call @reml_unbox_float({boxed}) : (!llvm.ptr) -> f64"
                ));
                if *ty == ValueType::F32 {
                    self.line(format_args!("{result} = arith.truncf {wide} : f64 to f32"));
                }
            }
            ValueType::Bool => {
                self.line(format_args!(
                    "%unbox_bool_{suffix} = llvm.call @reml_unbox_bool({boxed}) : (!llvm.ptr) -> i8"
                ));
                self.line(format_args!(
                    "{result} = arith.trunci %unbox_bool_{suffix} : i8 to i1"
                ));
            }
            ValueType::Int(integer) if integer.bits == 64 => {
                self.line(format_args!(
                    "{result} = llvm.call @reml_unbox_i64({boxed}) : (!llvm.ptr) -> i64"
                ));
            }
            ValueType::Int(_) => {
                self.line(format_args!(
                    "%unbox_integer_{suffix} = llvm.call @reml_unbox_i64({boxed}) : (!llvm.ptr) -> i64"
                ));
                self.line(format_args!(
                    "{result} = arith.trunci %unbox_integer_{suffix} : i64 to {ty}"
                ));
            }
            ValueType::Range(_) | ValueType::Array { .. } => {
                self.line(format_args!(
                    "{result} = llvm.load {boxed} : !llvm.ptr -> {ty}"
                ));
            }
            ValueType::Unit
            | ValueType::Callback
            | ValueType::Text
            | ValueType::TaskI64
            | ValueType::AsyncErrorKind
            | ValueType::AsyncError
            | ValueType::Option(_)
            | ValueType::Result { .. }
            | ValueType::Adt { .. }
            | ValueType::Record(_)
            | ValueType::Tuple(_)
            | ValueType::List(_)
            | ValueType::Iter(_)
            | ValueType::Buffer(_)
            | ValueType::OwnedSlice(_) => {
                unreachable!("所有参照は変換済みです");
            }
            ValueType::Slice { .. } => unreachable!("借用スライスは所有値に格納できません"),
        }
        result
    }
}
