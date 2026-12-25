# Reml 本体の再編と研究資料の分離

2026年12月15日。目標は[八領域の構成案](reml-repository-design-20261215.md)。以下は着手時の計画。移管先は[入力一覧](inputs.md)、変更前後の差、検査結果と既知の失敗は[実行記録](execution-log.md)、現行の開発手順は[開発ガイド](../../README.md)を参照する。

**最初の到達点は、研究ノートを開かずに一つの言語機能を理解し、試験を実行できること。** 次に、研究資料を取得しなくても本体をビルド、検証、配布できる状態にする。これができれば、研究資料の分離と処理系内部の再編は独立して進められる。

## 進め方

一つの変更で一つの担当を移す。例えば「失敗伝播の試験入力を言語規則の近くに置く」「ネイティブ AOT の検証を開発ツールにする」までをそれぞれ一つの PR とする。移動に必要な参照と CI の修正を含め、言語の挙動変更、翻訳、試験の書き直しは別の PR にする。空の八領域を先に作る必要はない。

| 順 | 対象と作業 | 次に進む判断 |
| --- | --- | --- |
| 0 | 変更前の検査結果を記録し、新しい試験入力は担当箇所に置く。進行中の研究・計画には本体に残す結論と入力を明記する | 同じ環境と手順で変更前後を比較できる |
| 1 | [失敗伝播の4入力](#pilot)だけで新しい配置を試す | 型検査、整形、LSP、実行の結果が一致し、入力だけの変更でも必要な試験をローカルで実行できる |
| 2 | [残りの12入力](inputs.md)と CI・生成・配布の依存を用途別に分け、本体に戻す。検査を `dev/` から呼べるようにする | 研究・計画を除いた一時チェックアウトで、対象のビルド、生成、検査、配布物の試験が通る |
| 3 | 仕様、試験、作例、書籍、サイトを利用目的に沿って整理する。並行して[研究資料の保管](#lab)を進める | 規則から適合例へ、サイトから実行可能な原稿へたどれる。従来のケースと公開 URL に欠落がない |
| 4 | ライブラリとランタイムを機能ごとに分ける。まず `std.parse`、次に音声を試す | モジュールごとの公開署名、効果、実行結果が一致し、機器なしで検査できる部分が独立している |
| 5 | 解析、実行、CLI の境界を整え、依存の小さい単位から Rust ワークスペースを統合する | CLI と LSP が同じ解析結果を使い、各実行方式の比較試験が通る。標準の開発作業がルートから完結する |
| 6 | 過渡期の転送、旧パスの例外、重複した検査の入口を点検する | 新規取得からビルド、試験、公式サイト生成、配布物の動作確認まで本体だけで再現できる |

最初から全作業を直列にする必要はない。段階1の試行後、他の試験入力、CI、サイトの準備は別々に進められる。同じファイルを動かす作業とその機能の開発は、先に一方を本線へ取り込んでからもう一方の差分を確認する。

<a name="pilot"></a>

## 最初の試行をどう進めるか

### PR 1　変更前の状態を確認できるようにする

調査日は2026年12月15日。実作業時には開始コミットと環境を改めて記録する。[入力一覧](inputs.md)を再集計し、増減と理由を確認する。既存の [structure-check](../../xtask/src/structure_check.rs) を利用し、新たに加わる研究用パスへの直接依存をまず報告する。既存の検査が何を保証しているか確認し、移動後のパスに合わせて検査も更新する。

以下は試行の前後で使う現行コマンド。出力先は[作業領域の手順](../../storage/README.md) に従い、実行ログに成功・失敗・未実行を分けて残す。

```sh
cargo xtask structure-check
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --test language propagation_scope::
cargo test --locked --manifest-path compiler/frontend/Cargo.toml --lib -- lsp::server::propagation
cargo test --locked --manifest-path tools/reml/Cargo.toml --test propagation_scope
node dev/scripts/docs_link_integrity/check.mjs --check
node dev/scripts/repository_hygiene/check.mjs
```

LLVM とネイティブランタイムを用意した環境では、通常は除外される `cargo test --locked --manifest-path tools/reml/Cargo.toml --test propagation_scope -- --ignored --exact propagation_aot` も比較する。試験名と実行件数を照合し、フィルターで対象がゼロになった結果は成功に数えない。

### PR 2　試験入力だけを移す

1. [失敗伝播のノート](../../../spec/control/cases/try/README.md)にある `block-current.reml`、`block-expanded.reml`、`loop-result.reml`、`related-check.reml` を、名前と内容を保ち `spec/control/cases/try/` に移す。Git の移動前後の blob ID を比較する。規則本文は当面[失敗と後始末](../../../spec/control/failure-and-cleanup.md)が正本。
2. [フロントエンド](../../../compiler/frontend/tests/propagation_scope.rs)、[LSP](../../../tools/lsp/src/server/propagation/tests.rs)、[実行試験](../../../tools/reml/tests/propagation_scope.rs)の計9参照を更新する。[移行ガイド](../../../docs/guides/tooling/try.md)、元ノート内の相対リンク、計画からの参照も確認する。
3. 文書リンク検査が新しい領域をたどれるようにし、用例だけの修正時にも `cargo xtask test spec/control` と関連する処理系の試験で確認する。
4. PR 1 の結果と照合する。特に `block-current.reml` の終了値11、後始末の順序、警告 `migration.try_block.intermediate`、入れ子のコールバックを LSP が正しく識別することを確認する。

この時点で、同じ検索方法による直接参照は **16入力・23か所から12入力・14か所** になる見込み。実行試験はまだサウンド計画の2入力を読むので、これだけで研究資料を分離できたとは判定しない。

### PR 3 以降　同じ進め方を他の担当へ広げる

- 次は同じ実行試験が読む `calls.reml` と `units.reml`。その後は型検査・LSP の入力、比較用の Markdown、実行経路の CSV に分ける。CSV は生成元と利用先の両方を調べる。
- [手動ワークフロー](../../../.github/workflows/native-aot.yml) が呼ぶネイティブ AOT の検証器とツール準備を `dev/` にまとめる。OS ごとの実行引数、作業ディレクトリ、検証結果を維持する。ワークフローの起動条件だけの参照も調べる。
- [API 索引の生成](../../stdlib_api/generate.mjs)、[大容量ファイルの扱い](../../scripts/repository_hygiene/policy.json)、[文書リンク検査](../../scripts/docs_link_integrity/check.mjs) は、計画書の配置を前提にしている。生成の入力、手順の説明、過去の証跡を分け、入力と検査対象の数が減っていないか確認する。

<a name="lab"></a>

## 研究資料をいつ分けるか

新しい研究には当初から研究用リポジトリを使える。既存資料はテーマ単位で扱い、次の三つを先に本体に確保する。

1. 今も有効な規則、利用手順、設計判断とその理由。
2. ビルド、テスト、コード生成、配布、環境構築に必要な入力と実行手段。
3. 再開が必要な作業の現在地。例えば[標準ライブラリの引継ぎ](../../../libraries/std/maintenance.md)は完了後の保守条件を保ち、履歴中の「次は」を未完了作業として復活させない。

本線から研究資料を除いた一時チェックアウトを用意し、既存の生成物や隣接リポジトリに依存しない環境で確認する。対象には文書生成、コード例、書籍、CI の検査、配布物も含める。本体に残す資料の置き場所を確定してから、研究側へコピーする。移管元コミット、旧パス、新パスと内容のハッシュを照合し、保管先で再取得できた後に本線側の整理を別の変更として判断する。

本体の公開可否は別途判断する。現行ツリーから外れた資料も過去のコミットには残る。非公開で保ちたい内容がある場合は、[公開前の確認](reml-site-and-github-publication-20261215.md)で履歴も含めて判断する。再編だけを目的とした履歴の再初期化は行わない。

## 八領域への対応

| 目標 | 再編の対象 | 分け方と確認方法 |
| --- | --- | --- |
| `spec/` | `docs/spec/`、`examples/spec_core/`、`spec_matrix` の入力と期待値 | 規則ごとに適合例をまとめ、旧ケース ID と対応させる。受理・拒否と診断コードを比較する |
| `compiler/` | `frontend`、`syntax`、`contracts`、`backend`、`interpreter`、`execution` の実行制御 | [現行の syntax](../../../compiler/README.md) は IDE 向け索引を含む。構文木と索引、MIR、実行制御を区別し、共有データは提供元ごとに分ける |
| `runtime/` | `runtime*`、`adapter` のホスト機能、`wit/` | 値、ABI、ホスト、プロファイルに整理する。FFI の型・シンボルと実行権限を検査する |
| `libraries/` | `compiler/parse-plan`、標準ライブラリの契約と実装、`libraries/packages/`、`libraries/native/` | [標準ライブラリ契約の検査](../../xtask/README.md)と実行試験で比較する。ネイティブの[同期元と許諾](../../../libraries/native/sync/README.md)を維持する |
| `tools/` | `compiler/execution` の CLI、フロントエンドの LSP・整形、`tooling/` の IDE・bindgen | 入出力と解析機能を分ける。CLI の引数と出力、補完、診断、整形結果を比較する |
| `docs/` | `docs/guides/`、`docs/examples/`、`books/`、`web/site/`、`docs/site/`、`public/` の案内 | 仕様と API は提供元から取り込む。[サイト生成処理](../../../docs/site/generator/src/lib/docs.mjs)で保存場所と URL の対応を明示し、同名の原稿と生成処理を分ける。例の出力、ページ、アンカー、原稿リンクを比較する |
| `tests/` | 横断試験、`tests/e2e/`、`tests/benchmarks/`、`examples/` と `expected/` の一部 | [例の分類と実行入口](../../../tests/examples/README.md)を使い、単体・適合・教材・横断に分類する。実行方式の比較や配布試験だけを横断用に残す |
| `dev/` | `dev/xtask/`、`dev/ci/`、`dev/release/`、`scripts/`、開発手順 | [Cargo の別名](../../../.cargo/config.toml)から同じ検査を実行できるようにする。CI とローカルで共通の処理を使う |

参照資料やスキーマも、言語規則、実行環境、ライブラリ、ツールのどれが内容を定めるかで分ける。外部のソースは利用する部品の近くで版・出典・ライセンスを管理する。生成物の配置を変える場合も、ビルド出力・作業ログ・長期保管先を分ける。

## Rust ワークスペースと切り戻し

着手時の `Cargo.toml.ws` は `tests/reml_e2e` のみを対象にしていた。[ルートのワークスペース](../../../Cargo.toml)の常設化は独立した作業として扱う。メンバー、対象外の独立ワークスペース、既定のビルド対象を明示し、依存バージョン、機能フラグ、ロックファイル、実際の出力先を比較する。個別の `--manifest-path` での検査を残し、LLVM や実機が不要な作業を単独で実行できるようにする。常設化が決まった時点で `.gitignore` と AGENTS.md のルート運用も合わせる。

失敗時は新しい移動を止め、最後に結果が一致した変更を基準にする。参照先の修正で解決しない場合は該当 PR の変更だけを戻す。試験が選択されなくなった場合や、古いキャッシュがあるときだけ成功する場合も未完了とする。移動前の資料、保管済みの複製、既存の作業差分は保持する。
