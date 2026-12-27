//! `bytes` の途中にある数値と、`Json` の中身を読む関数の型付き呼び出しとネイティブ ABI。

use super::native_operation::{push_native_operation, NativeOperation};
use super::*;
use crate::stdlib::*;
use crate::value_reads::{self, BinaryNumber};

const BINARY_FIXTURE: &str = "tools/reml/tests/fixtures/reliability/modules/bytes_reads.reml";
const JSON_FIXTURE: &str = "tools/reml/tests/fixtures/reliability/modules/json_reads.reml";

pub(super) fn extend(contract: &mut StdlibContractV3) {
    for number in BinaryNumber::ALL {
        push_binary(contract, number);
    }
    for path in value_reads::JSON {
        push_json(contract, path);
    }
}

fn integer() -> AbiType {
    AbiType::Scalar {
        scalar: AbiScalar::I64,
    }
}

fn pointer() -> AbiType {
    AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    }
}

fn option(value: TypeExpr) -> TypeExpr {
    TypeExpr::named("Option", vec![value])
}

fn push_binary(contract: &mut StdlibContractV3, number: BinaryNumber) {
    let path = number.path();
    let member = path.rsplit('.').next().expect("数値を読む関数の名前");
    let bytes = TypeExpr::primitive(PrimitiveType::Bytes);
    let endian = TypeExpr::named("Endian", vec![]);
    let mut inputs = vec![
        ("bytes", bytes, pointer(), Ownership::Borrowed),
        (
            "at",
            TypeExpr::primitive(PrimitiveType::Int),
            integer(),
            Ownership::Copy,
        ),
    ];
    // 1バイトの値には並び順がない。
    if number.width() > 1 {
        inputs.push(("endian", endian, pointer(), Ownership::Borrowed));
    }
    let result = match number {
        BinaryNumber::U64 => TypeExpr::named("UInt", vec![]),
        BinaryNumber::F32 | BinaryNumber::F64 => TypeExpr::primitive(PrimitiveType::Float),
        _ => TypeExpr::primitive(PrimitiveType::Int),
    };
    push_native_operation(
        contract,
        NativeOperation {
            path,
            family: "encode",
            subfamily: Some("binary"),
            inputs,
            result: option(result),
            abi_result: pointer(),
            ownership: Ownership::Owned,
            effects: &[],
            fixture: BINARY_FIXTURE,
            provider: "runtime/src/text_bytes_abi.rs",
            symbol: format!("reml_std_encode_binary_{member}_v1"),
            abi_variant: "std-encode-value-v1",
            reopen_condition: "数値の並び順または範囲外の扱いを変更するとき",
        },
    );
}

fn push_json(contract: &mut StdlibContractV3, path: &'static str) {
    use value_reads::*;

    let json = || TypeExpr::named("Json", vec![]);
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let member = path.rsplit('.').next().expect("Json を読む関数の名前");
    let mut inputs = vec![("json", json(), pointer(), Ownership::Borrowed)];
    match path {
        JSON_GET => inputs.push((
            "key",
            string(),
            AbiType::Struct {
                layout_id: "reml_string_t".into(),
            },
            Ownership::Copy,
        )),
        JSON_ITEM => inputs.push((
            "index",
            TypeExpr::primitive(PrimitiveType::Int),
            integer(),
            Ownership::Copy,
        )),
        _ => {}
    }
    let result = match path {
        JSON_IS_NULL => TypeExpr::primitive(PrimitiveType::Bool),
        JSON_AS_BOOL => option(TypeExpr::primitive(PrimitiveType::Bool)),
        JSON_AS_INT => option(TypeExpr::primitive(PrimitiveType::Int)),
        JSON_AS_FLOAT => option(TypeExpr::primitive(PrimitiveType::Float)),
        JSON_AS_STRING => option(string()),
        JSON_ITEMS => option(TypeExpr::named("List", vec![json()])),
        JSON_FIELDS => option(TypeExpr::named("Map", vec![string(), json()])),
        _ => option(json()),
    };
    let (abi_result, ownership) = if path == JSON_IS_NULL {
        (
            AbiType::Scalar {
                scalar: AbiScalar::Bool,
            },
            Ownership::Copy,
        )
    } else {
        (pointer(), Ownership::Owned)
    };
    push_native_operation(
        contract,
        NativeOperation {
            path,
            family: "encode",
            subfamily: Some("json"),
            inputs,
            result,
            abi_result,
            ownership,
            effects: &[],
            fixture: JSON_FIXTURE,
            provider: "runtime/src/json_abi.rs",
            symbol: format!("reml_std_encode_json_{member}_v1"),
            abi_variant: "std-encode-value-v1",
            reopen_condition: "Json の数値の扱いまたは共有の仕方を変更するとき",
        },
    );
}
