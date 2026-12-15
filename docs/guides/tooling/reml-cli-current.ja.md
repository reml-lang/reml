# reml コマンドの使い方

[English](reml-cli-current.md)

[はじめる](../../site/getting-started.ja.md)で `reml` を用意し、リポジトリのルートで次の例を試してください。プログラムを実行するには `reml run` を使います。

<a id="sourceの実行"></a>

## コードを実行する

短いプログラムは `-c` または `--code` で渡せます。Bash、Zsh、PowerShell では、コード全体を一重引用符で囲みます。

```sh
reml run --engine mir -c 'fn main() -> Int { let _ = println("hello"); 0 }'
```

`--` より後の引数はプログラムに渡ります。コマンドラインはシェルの履歴などに残るため、秘密情報を直接書かないでください。診断ではこの入力を `<command-line>` と表示します。

ファイルを実行するには、パスを指定します。

```sh
reml run --engine mir docs/examples/parsing/settings_file/main.reml
```

実行方式を選ぶときは、まず使えるエンジンを確認します。`mir` は中間表現を解釈し、`aot` はネイティブコードを生成してから実行します。`llvm_jit` には ORC JIT に対応したビルドと `--capability jit` が必要です。

```sh
reml engine inspect --output json
```

利用できない場合は `unavailable_reason` を確認してください。[実行方式と条件](../../../compiler/execution/reference/execution-modes.md)に、エンジンごとの要件と終了状態を記載しています。

## プロジェクトを作成する

`new` の `--dry-run` は、実際にファイルを作る前に生成内容を確認するための指定です。空いている名前を選び、確認後に `--dry-run` を外します。

```sh
reml new ./demo --template minimal --dry-run --output json
reml new ./demo --template minimal
reml run --engine mir ./demo
```

`reml.toml` があるディレクトリは `run` と `build` に渡せます。AOT の準備が済んでいれば、次の二つを使い分けられます。

```sh
reml run --engine aot ./demo
reml build --engine aot ./demo
```

### 複数のファイルを使う

`reml.toml` の `entry` は起動ファイル、`source_root` はソースを探す範囲です。どちらも `reml.toml` からの相対パスです。

```toml
[build]
entry = "src/bin/main.reml"
source_root = "src"
```

この設定では `src/bin/main.reml` と一緒に `src/helpers.reml` も読み込みます。`source_root` の既定値は `src` です。プロジェクト直下から探すときは `"."` を指定します。隠しディレクトリ、`build`、`target`、`node_modules` は探索しません。

複数ファイルを使う場合は、各ファイルに `module app.math` のような宣言が必要です。名前は大文字と小文字を区別します。起動ファイルが探索範囲に含まれているか、宣言名が重複していないかも確認してください。

## ファイルへのアクセスを許可する

MIR で `std.io.read_text` や `write_text` を呼ぶ場合は、実行時にファイルへのアクセスを許可します。

```sh
reml run --engine mir --capability filesystem ./demo
```

許可がない場合は、ファイルに触れる前に `execution.capability.denied` で終了します。テキストの読み書きと、ディレクトリ操作やファイル監視などの対応範囲は異なります。

## 利用できるコマンドを調べる

```sh
reml --help
reml --version
reml commands inspect --output json
reml completion bash
```

`stage` は各コマンドの提供段階です。`experimental` は仕様が変わる可能性があります。`planned` と `deferred` はヘルプに載っていても未提供です。

- [エディターとの連携](../lsp/lsp-integration.md)には `reml lsp --stdio` を使います。
- [設計の検査と計測](program-design-evidence.md)では `reml architecture check`、`reml measure`、`reml release verify` を使います。最後のコマンドは検証記録を判定するだけで、配布や公開は行いません。
- [ツールチェーン](../../../tools/reference/developer-toolchain.md#取得検証更新コマンド)と[パッケージの公開](../../../tools/reml/reference/registry-distribution.md#公開と版の管理)には、それぞれ取得元や権限の条件があります。
