# Reml ランタイム

[English](README.md)

ランタイムは実行時の値、メモリの所有権、外部との通信を管理します。Rust と C の間で値を渡すときは、呼び出しの向きと、誰が値を解放するかを確認してください。

## 構成と呼出し方向

- [src](src/lib.rs) は `reml_runtime` の入口です。標準 API の実装を組み込み、C ABI の型とシンボルを公開します。
- [core](core/README.md) は実行基盤と FFI が共有する値・演算を定めます。単独の試験ではネイティブライブラリをリンクしません。
- [native](native/README.md) は C 実装、公開ヘッダーとその試験です。[build.rs](build.rs) と Make、CMake から利用します。
- [ffi](ffi/README.md) は Rust から C ランタイムを呼び出す独立クレート `reml_runtime_ffi` です。
- [abi/wit](abi/wit/) は WebAssembly コンポーネントの境界を定めます。[wasm](wasm/) に C の支援コードと観測用の Rust クレートを置きます。
- [hosts/adapter](hosts/adapter/README.md) は環境変数、ファイル、ネットワークなどのホスト操作を扱います。
- [profiles](profiles/README.md) には実行プロファイルごとの契約と実装を置きます。[音声](profiles/audio/README.md) は入出力機器なしで動作を検証できます。
- [third_party](third_party/README.md) に依存パッケージのローカル版と、現在のビルドで使う版との違いを記録します。
- `examples/`、`benches/`、`tests/` には実行例、ベンチマーク、結合試験を置きます。

`src/ffi/` はランタイム本体が外部に公開する API です。逆に、独立クレートの `ffi/` は Rust から C を呼び出します。`src/native/` は `std.interop.native` の組み込み処理と監査を、`native/` は C ランタイムを担当します。

## ビルドと試験

リポジトリのルートで実行します。[既定の機能](Cargo.toml)は `iter_ffi_exports` です。`metrics` を有効にすると一部の ABI 試験が対象外になるため、両方の構成を確認します。

```sh
cargo build --locked --manifest-path runtime/Cargo.toml
cargo test --locked --manifest-path runtime/Cargo.toml -- --test-threads=1
cargo test --locked --manifest-path runtime/Cargo.toml --features metrics --lib -- --test-threads=1
cargo xtask structure-check
```

CMake が以前のソースの場所を参照している場合は、[作業領域の設定](../dev/storage/README.md)に従い、`CARGO_TARGET_DIR` と `CARGO_BUILD_BUILD_DIR` に新しい出力先を指定して再試行してください。

## 標準 API との境界

[標準ライブラリ](../libraries/std/README.ja.md)が宣言、合成、変換、計算を担当します。ランタイムは[実行状態とスケジューラ](src/runtime/)、[ABI と所有権](src/stdlib/)、[ファイル操作](hosts/io/src/)、[プロファイルの権限](profiles/README.md)を管理します。

- 外部の Rust ソースを組み込むときは[ソース一覧](rust-sources.txt)にルートからの相対パスを追加します。契約の生成、ABI シンボルの重複検査、JIT の定義元の確認で使います。試験用のコピーや宣言は除きます。
- `native/generated/` と `native/include/reml/stdlib/v3/` は契約から生成し、Git で管理します。一時的なビルド出力は `native/build*` に置きます。

## C ABI を変更するとき

[公開窓口](src/lib.rs)には共通の型、定数、宣言と再エクスポートを置きます。既存の公開名、署名、型、機能フラグの条件を保ち、実装は以下のモジュールに追加します。ランタイムからフロントエンド、バックエンド、インタプリタ、実行エンジンへの通常の依存やビルド時の依存は避けてください。

| 処理 | 実装 | 確認すること |
| --- | --- | --- |
| 値の検査と権限 | [inspect_abi](src/inspect_abi.rs)、[schema_abi](src/schema_abi.rs)、[capability_abi_decode](src/capability_abi_decode.rs)、[runtime_bridge_abi](src/runtime_bridge_abi.rs) | ハンドルの登録、データの変換、権限の判定を分けます。 |
| ネイティブ値 | [native_value_ownership](src/native_value_ownership.rs)、[native_value_access](src/native_value_access.rs)、[native_value_codec](src/native_value_codec.rs) | 参照の保持と解放、フィールドの参照、バイト列への変換を分けます。 |
| 文字列、数値、コレクション | [text_conversion_abi](src/text_conversion_abi.rs)、[text_bytes_abi](src/text_bytes_abi.rs)、[lowering_scalar_abi](src/lowering_scalar_abi.rs)、[collections_iter_owner](src/collections_iter_owner.rs) | 反復子と非公開の状態を解放する順序を維持します。 |
| 診断と監査 | [diagnostic_payload_abi](src/diagnostic_payload_abi.rs)、[audit_context_abi](src/audit_context_abi.rs)、[diagnostics](src/diagnostics/mod.rs)、[diagnostics_fallback](src/diagnostics/diagnostic_api.rs) | イベントの記録と診断の構築を分け、両方の機能構成で試験します。 |
| システム、入出力、並行処理 | `src/*_abi.rs` | タスク、プロセス、ストリームはホスト側で管理します。 |
| 試験 | [runtime_tests](src/runtime_tests/)、各モジュールの単体試験 | 所有権、解放、拒否時の挙動を確認します。 |

## std.parse と FFI

[ライブラリの実装と試験](../libraries/std/parse/README.md)で、合成・回復・実行計画の担当を確認します。実行基盤は [FFI とハンドル](src/parse/ffi.rs) と [計測結果のファイル出力](hosts/io/src/parse_profile.rs)を担当します。公開型は [従来の Rust モジュール](src/parse/mod.rs)から利用できます。

[FFI の入口](src/parse/ffi.rs)では公開パス、型の配置、公開シンボル、拒否やパニックの条件を維持します。非公開の実装は次のモジュールに置きます。

| 処理 | 実装 | 確認すること |
| --- | --- | --- |
| ハンドル | [parser_handles](src/parse/ffi/parser_handles.rs)、[registered_handles](src/parse/ffi/registered_handles.rs) | 登録先と所有者を区別し、最後の所有者が実行計画を解放します。 |
| 実行計画 | [runtime_plans](src/parse/ffi/runtime_plans.rs)、[runtime_plan_execution](src/parse/ffi/runtime_plan_execution.rs) | 登録時に識別子を管理し、実行時に入力と上限を確認します。 |
| コールバック | [callback_carriers](src/parse/ffi/callback_carriers.rs)、[callback_host](src/parse/ffi/callback_host.rs)、[plan_value_projection](src/parse/ffi/plan_value_projection.rs) | 呼び出しと後始末の順序、出力型の検査を保ちます。 |
| 結果と診断 | [result_ownership](src/parse/ffi/result_ownership.rs)、[error_ownership](src/parse/ffi/error_ownership.rs)、[span_codec](src/parse/ffi/span_codec.rs)、[result_records](src/parse/ffi/result_records.rs) | 結果と診断の所有権、位置の変換、レコードの構築を分けます。 |
| 設定と入力 | [run_config](src/parse/ffi/run_config.rs)、[config_profiles](src/parse/ffi/config_profiles.rs)、[lexer_output](src/parse/ffi/lexer_output.rs)、[stream_runtime](src/parse/ffi/stream_runtime.rs) | 字句解析のキャッシュとストリームの状態を個別に管理します。 |
| パーサーの構築と実行 | `*_parsers.rs`、[operator_builder](src/parse/ffi/operator_builder.rs)、[recursive_parser](src/parse/ffi/recursive_parser.rs)、`*_runner.rs` | 入力順、確定の時点、戻り値の所有権を維持します。 |
| 試験 | 各担当の `*_tests.rs`、[FFI公開試験](ffi/tests/)、[runtime試験](tests/) | 共有する登録表を使う試験は直列で実行します。 |

`cargo xtask structure-check` で実装の配置と依存関係を検査します。FFI には必要な値、コールバック、設定だけを渡し、他のクレートから非公開の実装を直接取り込まないでください。
