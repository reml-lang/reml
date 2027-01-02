# Rust 依存物の表示文書

[移設試験](../tests/stage-macos.sh) では、開発機で同じロックファイルと Cargo キャッシュを使い、CLI と GUI の通常依存から表示文書を集める。実行時に Cargo やネットワークは使わない。

```sh
cargo xtask native-notices cli aarch64-apple-darwin "$W/cli-notices"
cargo xtask native-notices gui aarch64-apple-darwin "$W/gui-notices"
```

[収集処理](../../../dev/xtask/src/native_notices.rs) は CLI について `compiler/execution` の `orc-jit`、GUI について `runtime` の既定機能を選ぶ。対象のプラットフォームを指定して `cargo metadata --locked --offline` を実行し、直接・間接の通常依存をたどる。開発専用とビルド専用の辺、リポジトリ内のパス依存を除く。実際にリンクされたオブジェクトとの照合、生成コード、動的ライブラリと各ライブラリが内包する別の依存物は個別に確認する。

出力先は新しいディレクトリとする。`index.json` にはロックファイルの SHA-256、外部パッケージごとの取得元、版、Cargo.lock が指定するアーカイブの SHA-256、宣言されたライセンス、作者、表示文書とその SHA-256 を記録する。`missing` は文書が取得できなかったパッケージ。空でも内容の審査と配布可否の確認が残る。

## 補足文書

パッケージ直下の LICENSE、COPYING、NOTICE などと `license_file` で指定された文書を調べる。見つからなければ、[補足元一覧](supplements.json) の固定コミットと `.cargo_vcs_info.json` の一致を確認し、文書の SHA-256 を照合する。取得元の版が変わった場合は補足元を再確認する。文書は原文のまま保存する。

| 対象 | 取り扱い |
| --- | --- |
| objc2 系 | 5つのコミットで同じ [LICENSE.md](objc2/LICENSE.md) を確認。ライセンスの選択と Apple SDK 由来の部分を説明する文書で、MIT の条文と権利表示の確認が残る |
| Logos 系 | [LICENSE-MIT](logos/LICENSE-MIT) を収録 |
| Wasmtime 系 | 同じコミットの `wasmtime-47.0.3` 本体の LICENSE を参照。元リポジトリの文書と同じ Git blob `f9d81955f4bcb8f96a025e2ecc46f39ec536d465` を確認 |
| `wasi-preview1-component-adapter-provider-47.0.3` | 取得元のコミット記録を持たない。パッケージの取得元とライセンス宣言を確認し、ロックされたアーカイブの SHA-256 が指定値に一致したときだけ同じ版の Wasmtime の文書を添付する。`matched_by` は `archive_sha256` になる。内包するバイナリの由来は配布前に追加確認する |

C ライブラリの個別許諾は [反映台帳](../sync/README.md) で別に管理する。第三者の著作物に個別許諾を適用しない。

## Linux の OS 依存一覧

[移設の手順](../tests/README.md#linux-の移設試験) で `REML_DEBIAN_NOTICES=1` を選ぶと、実行物と同梱ライブラリごとに `ldd` の結果を記録する。同梱物は移設先からの相対パス、OS 提供物は解決後の絶対パス、SHA-256、パッケージ名、版、アーキテクチャ、ソースパッケージと版を記録し、Debian の各 `copyright` 文書とハッシュを保存する。未登録の OS ファイルや解決できない参照があると失敗する。

この記録は調査した端末の依存一覧である。静的リンク、実行時に追加で読み込むファイル、フォントなどは別途調べる。配布に使う版の利用条件、必要な表示、署名は個別に確認する。

## AccessKit C の Linux GNU arm64 用ソース

[検証用の構築](../../vendor/accesskit/linux-source.cmake) で展開したソースを指定する。Cargo のキャッシュと同じロックファイルを使える環境で一覧を作る。別の開発機で作成した場合は出力ディレクトリを移し、移設試験の `REML_ACCESSKIT_NOTICES` に指定する。

```sh
cargo xtask native-notices accesskit aarch64-unknown-linux-gnu "$W/ax-notices" \
  "$REML_GUI_ACCESSKIT_DIR/accesskit-c-99023c87eca49531a8e1efc4657e35779257a463"
```

通常依存の候補は88件。うち `accesskit`、`accesskit_consumer`、`accesskit_atspi_common`、`accesskit_unix` の4件には表示文書がない。[4件の元コミット](https://github.com/AccessKit/accesskit/tree/f3026222559c7f5f46d8f25cb7404de68eb149f0) の LICENSE-MIT、LICENSE-APACHE、LICENSE.chromium を AccessKit C 0.23.2 の同名ファイルと照合した。[補足文書](supplements.json) のコミットとハッシュが一致する場合に3件を補い、取得元を各パッケージの `supplements` に記録する。AccessKit C 自体の表示と依存物の表示を分ける。
