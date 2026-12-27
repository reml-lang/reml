//! `std.math.complex` の型付き呼び出しとネイティブ ABI。

use super::math_values_catalog::SCALAR_FIXTURE;
use super::native_operation::{push_native_operation, NativeOperation};
use super::*;
use crate::float_math::complex::{Operation, TYPE_NAME};
use crate::stdlib::*;

const PROVIDER: &str = "runtime/src/stdlib/math/complex.rs";
const FIXTURE: &str = "tools/reml/tests/fixtures/reliability/modules/complex_numbers.reml";

pub(super) fn extend(contract: &mut StdlibContractV3) {
    use Operation::*;
    let complex = || TypeExpr::named(TYPE_NAME, vec![]);
    let float = || TypeExpr::primitive(PrimitiveType::Float);
    let pointer = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    let scalar = || AbiType::Scalar {
        scalar: AbiScalar::F64,
    };

    for operation in Operation::ALL {
        let path = operation.path();
        let fixture = if matches!(operation, IsFinite) {
            SCALAR_FIXTURE
        } else {
            FIXTURE
        };
        let inputs = match operation {
            New => vec![
                ("re", float(), scalar(), Ownership::Copy),
                ("im", float(), scalar(), Ownership::Copy),
            ],
            FromPolar => vec![
                ("radius", float(), scalar(), Ownership::Copy),
                ("angle", float(), scalar(), Ownership::Copy),
            ],
            Add | Sub | Mul | CheckedDiv => vec![
                ("left", complex(), pointer(), Ownership::Borrowed),
                ("right", complex(), pointer(), Ownership::Borrowed),
            ],
            _ => vec![("value", complex(), pointer(), Ownership::Borrowed)],
        };
        let (result, abi_result) = match operation {
            Abs | AbsSquared => (float(), scalar()),
            IsFinite => (
                TypeExpr::primitive(PrimitiveType::Bool),
                AbiType::Scalar {
                    scalar: AbiScalar::Bool,
                },
            ),
            CheckedDiv => (
                TypeExpr::named(
                    "Result",
                    vec![complex(), TypeExpr::named("ArithmeticError", vec![])],
                ),
                pointer(),
            ),
            ToString => (
                TypeExpr::primitive(PrimitiveType::String),
                AbiType::Struct {
                    layout_id: "reml_string_t".into(),
                },
            ),
            _ => (complex(), pointer()),
        };
        let ownership = if matches!(operation, IsFinite) {
            Ownership::Copy
        } else {
            Ownership::Owned
        };
        let member = path.rsplit('.').next().expect("複素数 API の名前");
        push_native_operation(
            contract,
            NativeOperation {
                path,
                family: "math",
                subfamily: Some("complex"),
                inputs,
                result,
                abi_result,
                ownership,
                effects: &[],
                fixture,
                provider: PROVIDER,
                symbol: format!("reml_std_math_complex_{member}_v1"),
                abi_variant: "complex-v1",
                reopen_condition: "値の配置または除算の規則を変更するとき",
            },
        );
    }
}
