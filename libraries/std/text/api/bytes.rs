//! `bytes` を写さずに読む関数の型付き呼び出しとネイティブ ABI。

use super::native_operation::{push_native_operation, NativeOperation};
use super::*;
use crate::stdlib::*;
use crate::value_reads::{BYTES, BYTES_AT, BYTES_GET, BYTES_LEN};

pub(super) fn extend(contract: &mut StdlibContractV3) {
    let int = || TypeExpr::primitive(PrimitiveType::Int);
    let count = || AbiType::Scalar {
        scalar: AbiScalar::I64,
    };
    let pointer = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    for path in BYTES {
        let member = path.rsplit('.').next().expect("bytes の関数の名前");
        let bytes = TypeExpr::primitive(PrimitiveType::Bytes);
        let mut inputs = vec![("bytes", bytes, pointer(), Ownership::Borrowed)];
        if path != BYTES_LEN {
            inputs.push(("index", int(), count(), Ownership::Copy));
        }
        let (result, abi_result, ownership, effects): (_, _, _, &[_]) = match path {
            BYTES_GET => (
                TypeExpr::named("Option", vec![int()]),
                pointer(),
                Ownership::Owned,
                &[],
            ),
            BYTES_AT => (int(), count(), Ownership::Copy, &["panic"]),
            _ => (int(), count(), Ownership::Copy, &[]),
        };
        push_native_operation(
            contract,
            NativeOperation {
                path,
                family: "text",
                subfamily: Some("bytes"),
                inputs,
                result,
                abi_result,
                ownership,
                effects,
                fixture: "tools/reml/tests/fixtures/reliability/modules/bytes_reads.reml",
                provider: "runtime/src/text_bytes_abi.rs",
                symbol: format!("reml_std_text_bytes_{member}_v1"),
                abi_variant: "std-text-bytes-v1",
                reopen_condition: "bytes の配置または範囲外の扱いを変更するとき",
            },
        );
    }
}
