# 標準ライブラリの開発

[English](README.md)

[標準 API の索引](../../docs/reference/stdlib-api/README.md)で公開中の機能を探せます。以下の各モジュールには、宣言、実装、作例、試験へのリンクがあります。互換性を保つ機能や保留中の作業は、変更前に[保守条件](maintenance.md)を確認してください。

| 分野 | 案内 |
| --- | --- |
| 基本の型とデータ構造 | [基本型と反復](prelude/README.md)、[コレクション](collections/README.md)、[エラー](errors/README.md) |
| 文字と構文 | [文字列](text/README.md)、[解析](parse/README.md)、[符号化](encode/README.md) |
| 演算 | [数学](math/README.md)、[数値](numeric/README.md)、[時刻](time/README.md)、[乱数・暗号・識別子](crypto-identity/README.md) |
| 入出力 | [I/O](io/README.md)、[パス](path/README.md)、[ネットワーク](net/README.md)、[データベース](db/README.md) |
| 実行環境 | [並行処理](concurrency/README.md)、[システム](system/README.md)、[プラットフォーム](platform/README.md)、[外部関数](interop/README.md)、[音声](audio/README.md) |
| 開発支援 | [ログ](observability/README.md)、[試験](testing/README.md)、[ツール](tools/README.md) |

## 宣言と生成物

各モジュールの `api/` に型、値、効果、所有権、実行経路を記述します。[契約の組み立て処理](../../compiler/contracts/src/stdlib/v3/mod.rs)が宣言を共通の形式で検査します。Rust のモジュール名と公開型を維持し、実装はクレート間で共有します。

| 編集する入力 | 生成物 | 生成と照合 |
| --- | --- | --- |
| 各モジュールの Rust 宣言、[型の意味](../../compiler/contracts/data/stdlib_type_semantic_contract_authoring.json)、[値の寿命](../../compiler/contracts/data/stdlib_runtime_type_lifecycle_authoring.json)、[実行時のソース一覧](../../runtime/rust-sources.txt) | [契約と索引](../../compiler/contracts/data/stdlib/v3/)、[実装一覧](../../compiler/contracts/data/stdlib_implementation_inventory.json)、[公開シンボル](../../compiler/contracts/data/stdlib_source_symbol_inventory.json)、[型検査](../../compiler/analysis/src/typeck/driver/stdlib_surface/generated/v3/)、[LLVM](../../compiler/backend/llvm/src/generated/stdlib_v3/)、[Rust](../../runtime/src/stdlib/generated/v3/)、[C のヘッダー](../../runtime/native/include/reml/stdlib/v3/)、[C の実装](../../runtime/native/generated/v3/) | `cargo xtask stdlib-contract generate` と `cargo xtask stdlib-contract check` |
| [解析の宣言と試験入力](parse/api/README.md) | [公開宣言](parse/api/declarations.json)と[操作・試験の対応表](parse/api/surface-fixture-matrix.csv) | `cargo xtask parse-evidence generate` と `cargo xtask parse-evidence check` |
| [保守入力](api/README.md)、[公式プラグイン](../plugins/)、[実行プロファイル](../../runtime/profiles/README.md)、[担当パスの移管表](../../dev/stdlib_api/owner-paths.json) | [公開索引](../../docs/reference/stdlib-api/README.md) | `python3 dev/stdlib_api/generate_p70_stdlib_reference.py` と同コマンドの `--check` |

生成後は[実行結果の照合](../../dev/stdlib_api/README.md)に進みます。実機での動作やリソースの解放順は、対象の適合例や診断、所有権の試験で確認してください。
