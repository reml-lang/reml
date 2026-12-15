# macOS クリーンインストール後の Reml 開発環境セットアップ

Apple Silicon の Mac で、macOS 15 以降の新規環境から Reml の開発を再開する手順です。ターミナルはネイティブの arm64 で起動します。Git、Rust、LLVM、C ランタイムを準備し、public CLI の MIR・AOT・LLVM JIT で同じサンプルを実行します。

## 1. 初期化前に確認するもの

- バックアップには `.git` を含むチェックアウト全体を残します。`git status --short --branch` で未コミットの変更と未追跡ファイルを確認します。このガイドとスクリプトもバックアップに含めます。
- Git のユーザー設定、GitHub への接続方法、利用しているローカル設定を控えます。該当する場合は `~/.gitconfig`、`~/.cargo/config.toml`、`.envrc`、IDE の `.reml/ide/run-configurations.json` を確認します。認証情報はリポジトリの外で管理します。
- `target/`、`runtime/native/build/`、`node_modules/` は再生成できます。`target` が外部ディスクへのリンクの場合は `ls -ld compiler/*/target compiler/backend/llvm/target dev/xtask/target` でリンク先を確認します。外部ディスクを使い続ける場合は復元先でもリンク先が有効になるようにし、内蔵ディスクに戻す場合は復元したリンクを外してからビルドします。リンク先の成果物は別途管理します。

## 2. Command Line Tools と Homebrew を導入する

ターミナルで次を実行し、macOS のダイアログで Command Line Tools のインストールを完了します。すでに Xcode を選択済みで macOS SDK を取得できる場合は確認のコマンドから実行できます。 [Apple のインストール手順](https://developer.apple.com/documentation/xcode/installing-the-command-line-tools)

```sh
xcode-select --install
```

```sh
uname -m
xcode-select -p
xcrun --sdk macosx --show-sdk-path
xcrun --sdk macosx --show-sdk-version
git --version
```

`uname -m` は `arm64`、`xcrun` は macOS 15 以降の SDK のパスとバージョンを返します。次に公式インストーラーで Homebrew を導入し、インストーラーが表示する `Next steps` に従ってログインシェルに `brew shellenv` を設定します。 [Homebrew の導入手順](https://brew.sh/)

```sh
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"
eval "$(/opt/homebrew/bin/brew shellenv)"
brew --prefix
```

## 3. リポジトリを用意する

作業用のディレクトリで、次のコマンドを実行します。バックアップから復元する場合は、クローンを省き、復元先を開いてください。

```sh
git clone https://github.com/reml-lang/reml.git
```

選んだチェックアウトを開き、ブランチとリモートを確認します。

```sh
cd reml
git status --short --branch
git log -1 --oneline
git remote -v
```

Git のユーザー設定を復元していない場合は、コミット前に `git config --global user.name "名前"` と `git config --global user.email "メールアドレス"` を設定します。GitHub への認証が必要な場合は、リモートの URL に合わせて認証を復元します。 [GitHub の認証設定](https://docs.github.com/ja/get-started/git-basics/caching-your-github-credentials-in-git)

以降はリポジトリルートで実行します。

## 4. 開発ツールを導入する

[macOS セットアップスクリプト](../../../dev/toolchains/setup-macos-toolchain.sh)で、Homebrew の `llvm@19`、`lld@21`、`cmake`、`ninja`、`pcre2` を導入します。Rust は公式の rustup から stable と `rustfmt`・`clippy` を導入します。 [LLVM 19](https://formulae.brew.sh/formula/llvm@19)・[LLD 21](https://formulae.brew.sh/formula/lld@21)・[Rust の導入手順](https://rust-lang.org/tools/install/)

```sh
dev/toolchains/setup-macos-toolchain.sh --install
```

パッケージ導入とバージョンの確認が完了するまで待ちます。インストール中に中断した場合は同じコマンドを再実行できます。導入済みのツールを確認するには `--check` を使います。

```sh
dev/toolchains/setup-macos-toolchain.sh --check
```

普段使うターミナルで `cargo` や `make`、`reml` を直接実行する場合は、端末を開くたびに次の一行を実行します。`PATH`、`LLVM_CONFIG`、`CC`、`CXX`、`PCRE2_PREFIX`、`SDKROOT` が現在のシェルに設定されます。C ランタイムには Apple Clang、ORC ブリッジには Homebrew の Clang++ を使います。

```sh
reml_env="$(dev/toolchains/setup-macos-toolchain.sh --env)" && eval "$reml_env"
```

## 5. ビルドと実行を確認する

スクリプトが native C ランタイム、Rust ランタイム、フロントエンド、LLVM バックエンド、ORC JIT 対応の `reml` と executor をビルドします。初回は Cargo の依存取得とコンパイルに時間がかかります。

```sh
dev/toolchains/setup-macos-toolchain.sh --smoke
```

`mir`、`aot`、`llvm_jit` の 3 行に `OK (reml-jit-stdout)` と表示されれば、コンパイラとランタイムを使って実行できています。ビルドでメモリが不足する場合は、`CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CMAKE_BUILD_PARALLEL_LEVEL=2` をコマンドの前に付けて再実行します。

2026-11-27 に macOS 15.6.1（arm64）、Xcode の SDK 26.2、LLVM 19.1.7、LLD 21.1.8 で確認しました。空の Rust・Cargo 領域から Rust 1.100.0 を導入し、依存取得、ビルド、3 方式の実行まで通過しました。

`--env` を読み込んだシェルで、作業対象に応じてテストや整形・lint を実行できます。

```sh
cargo test --locked --manifest-path compiler/frontend/Cargo.toml
cargo test --locked --manifest-path runtime/Cargo.toml
cargo fmt --manifest-path compiler/frontend/Cargo.toml --check
cargo clippy --locked --manifest-path compiler/frontend/Cargo.toml
```

構文と契約はルートの `cargo test --locked` で検査できます。独立クレートのビルドには `--manifest-path` を使います。ビルド後はリポジトリルートで成果物整理を手動で実行します。`cargo-sweep` が未導入の場合は `cargo clean` が使われるため、試しに起動した `reml` なども削除対象になり得ます。先に dry-run で対象を確認してください。 [成果物整理の詳細](../../../dev/xtask/README.md)

```sh
cargo xtask clean-artifacts --dry-run
```

整理対象を確認したら、次を実行します。

```sh
cargo xtask clean-artifacts
```

### MLIR の実験経路を確認する場合

Apple Silicon のネイティブ AOT では、直接 LLVM を既定のまま `--llvm-route mlir` を指定できます。MLIR を使うときにだけ LLVM 19 と同じ版の変換ツールを準備します。

```sh
eval "$(dev/toolchains/setup-macos-toolchain.sh --env)"
export REML_MLIR_OPT="$(brew --prefix llvm@19)/bin/mlir-opt"
export REML_MLIR_TRANSLATE="$(brew --prefix llvm@19)/bin/mlir-translate"
"$REML_MLIR_OPT" --version
"$REML_MLIR_TRANSLATE" --version
tools/reml/target/debug/reml run --llvm-route mlir tests/examples/execution/mlir_branch_call.reml
```

標準出力は `then`、`else` の2行で終了値は42です。追加の最適化を試すには `--mlir-passes optimize` を指定します。直接 LLVM に戻すには `--llvm-route direct` を指定するか経路指定を省きます。未対応の入力と変換ツールの不足は診断で停止します。[対応範囲](../../../compiler/backend/llvm/decisions/mlir-support.md)と[配布配置での比較手順](../../../dev/xtask/mlir/README.md)を参照してください。

## 用途に応じて追加するツール

- **Wasm サンプル**は `brew install jq` で JSON 検証ツールを導入し、`dev/examples/run_wasm_examples.sh` を実行します。 [WebAssembly ガイド](../compiler/webassembly.md)
- **ドキュメント検査、Wasm の JavaScript 連携、Reml IDE**には Node.js と npm を使います。Homebrew で `brew install node@24` を実行し、`export PATH="$(brew --prefix node@24)/bin:$PATH"` で有効にします。IDE の依存は `npm ci --prefix tools/ide/desktop` で導入できます。 [Homebrew の Node.js 24](https://formulae.brew.sh/formula/node@24)・[Reml IDE の起動手順](../../../tools/ide/desktop/README.md#想定コマンド)
- **C ヘッダーからのバインディング生成**に使うツールは `cargo install --locked --path tools/bindgen` で導入できます。 [reml-bindgen の使い方](../../../tools/bindgen/README.md)
- **古い Cargo 成果物の掃除**には `cargo install --locked cargo-sweep` で `cargo-sweep` を導入できます。導入後は `cargo xtask clean-artifacts` が古い成果物の選別に使います。 [成果物整理の詳細](../../../dev/xtask/README.md)

## うまくいかないとき

| 症状 | 確認する場所 |
| --- | --- |
| macOS SDK が見つからない、または 15 未満 | Command Line Tools のインストールや「ソフトウェアアップデート」での更新を確認します。フル Xcode を使う場合は Xcode の設定にある Locations でそのツールチェーンを選択します。 |
| `llvm-config` が 19.1.x 以外、または `ld64.lld` が見つからない | `--env` を読み込み直し、`command -v llvm-config` と `command -v ld64.lld` を確認します。古いシェル設定の `PATH` や `RUSTFLAGS` が影響している場合は設定を見直します。 |
| `pcre2.h` や `-lpcre2-8` が見つからない | `brew --prefix pcre2` を確認し、`--env` で `PCRE2_PREFIX` を設定します。復元した `CMAKE_PREFIX_PATH` が別の環境を指している場合は修正します。 |
| `target` に書き込めない、またはスモーク後に `reml` が見つからない | 外部ディスクのマウント状態と `target` のリンク先を確認します。`CARGO_TARGET_DIR` で出力先を指定した場合、`reml` はその配下の `debug/reml` にあります。成果物を整理した後は必要に応じて再ビルドします。 |
| `rustc` のバージョンが依存クレートの要件を満たさない | `rustup show active-toolchain` で `RUSTUP_TOOLCHAIN` やディレクトリの override を確認し、`--install` で stable を更新します。 |
