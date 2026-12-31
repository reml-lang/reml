# Reml の開発と検証

[English](README.md)

初めて開発する場合は、[環境の準備とビルド](../compiler/README.ja.md)から始めてください。[再現手順](guide/reorganization/reproduce.md)には、新しく取得したソースからサイトや配布物を作る方法もあります。出力先を変えるときは[作業領域の設定](storage/README.md)を確認してください。

## 変更に合った検査を選ぶ

リポジトリのルートで実行します。実装を変更したら基本検査と対象分野の試験を、共有前には[ローカル検査](ci/README.ja.md)を実行してください。

| 目的 | 実行するコマンド |
| --- | --- |
| [共有前の検査](ci/README.ja.md) | `bash dev/ci/check-local.sh review`、`bash dev/ci/check-local.sh --help` |
| [基本検査](xtask/README.ja.md) | `cargo xtask check` |
| [変更箇所に関係する試験](xtask/README.ja.md#select-tests) | `cargo xtask test changed`、`cargo xtask test all` |
| 規則と適合例、標準ライブラリ | `cargo xtask test spec/effects`、`cargo xtask test libraries/std/parse` |
| 方式間の比較と配布 | `cargo xtask test tests/parity`、`cargo xtask distribution check` |
| 文書・書籍・サイト | `cargo xtask docs check`、`cargo xtask docs build` |
| コンパイラの依存関係、[標準ライブラリの層](../libraries/std/layers.md)、試験入力の配置 | `cargo xtask structure-check` |
| 標準ライブラリの宣言、実装と生成物 | `cargo xtask stdlib-contract check` |
| [std.parse の確認済み操作](../libraries/std/parse/api/README.md) | `cargo xtask parse-evidence check` |
| ネイティブライブラリと出典 | `cargo xtask native-sources check` |

詳しい手順は[標準ライブラリの保守](../libraries/std/maintenance.md)、[ネイティブ AOT の検証](ci/native-aot/README.md)、[LLVM と MLIR の比較](xtask/mlir/README.md)、[公式サイトの生成](../docs/site/generator/README.ja.md)を参照してください。

## 試験の入力を置く場所

- 言語規則の適合例は [`spec/<分野>/cases/`](../spec/README.ja.md#言語規則の適合例) に置きます。
- 特定の処理系に依存する入力は、その実装の `tests/fixtures/` に置きます。
- 複数の機能や実行方式を組み合わせる試験は [`tests/`](../tests/README.ja.md) に置きます。

生成や試験に必要な入力と判断の根拠は本体に残します。過去の作業を再開するときは[引き継ぎ](guide/maintenance.md)を参照してください。
