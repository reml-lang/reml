//! `float` だけを受け取る数学関数の型付き呼び出しとネイティブ ABI。

use super::native_operation::{push_native_operation, NativeOperation};
use super::*;
use crate::float_math::scalar::Operation;
use crate::stdlib::*;

const PROVIDER: &str = "runtime/src/stdlib/math/scalar.rs";
const FIXTURE: &str = "tools/reml/tests/fixtures/reliability/modules/math_float_functions.reml";

pub(super) fn extend(contract: &mut StdlibContractV3) {
    let float = || TypeExpr::primitive(PrimitiveType::Float);
    let scalar = || AbiType::Scalar {
        scalar: AbiScalar::F64,
    };
    for operation in Operation::ALL {
        let path = operation.path();
        let member = path.rsplit('.').next().expect("数学関数の名前");
        let (result, abi_result, ownership) = if operation == Operation::SinCos {
            (
                TypeExpr::named("Tuple", vec![float(), float()]),
                AbiType::Pointer {
                    mutable: true,
                    pointee: "reml_value".into(),
                },
                Ownership::Owned,
            )
        } else {
            (float(), scalar(), Ownership::Copy)
        };
        push_native_operation(
            contract,
            NativeOperation {
                path,
                family: "math",
                subfamily: None,
                inputs: operation
                    .labels()
                    .iter()
                    .map(|label| {
                        let name = label.expect("数学関数の引数名");
                        (name, float(), scalar(), Ownership::Copy)
                    })
                    .collect(),
                result,
                abi_result,
                ownership,
                effects: &[],
                fixture: FIXTURE,
                provider: PROVIDER,
                symbol: format!("reml_std_math_{member}_f64_v1"),
                abi_variant: "std-math-scalar-v1",
                reopen_condition: "計算の規則または特殊値の結果を変更するとき",
            },
        );
    }
}
