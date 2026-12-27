# Reml

[English](README.md) · [言語仕様書](spec/README.ja.md) · [コード例](docs/examples/README.ja.md) · [参加方針](CONTRIBUTING.ja.md)

Reml は、式を中心にプログラムを組み立てる、静的型付きの汎用プログラミング言語です。型の多くは推論され、入出力などの作用やリソースの所有権もコンパイル時に検査されます。標準ライブラリには、ファイル、通信、並列処理に加え、独自の文法を読み取るための構文解析の機能があります。

言語と API は開発中です。[現在の対応状況](docs/site/status.ja.md)を確認してください。言語規則は日本語の仕様書を基準にします。

## 最初のプログラム

開発版はソースからビルドします。以下の MIR の例では Apple Silicon の Mac に Rust stable、C のビルド環境と `lld` を用意します。[macOS の導入手順](docs/site/getting-started.ja.md)を参照してください。[Linux の手順](compiler/README.ja.md#linux-ローカルubuntu--linux-mintx86_64)はこの版では未検証です。

リポジトリのルートで、フロントエンドとコマンドラインツールをビルドします。以下は Cargo の既定の出力先を使う例です。

```sh
cargo build --locked --manifest-path compiler/frontend/Cargo.toml --bin reml_frontend
cargo build --locked --manifest-path tools/reml/Cargo.toml --bin reml
export REML_FRONTEND="$PWD/compiler/frontend/target/debug/reml_frontend"
export PATH="$PWD/tools/reml/target/debug:$PATH"
reml run --engine mir -c 'fn main() -> int { let _ = println("hello"); 0 }'
```

`hello` と表示され、終了値が 0 なら成功です。`CARGO_TARGET_DIR` を共通の出力先にしている場合、二つの実行ファイルはその下の `debug/` にあります。

次は[テンプレートの差し込み](docs/examples/parsing/template_expansion/README.ja.md)で、文章から名前を読み取って値に置き換える例を試せます。

```sh
reml run --engine mir docs/examples/parsing/template_expansion/main.reml
```

[CLI の使い方](docs/guides/tooling/reml-cli-current.ja.md) · [実行方式の選択](docs/reference/execution/README.ja.md) · [書籍](docs/books/README.md)

## リポジトリの構成

| 領域 | 内容 |
| --- | --- |
| [spec/](spec/README.ja.md) | 言語規則と規則別の適合例 |
| [compiler/](compiler/README.ja.md) | 構文解析、型検査、MIR、コード生成と実行方式の選択 |
| [runtime/](runtime/README.ja.md) | 実行時の値、ABI、ホストとプロファイル |
| [libraries/](libraries/README.ja.md) | 標準 API、パッケージ、ネイティブライブラリ |
| [tools/](tools/README.ja.md) | CLI、LSP、整形、IDE、バインディング生成 |
| [docs/](docs/README.ja.md) | 実務ガイド、作例、書籍、公式サイト |
| [tests/](tests/README.ja.md) | 処理系を横断する検査、実行例、期待値と性能計測 |
| [dev/](dev/README.ja.md) | 開発手順、検査、生成、配布 |

<a id="rust-workspace"></a>

## Rust ワークスペース

`cargo test --locked` は[既定のメンバー](Cargo.toml)を検査します。LLVM や音声・描画機器は不要です。Wasm 変換と E2E の実行器もルートのロックファイルを共有しますが、既定の試験には含まれません。

意味解析、フロントエンド、CLI、整形、言語サーバーなどは独立したクレートです。対象のマニフェストを指定して試験します。

```sh
cargo test --locked
cargo test --locked --manifest-path tools/fmt/Cargo.toml
```

日常の検査には Node.js 24 と Python 3 も用意し、`cargo xtask check` を実行します。詳しくは[開発手順](dev/README.ja.md)と[対象別の検査](dev/xtask/README.ja.md)を参照してください。

## 参加とライセンス

GitHub Issues は無効です。プルリクエストを作成できるのは共同作業者のみです。当面、外部からの不具合報告や変更の提案は受け付けていません。

[変更履歴](CHANGELOG.md) · [共同作業者向けガイド](CONTRIBUTING.ja.md) · [セキュリティ方針](SECURITY.ja.md)

Reml が提供する処理系、文書、書籍、作例、C ライブラリは [MIT](LICENSE-MIT) または [Apache-2.0](LICENSE-APACHE) のどちらかを選んで利用できます。[適用範囲](LICENSE)と[第三者の権利表示](THIRD_PARTY_LICENSES.md)も確認してください。
