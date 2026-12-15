//! 浮動小数点演算と、直接 LLVM と同じ変換ランタイムの呼び出し。
use super::*;
use reml_mir::MirCastTarget;

pub(super) const DECLARATIONS: &str = "
  llvm.func @reml_cast_int_propagating(i64, i32, i32, i32) -> i64
  llvm.func @reml_cast_float_to_int_propagating(f64, i32, i32) -> i64
  llvm.func @reml_cast_int_to_char_propagating(i64) -> i64
  llvm.func @reml_cast_int_to_float_checked(i64, i32, i32) -> f64
  llvm.func @reml_cast_float_to_float_checked(f64, i32) -> f64
  llvm.func @reml_cast_to_bool_from_int(i64) -> i8
  llvm.func @reml_cast_to_bool_from_float(f64) -> i8
  llvm.func @std_u002Emath_u002Eround_to(f64, i64) -> f64
";

pub(super) fn is_round(id: Option<StdApiId>) -> bool {
    id == Some(StdApiId::from_canonical_path("std.math.round_to"))
}

impl<'a> FunctionEmitter<'a, '_> {
    pub(super) fn round_to(
        &mut self,
        expr: &MirWireExpr,
        callee: &MirWireExpr,
        args: &[usize],
        locals: &Scope<'a>,
        ty: &ValueType,
    ) -> Emit<Value> {
        let [number, places] = args else {
            return Err(self.error(expr, "round_to の引数は二つです"));
        };
        if !is_round(callee.std_api_id)
            || !matches!(callee.kind, MirWireExprKind::Identifier { .. })
            || *ty != ValueType::F64
        {
            return Err(self.error(expr, "round_to の呼び出し契約が一致しません"));
        }
        let n = self.value(*number, locals)?;
        let p = self.value(*places, locals)?;
        if n.ty != ValueType::F64 || p.ty != I64 {
            return Err(self.error(expr, "round_to の引数型が一致しません"));
        }
        self.runtime.numeric = true;
        let result = self.fresh(ty.clone());
        self.line(format_args!(
            "{result} = llvm.call @std_u002Emath_u002Eround_to({n}, {p}) : (f64, i64) -> f64"
        ));
        Ok(result)
    }

    pub(super) fn float_binary(
        &mut self,
        expr: &MirWireExpr,
        op: &str,
        left: &Value,
        right: &Value,
    ) -> Emit<Value> {
        let ty = &left.ty;
        // NaN との不等比較だけは unordered のときも真。
        let (operation, result_ty) = match op {
            "+" => ("addf", ty),
            "-" => ("subf", ty),
            "*" => ("mulf", ty),
            "/" => ("divf", ty),
            "==" => ("cmpf oeq,", &ValueType::Bool),
            "!=" => ("cmpf une,", &ValueType::Bool),
            "<" => ("cmpf olt,", &ValueType::Bool),
            "<=" => ("cmpf ole,", &ValueType::Bool),
            ">" => ("cmpf ogt,", &ValueType::Bool),
            ">=" => ("cmpf oge,", &ValueType::Bool),
            _ => return Err(self.error(expr, "未対応の浮動小数点演算です")),
        };
        let result = self.fresh(result_ty.clone());
        self.line(format_args!(
            "{result} = arith.{operation} {left}, {right} : {ty}"
        ));
        Ok(result)
    }

    pub(super) fn convert_width(&mut self, input: &Value, op: &str, ty: ValueType) -> Value {
        let result = self.fresh(ty.clone());
        self.line(format_args!(
            "{result} = arith.{op} {input} : {} to {ty}",
            input.ty
        ));
        result
    }

    pub(super) fn numeric_cast(
        &mut self,
        expr: &MirWireExpr,
        input: Value,
        target: MirCastTarget,
        ty: &ValueType,
    ) -> Emit<Value> {
        use MirCastTarget as T;
        let valid = match (target, ty) {
            (T::SignedInt { bits }, ValueType::Int(i)) => i.signed && i.bits == bits,
            (T::UnsignedInt { bits }, ValueType::Int(i)) => !i.signed && i.bits == bits,
            (T::Float { bits: 32 }, ValueType::F32)
            | (T::Float { bits: 64 }, ValueType::F64)
            | (T::Char, ValueType::Char)
            | (T::Bool, ValueType::Bool) => true,
            _ => false,
        };
        if !valid {
            return Err(self.error(expr, "変換先の型が一致しません"));
        }
        let (value, kind) = match input.ty {
            ValueType::Int(i) => {
                let wide = if i.bits == 64 {
                    input
                } else {
                    self.convert_width(&input, if i.signed { "extsi" } else { "extui" }, I64)
                };
                (wide, Some(i32::from(!i.signed)))
            }
            ValueType::Char => (self.convert_width(&input, "extui", I64), Some(3)),
            ValueType::Bool => (self.convert_width(&input, "extui", I64), Some(2)),
            ValueType::F32 => (self.convert_width(&input, "extf", ValueType::F64), None),
            ValueType::F64 => (input, None),
            _ => return Err(self.error(expr, "未対応の変換元です")),
        };
        self.runtime.numeric = true;
        let mut args = vec![value];
        let (name, wide_ty, checked) = match target {
            T::SignedInt { bits } | T::UnsignedInt { bits } => {
                let name = if let Some(kind) = kind {
                    args.push(self.integer_constant(kind, I32));
                    "int_propagating"
                } else {
                    "float_to_int_propagating"
                };
                args.push(
                    self.integer_constant(u8::from(matches!(target, T::UnsignedInt { .. })), I32),
                );
                args.push(self.integer_constant(bits, I32));
                (name, I64, true)
            }
            T::Char if kind.is_some() => ("int_to_char_propagating", I64, true),
            T::Char => return Err(self.error(expr, "浮動小数点から文字へ変換できません")),
            T::Float { bits } => {
                let name = if let Some(kind) = kind {
                    args.push(self.integer_constant(kind, I32));
                    "int_to_float_checked"
                } else {
                    "float_to_float_checked"
                };
                args.push(self.integer_constant(bits, I32));
                (name, ValueType::F64, false)
            }
            T::Bool => (
                if kind.is_some() {
                    "to_bool_from_int"
                } else {
                    "to_bool_from_float"
                },
                ValueType::Int(FixedIntegerType {
                    bits: 8,
                    signed: false,
                }),
                false,
            ),
        };
        let operands = args
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ");
        let types = args
            .iter()
            .map(|v| v.ty.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let emit = |emitter: &mut Self| {
            let result = emitter.fresh(wide_ty.clone());
            emitter.line(format_args!(
                "{result} = llvm.call @reml_cast_{name}({operands}) : ({types}) -> {wide_ty}"
            ));
            result
        };
        let mut result = if checked {
            self.checked_runtime_call(emit)
        } else {
            emit(self)
        };
        if result.ty.to_string() == ty.to_string() {
            result.ty = ty.clone();
            Ok(result)
        } else {
            Ok(self.convert_width(
                &result,
                if *ty == ValueType::F32 {
                    "truncf"
                } else {
                    "trunci"
                },
                ty.clone(),
            ))
        }
    }
}
