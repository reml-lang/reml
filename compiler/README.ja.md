# Reml コンパイラ

[English](README.md)

Reml のプログラムを試すには[はじめる](../docs/site/getting-started.ja.md)を参照してください。ここではコンパイラを変更する人向けに、ソースを読み込んでから実行するまでの流れと、開発環境の準備を説明します。

## ソースから実行まで

| 処理 | 実装 |
| --- | --- |
| ソースを読み込む | [フロントエンド](frontend/README.md)が入力と出力を管理し、[構文解析](syntax/README.ja.md)が構文木と IDE 用の索引を作ります。 |
| プログラムを検査する | [意味解析](analysis/README.ja.md)が名前を解決し、型、効果、所有権を検査して、型付きの[中間表現（MIR）](mir/README.md)に変換します。 |
| 実行方式を選ぶ | [CLI](../tools/reml/README.ja.md)から要求を受けた[ドライバー](driver/README.md)が、ターゲットと実行条件を確認します。 |
| 実行する | [実行エンジン](execution/README.md)が [MIR インタプリタ](interpreter/README.md)や[バックエンド](backend/README.md)を使って実行します。[Wasm](backend/wasm/README.md) への変換にも対応します。 |

複数の層で使うデータ形式は[共有契約](contracts/ownership.md)、文字の表現は [text-core](text-core/README.md)、実行時の値と演算は[ランタイムの共通部分](../runtime/core/README.md)で定義します。`match` の正規表現パターンは [pattern-table](pattern-table/README.md) で表に変換し、すべての実行方式で同じ表を使います。`std.parse` は実行方式をまたいで[同じ実行計画](../libraries/std/parse/plan/README.md)を使います。

## 試験を選ぶ

Rust stable を用意し、リポジトリのルートから実行します。最初のコマンドは[ワークスペースの既定の範囲](../README.ja.md#rust-workspace)を検査します。意味解析とフロントエンドは個別に試験します。

```sh
cargo test --locked
cargo xtask test compiler/analysis
cargo test --locked --manifest-path compiler/frontend/Cargo.toml
cargo xtask structure-check
```

実行方式を比較するには、以下の手順で対象 OS のツールを用意し、[CLI とランタイムの検査](../tools/reml/README.ja.md)に進んでください。

## macOS ローカル（Apple Silicon）

Xcode または Command Line Tools の macOS SDK と Homebrew を用意します。初回は `--install` で Rust、LLVM/Clang 19、LLD、CMake、Ninja を導入します。導入済みの環境は `--check` で確認できます。

```bash
dev/toolchains/setup-macos-toolchain.sh --install
reml_env="$(dev/toolchains/setup-macos-toolchain.sh --env)" && eval "$reml_env"
dev/toolchains/setup-macos-toolchain.sh --smoke
```

`--smoke` はコンパイラをビルドし、MIR、AOT、LLVM JIT で実行します。新しいシェルでは `--env` の行を再実行してください。[Cargo の設定](../.cargo/config.toml)で使う `ld64.lld` の準備は [macOS の開発環境](../docs/guides/tooling/macos-development-setup.md)で説明しています。

## Linux ローカル（Ubuntu / Linux Mint、x86_64）

Rust stable、rustfmt、Clippy を用意します。Ubuntu 24.04 と Linux Mint 22 系では、以下のコマンドで依存パッケージを導入できます。

```bash
sudo apt-get update
sudo apt-get install -y build-essential clang-19 llvm-19-dev lld-19 \
  cmake ninja-build python3
```

続けて Bash で LLVM 19 の環境を設定し、ランタイム、フロントエンド、バックエンド、CLI をビルドします。

```bash
source dev/toolchains/setup-linux-toolchain.sh
bash dev/toolchains/build-linux-compiler.sh
```

MIR、AOT、LLVM JIT の検査結果は `reports/linux-bootstrap/` に保存されます。

## Windows x64（MSVC）

Windows 11 x64、Rust の `x86_64-pc-windows-msvc`、Visual Studio 2022、LLVM 19.1.x、CMake、Ninja を用意します。PowerShell 7 で環境を確認してからビルドします。

```powershell
. .\dev\toolchains\setup-windows-toolchain.ps1 -NoCheck
.\dev\toolchains\check-windows-bootstrap-env.ps1 -FailOnMissing
.\dev\toolchains\build-windows-compiler.ps1
```

最後のスクリプトが MIR、AOT、ORC JIT の動作を確認します。配布用の配置を試すには [package-windows-compiler.ps1](../dev/toolchains/package-windows-compiler.ps1) を使います。

## ネイティブ AOT の構成

`reml build` と `reml run --engine aot` は既定で LLVM と各 OS 標準のリンク設定を使います。`--backend` で LLVM、QBE、Cranelift を、`--linker` で既定のリンカ、LLD、mold を選べます。

- [代替バックエンドとリンカの対応範囲](execution/reference/execution-modes.md#cli-で選ぶ代替ネイティブ-aot)で、対象 OS と必要なツールを確認してください。QBE とアセンブラの場所は `REML_QBE` と `REML_LLVM_MC` で指定できます。
- LLVM の既定の経路は `--llvm-route direct` です。[実験的な MLIR 経由の変換](backend/llvm/decisions/mlir-support.md)は `--llvm-route mlir` で選択できます。[比較手順](../dev/xtask/mlir/README.md)で出力を照合します。
- 別の環境で配布物を試すには[ネイティブ AOT の検証手順](../dev/ci/native-aot/README.md)を参照してください。
