# 開発ツールチェーン

<a name="developer-toolchain"></a>

開発環境の導入、エディターでの編集と検査、テスト、デバッグ、計測を扱う。公開コマンドの段階は [CLI のコマンド情報](../reml/reference/package-manager-cli.md#14-public-ownerstage機械可読surface)、操作手順は[公開 CLI ガイド](../../docs/guides/tooling/reml-cli-current.md)を参照する。

<a name="0-仕様メタデータ"></a>

本文はドラフトである。LSP や整形などの現行入口と、追加のツール・設定の設計案を掲載する。旧分析メモとの対応は F591 で追跡する。 実行台帳

| 調べたいこと | 参照先 |
| --- | --- |
| ツールを導入・検証する | [ツールチェーンの導入と更新](#3-toolchain-配布とターゲット管理) |
| エディターを接続する、ソースを整形する | [LSP と IDE の連携](#1-lsp-実装ロードマップ)、[整形と静的検査](#2-フォーマッタ--リンター) |
| プロジェクトの依存規則やテスト結果を確認する | [依存関係の構造検査](#9-project-architecture-check)、[テストランナー](#4-テストランナー) |
| 実行中の状態や処理時間を調べる | [デバッガー](#5-デバッガー)、[プロファイラー](#6-プロファイラー) |
| AI による提案やレビューの構想を確認する | [AI 支援ツールの設計案](#7-ai-支援ツール) |

<a name="3-toolchain-配布とターゲット管理"></a>

## ツールチェーンの導入と更新

<a name="31-物理配置"></a>

### ディスクへの配置案

標準ライブラリ（`std.*`）とランタイムをターゲット単位で事前ビルドする設計案を示す。現在の取得と検証の範囲は[取得・検証・更新コマンド](#32-cli-サブコマンド)を参照する。格納先は `$REML_TOOLCHAIN_HOME/profiles/<profile_id>` 配下とする。更新の粒度を最適化するため、`std/<triple>/<hash>` と `runtime/<runtime_revision>` を分離する。

`toolchain-manifest.toml` は、次のキーを持つ。

| 情報の区分 | キーと条件 |
| --- | --- |
| 識別 | `profile_id`（必須） |
| 版 | `runtime_revision`、`stdlib_version` |
| capability | `capabilities` |
| artifact | `artifacts`（ハッシュとファイル名のマッピング） |
| 記録と署名 | `installed_at`、`last_verified_at`、`signature` |

この配置・manifestの規約と、現行のtoolchain保存先・target profile文書との対応は実行台帳F597に残す。保存場所と情報形式をそれぞれ照合する。

<a name="32-cli-サブコマンド"></a>

### 取得・検証・更新コマンド

| コマンド | 説明 |
| --- | --- |
| `reml toolchain list` | インストール済みプロファイルを表示する。`--output json` の `toolchains` にプロファイル ID を列挙する。 |
| `reml toolchain install --manifest SOURCE` | マニフェストに記載した成果物を取得し、署名・ハッシュ・必要な権限を検証して登録する。 |
| `reml toolchain update --manifest SOURCE` | `install` と同じ入力・検証手順で、指定したマニフェストのツールチェーンを反映する。 |
| `reml toolchain prune` | 明示したキャッシュルートの直下を対象にする。`--keep-latest <n>` で保持件数を指定する。 [現行の対象範囲](#33-キャッシュと検証) |
| `reml toolchain verify <profile>` | 導入済みの構成を検証する。成功時の `--output json` は `valid` と `manifest` を返す。 |

**現行の実装段階:** 次のtarget・toolchain管理操作は、いずれも `experimental` である。

| コマンド群 | 操作 |
| --- | --- |
| `reml target` | `list`、`show`、`scaffold`、`validate`、`sync` |
| `reml toolchain` | `list`、`install`、`update`、`verify`、`prune` |

ターゲット定義の探索順は [CLI のターゲット指定](../reml/reference/package-manager-cli.md#13-クロスコンパイル支援)、照会・管理のオプションは [`reml target`](../reml/reference/package-manager-cli.md#37-reml-target) を参照する。ツールの管理操作と現行の引数・更新処理との照合は F598 で追跡する。 実行台帳

**現行の取得・検証範囲:** toolchainの `install`/`update` が取得する経路は、local fileとloopback HTTP fixtureに限定する。remote HTTPは拒否する。production HTTPS/registry transportは、認証・timeout・redirect policyのGateが閉じるまで `planned` とする。

manifestは `--public-key` の信頼済みEd25519公開鍵で検証する。次のいずれかがあれば、install rootへ書き込む前に停止する。

- `--allow-capability` に無いcapability。
- artifactのSHA-256不一致。
- 署名不一致。

`install` と `update` は、取得物を検証してから一時位置に配置し、ツールチェーンとターゲット定義を反映する。`--output json` は導入したマニフェストを出力する。 [反映処理](../../compiler/execution/src/toolchain.rs) [CLI の出力](../reml/src/cli/reml/toolchain_command/install.rs)

更新の検知や配布の性能を測る設計案では、`toolchain-manifest.toml` の変化を検出し、取得・検証・展開・登録の各段階の所要時間と `summary.stats.bytes_downloaded` などの統計を記録する。

現行manifestのsignature payloadは、`profile_id`、canonical target、runtime revision、stdlib version、sort済みcapabilityを改行区切りにする。続けて、path順artifactの `path`、`sha256`、`url` を改行区切りで連結したUTF-8 byte列とする。signature field自身はpayloadに含めない。

検証条件・署名入力と、install rootへの反映・失敗時の回復との対応は実行台帳F599に残す。CLI側のF547と併せ、取得経路、検証、更新、統計をそれぞれ照合する。

<a name="33-キャッシュと検証"></a>

### キャッシュと再検証

キャッシュの再利用、署名検証、CIでの結果収集を分けて確認する。ダウンロードキャッシュの規約は次のとおりである。

| 項目 | 規約 |
| --- | --- |
| 配置先 | `REML_TOOLCHAIN_CACHE` |
| 再利用の条件 | ハッシュが一致する場合のみ再利用する |
| 破損検知時 | 自動削除する |

署名が存在する場合はEd25519で検証する。この場合、`toolchain-manifest.toml` に `verify.signature = true` を記録する。

CI で導入済みの全件を検証する場合は、`reml toolchain list --home <path> --output json` の `toolchains` を列挙し、各 ID に `reml toolchain verify <id> --home <path> --public-key <hex> --output json` を実行する。capability を付けた構成では、導入時と同じ許可を検証にも指定する。全件の標準出力と終了状態を対象IDごとに保存する。 [クロスコンパイル時の検証](../../docs/guides/runtime/cross-compilation.md#3-ツールチェーン管理)

**現行pruneの範囲:** `prune` は `--cache-root` を必須とし、その直下の通常fileだけを対象にする。削除対象とrootは `--audit-log` へ追記する。指定root外は探索しない。

上の再利用・検証記録・CI指定と、現行の取得・verify・prune経路との対応は実行台帳F600に残す。キャッシュの破損検知と自動削除、明示したrootに対するprune、署名検証と記録をそれぞれ照合する。

<a name="34-ide-連携"></a>

### IDE への更新通知案

toolchainの更新と設定変更は、次の契機・主体・処理を対応させる。

| 契機 | 主体・手段 | 必要な処理 |
| --- | --- | --- |
| `toolchain-manifest.toml` の `installed_at` の更新を検知したとき | IDEが同フィールドを監視する | インデックスを再生成する |
| `REML_TOOLCHAIN_HOME` が変更されたとき | LSPの `workspace/didChangeConfiguration` を使う | 変更を通知する |
| 未通知状態でCLI経由の変更があったとき | サーバー | `window/showMessage` で警告する |

将来の更新通知・インデックス再生成・警告と、現行のファイル監視・LSP 処理との照合は実行台帳F601に残す。[サーバーと起動条件](#11-サーバー責務)とも読み合わせ、通知の送受信と、その後の再生成・警告をそれぞれ確認する。

<a name="1-lsp-実装ロードマップ"></a>

## LSP と IDE の連携

<a name="11-サーバー責務"></a>

### サーバーと起動条件

公開の起動方法は `reml lsp --stdio` である。LSP 3.17 を対象とし、公開経路で検証したメソッドと初期化情報は連携ガイドに記載する。 [公開起動経路](../../docs/guides/lsp/lsp-integration.md#10-現行の公開起動経路)

初期化時の DSL 情報と設定変更について、次の連携を計画する。

| 場面 | サーバーの責務 |
| --- | --- |
| `Initialize` 応答 | `capabilities.experimental.dsl` を含め、DSL固有情報を交換する。`DslExportSignature` をIDEへ提供し、補完・シグネチャヘルプを強化する |
| `workspace/didChangeConfiguration` の受信 | `reml.toml` を再読込する。`ClientCapabilities` の `configuration` が無効な場合は `Warning` を返す |

公開起動と現在の接続範囲は[LSP/IDE連携ガイド §1.0](../../docs/guides/lsp/lsp-integration.md#10-現行の公開起動経路)を参照する。ここで定める責務と、初期化情報・設定変更・各メソッドの処理経路との対応は実行台帳F592に残す。capabilityの宣言と、その機能の全入力・失敗条件への対応は分けて確認する。

<a name="12-コードインテリジェンス"></a>

### 補完・定義参照・修正

DSL エクスポートの補完・文書取得と自動修正の設計案を示す。現行の名前解決、API 導入、名前変更は、この表に続く説明と LSP の連携ガイドを参照する。

| 機能 | 対象 | 返却情報・処理 |
| --- | --- | --- |
| 補完 | 標準構文、DSLエクスポート、ターゲットcapabilityを含めた候補 | `kind`、`detail`、`data` を含め、`data` にDSL IDを格納する |
| 定義ジャンプ | ソース内定義、DSLエクスポート | DSLエクスポートは `dsl://` スキームの仮想URIで表し、公開したDSLの定義を参照できるようにする |
| ドキュメント | `hover` 応答 | `Markdown` 形式で例とeffect情報を併記し、`std.text.doc` と整合する文書断片を参照できるようにする |
| コードアクション | `reml fmt` / `reml check` の提案結果 | 自動修正を提示する。`command = reml.applyFix` を介してCLIサブプロセスを呼び出す |

文字列補間では、ホバーと `use` で導入したローカル別名の名前変更が補間式内の参照先に従う。たとえば `"compute {compute(21)}"` の補間式で導入した `compute` を使う場合、名前変更は式中の識別子を編集し、文字列本文の `compute` と同名の別の束縛は保持する。範囲はエスケープを含む元ソースから求め、LSPで使う位置単位に変換する。

非公開型と同名の局所値は、型検査で解決した宣言に従って名前変更する。`type(T).item` 内の `T` からは型宣言と型の参照を、局所値からはその束縛と参照を編集する。レコードパターンの省略形 `{ field }` で束縛を改名する場合は `{ field: new_name }` とする。編集後の型検査と参照先の照合を通過した編集を返す。 [明示的な型の選択](../../spec/values/traits.md#syntax-explicit-type-selection)

公開型の宣言から定義名を変更すると、同じパッケージにある型注釈、構築式、パターン、型選択、導入・再公開を更新する。マニフェストが示すソース集合から閉じたファイルも調べ、`as` で指定した利用側の別名と、別の宣言に解決される型や局所値を保持する。編集前後のソース集合を型検査し、型への参照が同じ宣言を指すことを照合する。

`pub use` で公開した名前を同じパッケージ内で変更すると、LSPはマニフェストが示すソース集合を調べ、閉じたファイルも含めて参照先に沿った編集を返す。導入元の名前と、利用側で `as` を使って指定した別名は保持する。同じパッケージの定義、標準API、ロック済み依存を元にした公開名が対象となる。編集前後にパッケージ入口から型検査を行い、名前の衝突や未解決の参照で検査が通らない場合は編集を返さない。

DSLの仮想URIや返却metadataの具体的な形式は実行台帳F593で照合する。`data` の用途、ソース位置、文書断片、修正の実行経路を、フィールド名や機能名だけから同一とみなさない。

<a name="13-診断連携"></a>

### 診断の表示と形式

公開 LSP はフロントエンドの診断を `textDocument/publishDiagnostics` で通知する。CLI の検査で選べる `--output lsp` と合わせ、診断の重大度は次の値へ写す。

| severity | 写像先の値 |
| --- | --- |
| `Error` | `1` |
| `Warning` | `2` |
| `Info`（LSP の Information） | `3` |
| `Hint` | `4` |

診断タグ `Unnecessary`、`Deprecated` と、ビルド・検査の情報を IDE 上で区別するための投影は連携の設計案に含める。

envelopeの内容モデルは[std.system §34.1](../../libraries/std/system/reference.md#341-clidiagnosticenvelope-の最小契約)を参照する。CLI呼出しとenvelopeの変換、severity・tags・位置・付随情報を各出力先へ保存する対応は実行台帳F594に残す。診断を表示できることと、元の診断・監査情報を保って変換できることを区別する。

### IDE の実行設定

ワークスペースの実行設定の正準形式は `version: 3` である。`target_path` や `timeout_ms` のように snake_case で保存し、`engine`、`profile` とエンジン固有の設定を保持する。新旧キーが同時に指定された場合は設定エラーとする。項目ごとの制約は [IDE 実行設定の JSON Schema](../ide/schemas/ide-run-configurations.schema.json) に従う。

version 1 またはバージョンのない設定では、`targetPath` と `timeoutMs` を移行入力として受理できる。version 2 に含まれる `backend` は AOT へ移行する。変換はメモリ上で行い、保存時に v3 の項目へ正規化する。設定を明示的に保存するまでは、元のファイルを保持する。 v3 の移行記録 照合課題 F589

<a name="2-フォーマッタ--リンター"></a>

## 整形と静的検査

<a name="21-フォーマッタ"></a>

### フォーマッター

`reml fmt` はformatter libraryを利用し、[言語仕様1.1](../../spec/README.ja.md#ソースと名前)の構文木から `RewritePlan` を生成する。フォーマットは次の性質を保証する。

| 性質 | 保証する内容 |
| --- | --- |
| 安定性 | 同じ入力に対して常に同じ出力を返す |
| コメント保持 | `DocComment` の位置を保持する |

設定ファイル `reml-format.toml` を導入する案では、次の項目を扱う。

| キー | 内容 |
| --- | --- |
| `line_width` | 行幅。既定は `100` |
| `indent_style` | インデント方式。`space` または `tab` |
| `dsl_section.ordering` | DSLセクションの優先順位 |

現行 CLI では `--stdin`、`--check`、`--profile canonical`、`--report json` を指定できる。設定ファイルを使う `--config <path>` と差分パッチを返す `--emit-changes` は上の設計案に含む。

**現行実装の範囲:** currentの `reml fmt` は、LSP document formattingと同じ `reml.formatter/1` を用いるExperimental導線である。選択した構文sliceでは、token間の空白とindentを構文に基づいて整える。未対応・不完全sourceではlossless normalizationへ戻る。

`RewritePlan` のsource SHA、冪等性、再parse後の意味fingerprintを適用条件とする。全構文のcanonical layoutやconfig、SARIF lint projectionまで実装済みとは扱わない。

上の保証・設定・CLI指定と、選択した整形slice・正規化経路との対応は実行台帳F595に残す。[`reml fmt` / `reml check`](../reml/reference/package-manager-cli.md#35-reml-fmt--reml-check)の書戻し・検査・統計の規約も併せて確認する。同じ入力への安定性、整形を繰り返す場合の冪等性、意味の保存は、それぞれ確認する性質である。

<a name="22-リンター"></a>

### リンターの設計案

現行の `reml check` は構文・型・効果などを検査する。追加の lint を制御する案では、`lint.toml` の `rules.<name>.level` に `allow`、`warn`、`deny` を指定する。

[効果システム1.3](../../spec/control/effects.md)に基づく解析を利用し、`unsafe` なDSLとの境界を警告する。

LSPとCIには、次のように結果を提供する。

| 利用先 | 返す情報 |
| --- | --- |
| LSP連携 | `CodeAction` として修正提案を返す |
| CI | `--report sarif` オプションでSARIFを出力する |

lint設定・効果の検査・修正提案と、SARIFを含む各出力先への対応は実行台帳F596に残す。LSP側の[補完・定義参照・修正](#12-コードインテリジェンス)・[診断の表示と形式](#13-診断連携)と読み合わせ、検査規則、診断の変換、修正の実行を分けて確認する。

<a name="9-project-architecture-check"></a>

## 依存関係の構造検査

現行の公開入口は `reml architecture check --policy POLICY.json PROJECT_ROOT` である。機械可読な形式の正本は、policy が [architecture-policy.schema.json](../reml/schemas/architecture-policy.schema.json)、report が [architecture-report.schema.json](../reml/schemas/architecture-report.schema.json)とする。

LSPはプロジェクトの `architecture-policy.json` または `initializationOptions.reml.architecturePolicy` で指定されたポリシーを使う。後者の相対パスはワークスペースのルートから解決する。未保存のバッファをディスクの内容に重ねて検査し、依存先のバッファを編集したときも開いている文書の診断を更新する。

### 担当層と走査範囲

| 担当 | 責務 |
| --- | --- |
| frontend | CLIとLSPで共通の範囲を探索し、ASTから `module`・`use`・ソース位置を構文インデックスへ投影する |
| `reml_syntax` | project graph の構築と policy 判定を所有する |
| execution CLI と IDE project index | 同じ graph builder を consumer として使う。UI 側に別の layer 判定を持たない |

filesystem 走査には、次の上限と条件を設ける。

| 対象 | 上限・条件 |
| --- | --- |
| 深さ | 18 |
| entry | 5,000 |
| Reml file | 512 KiB |
| symlink | 追わない |

### 解析状態・違反・終了コード

構文が不完全な `use` は、その位置に `architecture.dependency.pending` を返す。探索を完了して参照先が見つからない場合は `architecture.module.unknown` に参照先モジュール名を含める。探索上限やソースの欠落で参照先を確定できない場合も判定を保留する。必要な情報がそろった禁止依存は、別のファイルの解析が途中でも `architecture.dependency.forbidden` とし、ソース上の位置・参照先・規則を返す。

`strict_parse=true` の場合、`partial`・`failed`・`heuristic` や走査の打ち切りを `architecture.graph.incomplete` として拒否し、判定保留でも失敗する。`strict_parse=false` では判定保留・探索の不完全さを報告したうえで、確定した違反・ポリシー上の問題がある場合に失敗する。重複モジュール、依存の循環、分類不能・曖昧なレイヤー、無効なポリシー、期限切れの例外はそれぞれの診断コードで返す。

| 終了コード | 意味 |
| --- | --- |
| 0 | pass |
| 1 | graph / policy violation |
| 2 | CLI・入力・JSON decode error |

### 規則・例外・外部モジュール

| 対象 | 判定条件 |
| --- | --- |
| rule の優先順位 | deny rule は allow rule より優先する |
| 例外 | exact な from/to module、理由、期限を持つ。期限切れを黙って適用しない |
| 外部 module | `std.*` などを policy の `external_modules` へ明示する。未解決 import をすべて外部扱いにしない |

走査・解析状態・共有 graph と CLI / IDE の対応は実行台帳F612、Schema・policy 判定・出力の対応はF613に残す。graph の共有、policy 判定、consumer への出力をそれぞれ照合する。
<a name="4-テストランナー"></a>

## テストランナー

<a name="41-stdtoolstest-連携"></a>

### テストの種類と実行範囲

第一級の `test` 宣言は `reml test` で探して選択する。従来の `main` によるスモークテストには `--compat-main` を指定する。実行到達と集計の規則は[テストの選択と結果](../reml/reference/package-manager-cli.md#34-reml-test)を参照する。

MIR は `assert_snapshot`、`table_test`、`fuzz_bytes` を公開操作として実行する。各操作が返す結果や添付は [`std.tools.test`](../../libraries/std/tools/reference.md#5-stdtoolstest) に定める。snapshot については通常の検査、候補の生成、承認による適用を個別に行う。

テスト DSL の構想では `describe`、`it`、`async` を扱い、効果の制約を `TestPlan` に記録する。公開 LSP の検証は、[サーバーと起動条件](#11-サーバー責務)が示す入口で初期化から終了までのセッションを対象にする。テストと LSP の検証範囲は F602 に記録する。 実行台帳

<a name="42-並列シリアル実行"></a>

### 実行順序とスナップショット

ケースの並列化と隔離に関する設計案は次のとおりである。

| 項目 | 規約 |
| --- | --- |
| デフォルト | テストケース単位で並列実行する |
| スレッド数 | `--parallel (auto\|n)` で制御する |
| 隔離が必要なcase | `effect` に `RequiresIsolation` が含まれる場合は、自動的にシリアルキューへ移動する |

スナップショット本体の候補は `--update-snapshots` で作り、承認済みの候補だけを `--apply-snapshot` で適用する。 [候補の生成と承認](../reml/reference/package-manager-cli.md#スナップショットの候補と承認)

並列・隔離とsnapshot更新の規約、および現行のlane・flag・fixture処理との対応は実行台帳F603に残す。[tools §5.3](../../libraries/std/tools/reference.md#53-snapshotとgoldencase)のverify・更新経路・CIの条件も照合する。

<a name="43-レポート"></a>

### 結果の出力と IDE 連携

第一級テストの一覧・イベント・集約結果には、[CLI のテスト用データ形式](../reml/reference/package-manager-cli.md#イベントと結果のデータ形式)を使う。その他の出力予定を次に示す。

| 指定 | 出力と扱い |
| --- | --- |
| `--report junit` | JUnit XML。対象経路ごとの対応を確認する。 |
| `--report html` | Phase 2の追加予定 |

IDE への通知案では、失敗を `domain = Test` の診断として扱い、`failures[*].target_profile` でターゲット情報を提供する。

reportの表示形式・診断通知・ターゲット情報と、現行のwriter・IDEへの情報転送との対応は実行台帳F604に残す。各形式の出力と、失敗情報の保存・IDEでの表示をそれぞれ照合する。

<a name="5-デバッガー"></a>

## デバッガー

<a name="51-cli-連携"></a>

### CLI からの DAP 接続

`reml debug --dap` は標準入出力でMIRのDebug Adapter Protocol（DAP）セッションを起動する。ソース位置での停止、ステップ、ローカル変数の表示、履歴の閲覧を提供する。既存の `reml_mir_dap` も同じアダプターを使う。

ブレークポイントは `SourceBreakpoint` と `DslBreakpoint` の2種類を持つ。`DslBreakpoint` はDSL名とエクスポートシンボルで指定する。

この計画と、現行CLI・DAP・IDEの入口、停止位置、計測情報との対応は実行台帳F605に残す。各入口の実装段階と、`TraceSink` やDSL指定への接続をそれぞれ照合する。

<a name="52-逆方向トレース"></a>

### 履歴の閲覧と逆方向ステップ

履歴の保持と逆方向ステップは、次の規約に従う。

| 対象・条件 | 規約 |
| --- | --- |
| 実行履歴 | ソース位置、スタック、ローカル変数と外部効果の境界を順に記録する |
| 保持する履歴 | 既定で最新10,000件。DAPの `engineOptions.maxTraceEvents` で件数を指定できる |
| DAPの `stepBack` | 現在の停止点から一つ前の記録へ移り、記録された内部状態を復元して表示する |
| 外部効果の境界 | 実際のファイル操作などのホスト処理の境界で止まり、操作名と対象を返す |
| DAPの `remlHistory` | `firstSequence` と `count` で履歴を閲覧する。外部効果の境界の前後を参照できる |

履歴の移動・閲覧は記録済みの値を使う。履歴から前方にステップした場合も記録済みの状態を表示する。最新の停止点に達したあと、次の実行操作で実行を再開する。`continue` は実際に停止している位置から再開する。

保持ステップ数・履歴の情報と、現行のtraceイベント・逆方向操作・安全検証との対応は実行台帳F606に残す。イベントの記録、履歴の表示、実際の巻き戻しをそれぞれ照合する。

<a name="6-プロファイラー"></a>

## プロファイラー

<a name="61-計測モデル"></a>

### 計測方法とサンプル

`reml profile SOURCE` はMIR実行中のスタックを既定で一定間隔で採取する。`--instrument` は実行グラフのDSLノード単位で経過時間と呼び出し回数を採取する。実行全体の反復計測には [`reml measure`](../../compiler/execution/reference/execution-modes.md#11-有界測定report) を使う。ビルド時間の回帰判定は[ロードマップの性能指標](../../docs/reference/ecosystem/roadmap-metrics.md#22-品質性能指標)を参照する。

| 項目 | 条件 |
| --- | --- |
| サンプリング間隔 | 既定は5ミリ秒。`--sample-ms` で1〜10ミリ秒を指定できる |
| 観測値 | 経過時間、取得できたCPU時間、I/O待ち時間を独立の項目で扱う。未計測値はJSONで `null`、表示では「未計測」とする |
| 詳細計測 | `--instrument` で、入力・解析・出力など、実行グラフ上の各ノードを区間として計測する |

この計測モデルと、現行CLIの実装段階・計測経路、`PerformanceHint` の定義と適用との対応は実行台帳F607に残す。計測モード、間隔、DSLから与える情報をそれぞれ照合する。

<a name="62-ホットスポット可視化"></a>

### レポートと処理区間

計測結果の出力として、次のファイルを生成する。追加段階も併せて示す。

| 出力 | 形式・追加段階 |
| --- | --- |
| `profile.json` | `reml.profile/1`。 `--profile-output PATH` で保存先を指定できる。サンプリング時はスタックごとの観測数を `samples` に格納する |
| `profile.html` | Phase 2で追加 |

詳細計測の `dsl_segments[*]` はグラフID、ノードID、呼び出し先、呼び出し回数、経過時間、CPU時間、I/O待ち時間を持つ。LinuxとmacOSでは、取得可能な場合にMIR実行スレッドのCPU時間を記録する。現行のMIR計測ではI/O待ち時間は未計測とする。入力・実行条件をそろえた計測結果で回帰を検知する。

上の出力・区間情報・回帰検知と、現行の計測report・writer・表示経路との対応は実行台帳F608に残す。コンパイラが記録する測定結果の形式は別途 [compiler metrics の JSON Schema](../reml/schemas/remlc-metrics.schema.json) に定める。 照合課題 F590

<a name="7-ai-支援ツール"></a>

## AI 支援ツールの設計案

<a name="71-コマンド体系"></a>

### 提案とレビューのコマンド案

コマンドの目的と、記録・出力する情報は次のとおりである。

| コマンド | 目的 | 記録・出力 |
| --- | --- | --- |
| `reml ai-suggest` | コード補完・リファクタ提案を取得する | `std.system.audit` を用いて利用ログを記録する |
| `reml ai-review` | 指定コミットまたは差分を解析する | 潜在的な互換性問題を `Diagnostic.domain = Review` として出力する |

このコマンド体系・監査・診断と、現行CLIの実装段階および共通部品との対応は実行台帳F609に残す。提案の取得、利用ログ、レビュー結果の情報をそれぞれ照合する。

<a name="72-安全ガードライン"></a>

### 提案を取得・確認する条件

連携の設計案では、外部サービスへ送る前に、送信する範囲を明示し、個人情報とシークレットを除く。利用への同意と、提案を生成した操作の監査を扱う。

AI出力の確認と適用には、次の条件を設ける。

| 対象 | 条件 |
| --- | --- |
| すべてのAI出力 | 人間による確認を前提とする |
| 自動適用 | `--auto-apply` は提供しない |
| CIでの利用 | `--summary-only` モードを推奨する |

フィルタリング・人間確認・適用の条件と、現行のpolicy・監査・CLI経路との対応は実行台帳F610に残す。方針の設定値と適用、提案の取得と反映をそれぞれ照合する。

<a name="8-今後の作業"></a>

## 今後整備する資料

本章の今後の追補と、同期する文書は次のとおりである。

| 追補する内容 | 同期・参照先 |
| --- | --- |
| LSP の JSON-RPC トランスクリプト例とテストケース | [LSP / IDE 連携ガイド](../../docs/guides/lsp/lsp-integration.md)と同期させる |
| `std.tools.test` API とテストランナーの説明 | API の正本は [std.tools §5](../../libraries/std/tools/reference.md#5-stdtoolstest)とし、本章の[テストランナー](#4-テストランナー)との往復参照を整える |
| プロファイラーの HTML レポート仕様と AI ツールの利用制限フロー | 付録として整理する |

> メモ: 本章は Working Draft として、主要ツールの責務と CLI との統合ポイントを示す。詳細 API リファレンスは、個別ガイドと標準ライブラリの正準章の更新に合わせて拡張する。API 管理先の旧表記は「Chapter 3（3.10）」、このメモの旧表記は「Chapter 3」である。

`std.tools.test` の既存面と、[`std.testing`](../../libraries/std/testing/reference.md)の正準公開面は、参照先の適用範囲に沿って読み分ける。追補・相互参照と現行の提供範囲の対応は実行台帳F611に残す。
