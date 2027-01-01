//! `std.io.csv`、`std.io.json` と、パスを実際に調べる操作の宣言。
//!
//! 値の変換だけを行う操作は `std.encode` と `std.path` に置く。ここには `Reader` か `Writer` を
//! 受け取る操作と、ファイルシステムを調べる操作だけを置く。

use super::native_operation::{push_native_operation, NativeOperation};
use super::*;
use crate::stdlib::*;

pub const IO_FS_EXISTS: &str = "std.io.fs.exists";
const IS_SAFE_SYMLINK: &str = "std.io.fs.is_safe_symlink";

const CSV_FIXTURE: &str = "tools/reml/tests/fixtures/reliability/io/csv_record_recovery.reml";
const EXISTS_FIXTURE: &str = "tools/reml/tests/fixtures/reliability/io/path_exists.reml";
const CSV_READER_SOURCE: &str = "runtime/src/encode_codec/csv_reader.rs";
const STREAM_SOURCE: &str = "runtime/src/encode_codec/stream.rs";
const STREAM_FIXTURE: &str = "tools/reml/tests/fixtures/reliability/io/io_codecs.reml";
const SYMLINK_SOURCE: &str = "runtime/native/src/std_path_exports.c";
const REOPEN: &str = "入力または出力との接続方法を変更するとき";

/// 型検査が選んだ `Reader` か `Writer` のメソッドを、内部の引数で受け取る操作。
pub fn is_generic_io_codec(path: &str) -> bool {
    matches!(
        path,
        "std.io.csv.write_record" | "std.io.json.read" | "std.io.json.write"
    )
}

type Input = (&'static str, TypeExpr, AbiType, Ownership);

fn pointer() -> AbiType {
    AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    }
}

fn named(name: &str) -> TypeExpr {
    TypeExpr::named(name, Vec::new())
}

fn input(name: &'static str, ty: TypeExpr, ownership: Ownership) -> Input {
    (name, ty, pointer(), ownership)
}

fn result(ok: TypeExpr, error: &str) -> TypeExpr {
    TypeExpr::named("Result", vec![ok, named(error)])
}

pub(super) fn extend(contract: &mut StdlibContractV3) {
    use Ownership::{Borrowed, BorrowedMut, Owned};

    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let boolean = || TypeExpr::primitive(PrimitiveType::Bool);
    let string = || TypeExpr::primitive(PrimitiveType::String);

    push_codec(
        contract,
        "std.io.csv.reader",
        vec![
            input("reader", named("Reader"), Owned),
            input("options", named("CsvOptions"), Borrowed),
        ],
        named("CsvReader"),
        &[],
        (CSV_READER_SOURCE, "reml_std_encode_csv_reader_v2"),
    );
    push_codec(
        contract,
        "std.io.csv.reader_with_mode",
        vec![
            input("reader", named("Reader"), Owned),
            input("options", named("CsvOptions"), Borrowed),
            input("mode", named("CsvReadMode"), Borrowed),
        ],
        named("CsvReader"),
        &[],
        (CSV_READER_SOURCE, "reml_std_encode_csv_reader_with_mode_v1"),
    );
    push_codec(
        contract,
        "std.io.csv.read_record",
        vec![input("reader", named("CsvReader"), BorrowedMut)],
        result(
            TypeExpr::named("Option", vec![TypeExpr::named("List", vec![string()])]),
            "CsvReadError",
        ),
        &["io", "io.blocking", "write"],
        (CSV_READER_SOURCE, "reml_std_encode_csv_read_record_v2"),
    );
    push_codec(
        contract,
        "std.io.csv.write_record",
        vec![
            input("writer", TypeExpr::variable("W"), BorrowedMut),
            input("fields", TypeExpr::named("Iter", vec![string()]), Borrowed),
            input("options", named("CsvOptions"), Borrowed),
        ],
        result(unit(), "EncodeError"),
        &["io", "write"],
        (STREAM_SOURCE, "reml_std_encode_csv_write_record_v2"),
    );
    stream_callback(contract, "W", "Writer", "write_callback");
    push_codec(
        contract,
        "std.io.json.read",
        vec![
            input("reader", TypeExpr::variable("R"), BorrowedMut),
            input("options", named("JsonDecodeOptions"), Borrowed),
        ],
        result(named("Json"), "DecodeError"),
        &["io", "panic", "read", "write"],
        (STREAM_SOURCE, "reml_std_encode_json_read_v2"),
    );
    stream_callback(contract, "R", "Reader", "read_callback");
    push_codec(
        contract,
        "std.io.json.write",
        vec![
            input("writer", TypeExpr::variable("W"), BorrowedMut),
            input("value", named("Json"), Borrowed),
            input("options", named("JsonWriteOptions"), Borrowed),
        ],
        result(unit(), "EncodeError"),
        &["io", "write"],
        (STREAM_SOURCE, "reml_std_encode_json_write_v2"),
    );
    stream_callback(contract, "W", "Writer", "write_callback");

    push_native_operation(
        contract,
        NativeOperation {
            path: IO_FS_EXISTS,
            family: "io",
            subfamily: Some("filesystem"),
            inputs: vec![input("path", named("Path"), Borrowed)],
            result: result(boolean(), "IoError"),
            abi_result: pointer(),
            ownership: Owned,
            effects: &["io", "io.blocking"],
            fixture: EXISTS_FIXTURE,
            provider: "runtime/src/stdlib/path/abi.rs",
            symbol: "reml_std_path_exists_v2".into(),
            abi_variant: "std-path-v2",
            reopen_condition: "欠落と確認の失敗の区別を変更するとき",
        },
    );
    push_native_operation(
        contract,
        NativeOperation {
            path: IS_SAFE_SYMLINK,
            family: "io",
            subfamily: Some("filesystem"),
            inputs: vec![input("path", named("PathBuf"), Borrowed)],
            result: result(boolean(), "PathSecurityError"),
            abi_result: pointer(),
            ownership: Owned,
            effects: &["io", "io.blocking", "security"],
            fixture: SYMLINK_SOURCE,
            provider: SYMLINK_SOURCE,
            symbol: "reml_std_path_is_safe_symlink".into(),
            abi_variant: "std-path-v1",
            reopen_condition: "リンク先の条件を変更するとき",
        },
    );
    without_public_mir(contract);
    let provider = &mut last(&mut contract.artifact_abis).providers[0];
    provider.artifact = ArtifactKind::NativeArchive;
    provider.strength = ArtifactProviderStrength::WeakC;
}

fn push_codec(
    contract: &mut StdlibContractV3,
    path: &'static str,
    inputs: Vec<Input>,
    result: TypeExpr,
    effects: &'static [&'static str],
    (provider, symbol): (&'static str, &str),
) {
    let subfamily = path.split('.').nth(2).expect("入出力の形式の名前");
    push_native_operation(
        contract,
        NativeOperation {
            path,
            family: "io",
            subfamily: Some(subfamily),
            inputs,
            result,
            abi_result: pointer(),
            ownership: Ownership::Owned,
            effects,
            fixture: if provider == CSV_READER_SOURCE {
                CSV_FIXTURE
            } else {
                STREAM_FIXTURE
            },
            provider,
            symbol: symbol.into(),
            abi_variant: "std-encode-value-v1",
            reopen_condition: REOPEN,
        },
    );
    without_public_mir(contract);
}

/// 直前に加えた操作を、制約の付いた型 `name` の値と、そのメソッドを呼ぶ関数を受け取る形にする。
fn stream_callback(
    contract: &mut StdlibContractV3,
    name: &str,
    constraint: &str,
    callback: &'static str,
) {
    let frontend = last(&mut contract.frontend);
    let signature = frontend.signature.as_mut().expect("操作の署名");
    signature.type_parameters.push(TypeParameter {
        name: name.into(),
        constraints: vec![constraint.into()],
    });
    frontend.binding = FrontendBinding::Custom {
        id: CustomSchemeId(signature.id.clone()),
    };
    frontend.fingerprint_policy = FingerprintPolicy::CustomScheme;
    frontend.source_owner =
        "compiler/analysis/src/typeck/driver/stdlib_surface/values.rs::apply_std_io_public_boundaries"
            .into();
    let abi = last(&mut contract.artifact_abis);
    let AbiShape::Explicit { parameters, .. } = &mut abi.shape else {
        unreachable!("操作の引数を並べた ABI");
    };
    parameters.push(AbiParameter {
        name: callback.into(),
        ty: pointer(),
        ownership: Ownership::Borrowed,
    });
    let route = ExecutionRouteV3::CustomLlvm {
        id: BuiltinLoweringId::new(format!(
            "{}.static-witness-lowering-v1",
            abi.logical_operation
        )),
        abi_keys: vec![abi.abi_key.clone()],
    };
    last(&mut contract.execution).route = route;
}

/// 直前に加えた操作を、ネイティブ実行だけの対応にする。
fn without_public_mir(contract: &mut StdlibContractV3) {
    let execution = last(&mut contract.execution);
    execution
        .availability
        .engines
        .retain(|entry| entry.engine != Engine::PublicMir);
    execution
        .evidence_policy
        .required_engines
        .retain(|engine| *engine != Engine::PublicMir);
}

fn last<T>(items: &mut [T]) -> &mut T {
    items.last_mut().expect("直前に加えた操作")
}
