# はじめる

[English](getting-started.md)

Apple Silicon の Mac で `reml` をビルドし、画面に `hello` と表示します。Linux と Windows の手順は[コンパイラの README](../../compiler/README.ja.md)にあります。 この開発版では Linux での動作は未検証です。

## 1. 開発環境を準備する

macOS 15 以降の SDK、Git、Homebrew を用意します。導入方法は [macOS の開発環境](../guides/tooling/macos-development-setup.md)を参照してください。

```bash
git clone https://github.com/reml-lang/reml.git
cd reml
```

すでにソースを取得している場合は、リポジトリのルートに移動します。次のスクリプトで Rust と LLVM などの依存ツールを導入し、現在のシェルに設定を読み込みます。

```bash
dev/toolchains/setup-macos-toolchain.sh --install
reml_env="$(dev/toolchains/setup-macos-toolchain.sh --env)" && eval "$reml_env"
```

## 2. コマンドをビルドする

まず、プログラムを解析するフロントエンドと、実行に使う CLI をビルドします。

```bash
cargo build --locked --manifest-path compiler/frontend/Cargo.toml --bin reml_frontend
cargo build --locked --manifest-path tools/reml/Cargo.toml --bin reml
export REML_FRONTEND="$PWD/compiler/frontend/target/debug/reml_frontend"
export PATH="$PWD/tools/reml/target/debug:$PATH"
```

ここでは Cargo の既定の出力先を使います。新しい端末では、リポジトリのルートで手順 1 の `--env` を含む行と上の二つの `export` を再実行してください。

## 3. プログラムを実行する

`-c` に短いプログラムを渡します。`mir` は、型検査を終えた中間表現を読み取って実行する方式です。

```bash
reml run --engine mir -c 'fn main() -> Int { let _ = println("hello"); 0 }'
```

`hello` と表示されれば成功です。次は[設定ファイルを読む例](../examples/parsing/settings_file/README.md)を実行します。

```bash
reml run --engine mir docs/examples/parsing/settings_file/main.reml
```

```text
theme: 文字列 dark
font_size: 整数 14
wrap: 真偽値 true
```

## 4. ネイティブコードで試す場合

事前コンパイル（AOT）を試すときは、C と Rust のランタイム、LLVM バックエンドもビルドします。

```bash
make -C runtime/native runtime CC="$CC"
cargo build --locked --manifest-path runtime/Cargo.toml
cargo build --locked --manifest-path compiler/backend/llvm/Cargo.toml --bin reml_backend
reml run --engine aot docs/examples/parsing/settings_file/main.reml
```

手順 3 と同じ結果を確認できます。ビルド時にメモリが足りない場合は、[並列数を抑える方法](../guides/tooling/macos-development-setup.md#5-ビルドと実行を確認する)を参照してください。

## 次に読む

- [コード例](../examples/README.ja.md)で、目的に合うプログラムを探す
- [CLI ガイド](../guides/tooling/reml-cli-current.ja.md)で、プロジェクトの実行や権限の指定を試す
- [現在の状況](status.ja.md)で、使える機能と制約を確認する
- [言語仕様書](../../spec/README.ja.md)で、構文や型の規則を調べる
