# cargo xtask で開発作業を行う

[English](README.md)

基本検査は `cargo xtask check` です。特定の分野だけを確認するには `cargo xtask test` に対象を指定します。リポジトリのルートで実行してください。

通常の検査には Rust stable、Node.js 24、Python 3 が必要です。出力先を変更するときは[作業領域の設定](../storage/README.md)を確認してください。

## 検査を選ぶ

| コマンド | 実行する検査 |
| --- | --- |
| `cargo xtask check-local-info` | 追跡ファイル、追加予定のファイル、リンク先の表記に含まれる個人のパス、ボリューム識別値、導入キャッシュ |
| `cargo xtask check` | 端末固有の情報、構造、禁止した依存、文書リンク、規則と入力の対応、公開例、書籍同期、ルート既定試験 |
| `cargo xtask test spec/effects` | [制御分野](../../spec/control/cases/README.ja.md)のうち効果の規則に属する受理・拒否と旧 ID |
| `cargo xtask test spec/control` | 同分野全体。失敗伝播と後始末の順序も実行 |
| `cargo xtask test libraries/std/parse` | 宣言と実行証跡の対応、計画、公開条件、補完、正負の型検査。任意のランタイム全試験は `REML_PARSE_RUNTIME=1` で追加 |
| `cargo xtask test compiler/analysis`、`cargo xtask test tools/fmt`、`cargo xtask test tools/lsp` | 各クレートの単独試験 |
| `cargo xtask test tests/compatibility/documents`、`cargo xtask test compiler/frontend/tests/regression/documents` | 文書由来の旧 ID と診断・互換表記 |
| `cargo xtask test tests/parity` | MIR と AOT の比較。任意の JIT は `REML_PARITY_JIT=1` で必須化 |
| `cargo xtask distribution check` | ソースの外に配置した CLI、デバッガ、LLVM と MLIR の比較と再判定 |
| `cargo xtask docs check` | 文書・作例・書籍の検査と検査自体の単体試験。Pandoc が必要 |
| `cargo xtask docs build` | `npm ci --prefix docs/site/generator` で準備した公式サイトの生成と出力検査 |
| `cargo xtask docs test` | 公開例の出力と書籍の実行可能な例を CLI で照合。[配布物の準備](../guide/reorganization/reproduce.md)を先に行う |

適合例は `spec/control` のほか `spec/source`、`spec/grammar`、`spec/values`、`spec/boundaries`、`spec/compile-time` を選べます。規則だけの変更でも関連する入力が選択されます。未登録の対象、試験 0 件、必須ツールが見つからない場合は失敗します。

### 変更箇所から試験を選ぶ {#select-tests}

| コマンド | 実行する試験 |
| --- | --- |
| `cargo xtask test changed` | 未コミットの変更と未追跡のファイルから、変更したクレートと、それに依存するクレート |
| `cargo xtask test changed --direct` | 変更したクレートだけ。編集中の確認に使う |
| `cargo xtask test changed --base main` | `main` から分かれた後のコミットも含める。プッシュ前の確認に使う |
| `cargo xtask test all` | 専用の準備が要るものを除く全クレート |

`--list` を付けると、試験を実行せずに対象だけを表示します。統合試験を1つだけ変えたときは、その試験だけを選びます。クレートの外にある入力は、Rust のソースに書かれたパスから読む側を探します。実行時に組み立てたパスは見つからないことがあるので、共有前や夜間には `all` を実行してください。

必要なランタイムと実行ファイルは先にビルドします。Apple Silicon の macOS では、`LLVM_CONFIG` が未設定なら[導入スクリプト](../toolchains/setup-macos-toolchain.sh)の設定を使います。Windows では実行ファイルを自分で用意してください。クレートごとのログは xtask の出力先の `test-logs/` に置きます。`runtime` は試験がプロセス全体の状態を共有するので文書内の例を除いて1スレッドで動かし、その間にほかのクレートを並列で進めます。

開始前と実行中に出力先のディスクの空きを調べ、8 GiB を下回ると試験を止めます。空きが尽きた後の失敗は、変更の誤りと見分けられないためです。下限は `REML_TEST_MIN_FREE_GIB` で変えられます。ビルドの出力は自動で消しません。初回の `test all` は50 GiB以上を使うことがあります。

終了値が非ゼロになるのは、空きが足りないときと、[既知の失敗](data/known_failures.tsv)にない失敗があるときです。直した試験は「成功するようになった試験」として表示されるので、一覧から外してください。一覧はタブ区切りで、クレート、対象、試験名の順に書きます。試験名の `(build)` はコンパイルできない対象で、実行を省きます。`(abnormal)` は結果を出さずに終了した対象です。新しい失敗を通すために一覧へ追加しないでください。

### 実行ファイルの準備

[導入手順](../../README.ja.md)に沿って `reml_frontend` と `reml` を用意します。探索先は `CARGO_TARGET_DIR/debug`、未設定なら各クレートの `target/debug` です。別の場所を使う場合は `REML_FRONTEND` と `REML_CLI` に絶対パスを指定します。

方式の比較と配布の検査には[両ランタイムとバックエンド](../guide/reorganization/reproduce.md)、[MIR デバッガ](../../tools/reml/README.ja.md)も必要です。既存の配布物には `REML_DISTRIBUTION_DIR` で配置先を指定します。[LLVM と MLIR の比較](mlir/README.md)だけを試すには `cargo xtask mlir-compare smoke <新規ディレクトリ>` を使います。

## 依存関係と生成物を調べる

- `cargo xtask structure-check` はクレート間の依存、[標準ライブラリの層](../../libraries/std/layers.md)、ソースの取り込み、試験入力の配置を検査します。macOS では `cargo xtask structure-check executables` で、実行ファイルが読み込む共有ライブラリも検査できます。
- `cargo xtask stdlib-contract check` は[標準ライブラリ](../../libraries/std/README.ja.md)の宣言と生成済みの契約、型検査、実行時の実装、C ヘッダーを照合します。宣言を変更したときだけ `cargo xtask stdlib-contract generate` で再生成し、差分を確認してから再検査します。
- `cargo xtask parse-evidence check` は [`std.parse` の公開操作](../../libraries/std/parse/api/README.md)と試験結果の対応を確認します。

ビルド済みのライブラリからシンボルを調べる場合は、実際のファイルと出力先を指定します。次は macOS での例です。

```sh
cargo xtask stdlib-contract artifact-scan \
  --artifact runtime/target/debug/libreml_runtime.dylib \
  --output reports/build-artifacts/runtime-symbols.json
```

## ビルド出力を計測する

`cargo xtask artifacts status` は追跡中の全マニフェストから Cargo の出力先を調べ、結果を JSON で表示します。`--previous <file>` で論理サイズの前回差を確認できます。専用出力も含めるには `--all-cargo --root run <id> <dir>` を追加します。結果には端末のパスが含まれるので、共有しないでください。計測範囲と制約は[作業領域の手順](../storage/README.md#artifact-status)を参照してください。

## 使い捨ての検証を登録する

Git の作業コピーで `cargo xtask artifacts run --runs <既存の親> --input Cargo.lock -- <コマンド> [引数...]` を実行します。実行ごとに新しい領域を作り、コマンドと標準出力・標準エラーを保存します。`--input` で入力、`--require` で保存を確認する成果物を複数指定できます。期限判定の対象は専用の `target/` だけです。保持するには `--keep` を指定します。[再現手順](../guide/reorganization/reproduce.md)と[完了条件](../storage/README.md#registered-run)を参照してください。

## 保存期限による判定を試す

`cargo xtask clean-artifacts --expired --dry-run --ledger <file>` は候補、保持する項目と判定理由を JSON で表示します。`--as-of <RFC3339>` で判定時刻を固定できます。台帳を省略すると対象は0件です。手動台帳では試行だけが可能です。

`artifacts run --cache` で Cargo 出力を世代ごとに登録し、`--catalog <file>` で廃止済みと現行の世代を照合します。実行は隔離試験用です。実行台帳、許可した親、照合済みのデバイス番号が必要です。下記の一括整理は呼び出しません。[保存規則](../storage/README.md#retention-preview)と[実行前の照合](../storage/README.md#expired-execution)を参照してください。

隔離試験で `--pressure --dry-run` を加えると、[予約を差し引いた空き容量](../storage/README.md#space-pressure)と候補の処理順を確認できます。一度に扱うのは照合済みの親一つです。

## ビルド成果物を整理する

`cargo xtask clean-artifacts --dry-run` で削除候補を確認し、使用中の成果物が含まれていないことを確かめてから `--dry-run` を外します。記録は `reports/build-artifacts/` に残ります。

- `--targets compiler/frontend,runtime` のように対象を絞れます。
- `--target-total-gb` は通常の `target` の合計に適用する上限です。既定は 30 GiB、0 で容量の計測と上限による整理を無効にします。
- リンク先の `target` と、環境変数で指定した共有出力先は計測のみです。ログの合計にはこれらの容量（`target_protected_bytes`）も含みます。上限を超えたときは[作業領域の管理](../storage/README.md)を参照してください。
- `--sweep-days` は `cargo-sweep` の保持日数です。既定は7日で、未導入の場合は `cargo clean` に切り替わります。

## 試験データを保存する前に

新規ファイルをステージし、`cargo xtask check-local-info` を実行します。個人のパスが見つかったらリポジトリ相対のパスか架空の入力に置き換えます。導入時のキャッシュは一時ディレクトリに作成してください。

診断を保存するときや LSP と比較するときは、[パスの変換処理](../examples/fixture-paths.mjs)で表記をそろえ、本文、位置、コード、順序を確認します。利用者に表示する診断は変換しません。
