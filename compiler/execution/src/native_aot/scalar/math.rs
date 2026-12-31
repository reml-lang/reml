//! Lowers checked math calls to the shared native runtime ABI.

use super::{LowerError, Lowerer, Operation, ScalarRuntime, ScalarType, Scope, StdApiId, Value};
use reml_analysis_model::fixed_integer_semantics::ArithmeticError;
use reml_contracts::float_math::ClampError;

pub(super) const CLAMP_API: StdApiId = StdApiId::from_canonical_path("std.math.clamp");
const CHECKED_CLAMP_API: StdApiId = StdApiId::from_canonical_path("std.math.checked_clamp");
const ADD_API: StdApiId = StdApiId::from_canonical_path("base.intrinsics.checked.add");
const SUB_API: StdApiId = StdApiId::from_canonical_path("base.intrinsics.checked.sub");
const MUL_API: StdApiId = StdApiId::from_canonical_path("base.intrinsics.checked.mul");
const DIV_API: StdApiId = StdApiId::from_canonical_path("base.intrinsics.checked.div");

#[derive(Clone, Copy)]
pub(super) enum Runtime {
    Clamp,
    CheckedClamp,
    CheckedAdd,
    CheckedSub,
    CheckedMul,
    CheckedDiv,
}

impl Runtime {
    pub(super) fn from_api(api: StdApiId) -> Option<Self> {
        Some(match api {
            CLAMP_API => Self::Clamp,
            CHECKED_CLAMP_API => Self::CheckedClamp,
            ADD_API => Self::CheckedAdd,
            SUB_API => Self::CheckedSub,
            MUL_API => Self::CheckedMul,
            DIV_API => Self::CheckedDiv,
            _ => return None,
        })
    }

    pub(super) fn symbol(self) -> &'static str {
        match self {
            Self::Clamp => "std_u002Emath_u002Eclamp",
            Self::CheckedClamp => "reml_std_math_checked_clamp_v1",
            Self::CheckedAdd => "reml_std_math_checked_add_fixed_v1",
            Self::CheckedSub => "reml_std_math_checked_sub_fixed_v1",
            Self::CheckedMul => "reml_std_math_checked_mul_fixed_v1",
            Self::CheckedDiv => "reml_std_math_checked_div_fixed_v1",
        }
    }
}

pub(super) fn error_tag(ty: ScalarType, name: &str) -> Option<i32> {
    match (ty, name.rsplit(['.', ':']).next()?) {
        (ScalarType::ArithmeticError, "Overflow") => Some(ArithmeticError::Overflow as i32),
        (ScalarType::ArithmeticError, "DivisionByZero") => {
            Some(ArithmeticError::DivisionByZero as i32)
        }
        (ScalarType::ClampError, "ReversedBounds") => Some(ClampError::ReversedBounds as i32),
        (ScalarType::ClampError, "NaNBound") => Some(ClampError::NaNBound as i32),
        _ => None,
    }
}

impl Lowerer<'_> {
    pub(super) fn math_call(
        &mut self,
        id: usize,
        runtime: Runtime,
        args: &[usize],
        result_type: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let mut values = Vec::new();
        let mut types = Vec::new();
        for &argument in args {
            let (value, ty) = self.expression(argument, scope, depth)?;
            values.push(value);
            types.push(ty);
        }
        let flags = match (runtime, types.as_slice()) {
            (Runtime::Clamp, [ScalarType::Float64, ScalarType::Float64, ScalarType::Float64]) => {
                self.check_type(id, result_type, ScalarType::Float64)?;
                Vec::new()
            }
            (
                Runtime::CheckedClamp,
                [ScalarType::Float64, ScalarType::Float64, ScalarType::Float64],
            ) => {
                self.check_math_result(id, result_type, ScalarType::Float64, "ClampError")?;
                Vec::new()
            }
            (
                Runtime::CheckedAdd
                | Runtime::CheckedSub
                | Runtime::CheckedMul
                | Runtime::CheckedDiv,
                [ty @ ScalarType::Int(integer), right],
            ) => {
                self.check_type(id, *right, *ty)?;
                self.check_math_result(id, result_type, *ty, "ArithmeticError")?;
                vec![i32::from(!integer.signed), i32::from(integer.bits)]
            }
            _ => return Err(self.error(id, "検査付き数値演算の引数の型または個数が不正です")),
        };
        let value = self.value(result_type);
        let call = Operation::ScalarRuntimeCall(value, ScalarRuntime::Math(runtime), values, flags);
        if matches!(runtime, Runtime::Clamp) {
            self.call_operation(call)?;
        } else {
            self.push(call);
        }
        Ok(value)
    }

    fn check_math_result(
        &mut self,
        id: usize,
        result_type: ScalarType,
        expected_value: ScalarType,
        error_name: &str,
    ) -> Result<(), LowerError> {
        let ScalarType::Result(index) = result_type else {
            return Err(self.error(id, "検査付き数値演算は Result を返す必要があります"));
        };
        let [value, error] = self.module.types.results[index];
        let expected_error = self.parse_type(id, error_name)?;
        self.check_type(id, value, expected_value)?;
        self.check_type(id, error, expected_error)
    }
}
