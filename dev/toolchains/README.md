# Reml ツールチェーン管理ガイド

## macOS ローカル開発

Apple Silicon では `setup-macos-toolchain.sh` で依存ツールの導入、環境変数の設定、MIR・AOT・LLVM JIT の実行確認ができます。[macOS 開発環境セットアップ](../../docs/guides/tooling/macos-development-setup.md)を参照してください。

## Linux ローカル開発

`setup-linux-toolchain.sh`をsourceすると、Linux上のRust/LLVM 19開発環境を
設定できます。`build-linux-compiler.sh`はruntime/frontend/backend/public CLIを
ビルドし、MIR・AOT・LLVM JITの実行結果を検証します。
依存導入と使用例は[compilerのLinux手順](../../compiler/README.ja.md#linux-ローカルubuntu--linux-mintx86_64)を参照してください。

## Windows x64

[Windows の開発環境](../ci/README-Windows.md)を準備し、[ビルドと配布配置の検査](../release/README.md#windows-x64)を実行します。配布先から確認する例は [Windows 版の利用手順](windows-package-README.md)にあります。

## macOS → Linux クロスコンパイル

このディレクトリでは、macOS から Linux x86_64 向けにクロスコンパイルするためのツールチェーンを管理します。

## ディレクトリ構成（初期状態）
- `cache/` — sysroot など大容量アーカイブの配置先（Git 管理対象外）。既定アーカイブは `debian-bookworm-x86_64.tar.zst`。
- `x86_64-unknown-linux-gnu/` — `scripts/toolchain/prepare-linux-x86_64.sh` 実行後に生成されるツールチェーン本体（`bin/`, `sysroot/`, `env.sh` など）。
- `versions.toml` — Homebrew パッケージとアーカイブのバージョン・ハッシュを記録するメタデータ。

## 準備スクリプトの使い方
1. Homebrew 依存を確認  
   ```bash
   scripts/toolchain/prepare-linux-x86_64.sh --dry-run
   ```
2. 本構築を実行（Homebrew 依存を使う場合）  
   ```bash
   scripts/toolchain/prepare-linux-x86_64.sh --cache
   ```
   - `cache/` にアーカイブが存在しない場合はエラーになります。事前に社内共有のストレージから取得するか、`--archive <PATH>` で明示指定してください。
   - Homebrew を使用せず既存の LLVM/LLD を使う場合は `--no-brew` を指定し、以下の環境変数でパスを指示します。
     ```bash
     LLVM_PREFIX_OVERRIDE=/opt/homebrew/opt/llvm@18 \
     LLD_PREFIX_OVERRIDE=/opt/homebrew/opt/lld \
     BINUTILS_PREFIX_OVERRIDE=/opt/homebrew/opt/binutils \
     scripts/toolchain/prepare-linux-x86_64.sh --no-brew --cache
     ```
     `binutils` が無い場合は `BINUTILS_PREFIX_OVERRIDE` を省略できます（ラッパ生成がスキップされます）。
3. 生成物の確認  
   - `x86_64-unknown-linux-gnu/env.sh` が生成され、`PATH` などの環境変数が定義されていること。
   - `x86_64-unknown-linux-gnu/.stamp-prepared` が更新され、構築時刻と使用ソース（cache / archive）が記録されていること。

## サンプルバイナリの生成
- Reml コンパイラとクロスツールチェーンが準備できたら、`scripts/toolchain/build-linux-sample.sh` を実行すると `dev/toolchains/examples/hello-linux`（ELF）と同名の `.ll` を自動生成できます。
- ランタイムを同時にクロスビルドしたい場合は `--build-runtime` を付与してください（sysroot に glibc のヘッダが必要です）。
- 出力された ELF は macOS 上では実行できないため、`scripts/cross/run-linux-qemu.sh` などで QEMU 経由のスモークテストを行ってください。

## バージョンとハッシュの管理
- `versions.toml` に記載された値は、Homebrew 依存のリビジョンや sysroot アーカイブのハッシュを追跡する基準です。更新時はバージョンとハッシュの差分を合わせて確認します。
- sysroot アーカイブのハッシュは `dev/toolchains/checksums.txt` と同期させ、`shasum -a 256 --check` で検証できる状態を維持してください。
- QEMU 実行によるメトリクス更新は `scripts/cross/run-linux-qemu.sh --metrics dev/toolchains/metrics.jsonl` を使用し、`docs/guides/tooling/audit-metrics.md` へ転記します。

## トラブルシューティング
- **ツールが見つからない場合**: `env.sh` を `source` しているか確認し、Homebrew の prefix が `versions.toml` の記載と一致しているかを照合します。
- **sysroot の整合性エラー**: `versions.toml` に記載された `sha256` が最新か確認し、差異があればキャッシュを更新して再実行します。
- **QEMU 実行に失敗する場合**: `scripts/cross/run-linux-qemu.sh --dump-env` で設定値を確認し、ライブラリパスが `sysroot/lib`, `sysroot/lib64` を指しているか検証してください。

## 関連資料
- `scripts/toolchain/prepare-linux-x86_64.sh`
- `scripts/cross/run-linux-qemu.sh`
