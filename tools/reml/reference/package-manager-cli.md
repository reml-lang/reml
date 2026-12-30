# パッケージ管理と CLI

<a name="package-manager--cli"></a>

公開 CLI `reml` のコマンド、プロジェクト設定、依存解決、実行、配布の契約をまとめる。提供中の操作は[公開 CLI ガイド](../../../docs/guides/tooling/reml-cli-current.md)、個々のコマンドの段階は `reml commands inspect --output json` で確認する。Reml のプログラム内からパッケージを扱う API は[パッケージのランタイムプロファイル](../../../runtime/profiles/package/reference.md)にある。

<a name="0-仕様メタデータ"></a>

本文はドラフトで、実装済みの入口と共通化を検討中の規約を含む。構文・型・効果は[言語仕様書](../../../spec/README.md)、マニフェスト値と監査の公開 API は [std.encode](../../../libraries/std/encode/reference.md) と [std.system](../../../libraries/std/system/reference.md) を参照する。旧章との対応は F530、照合の対象と未解決事項は引き継ぎに記録している。 実行台帳 CLI 章の引き継ぎ

| 確認したいこと | 参照先 |
| --- | --- |
| 公開コマンドの段階と出力方式 | [公開 CLI とコマンド情報](#1-cli-アーキテクチャ)、[出力と終了コード](#4-出力形式と-ux) |
| マニフェスト、依存ロック、対象環境 | [プロジェクト設定とターゲット](#2-マニフェスト統合) |
| 実行やテストに渡す入力 | [プロジェクトの作成・実行・検査](#3-サブコマンド仕様)、[テストの選択と結果](#34-reml-test) |
| 公開、取得、プラグイン導入 | [レジストリ・公開・拡張](#レジストリ公開拡張) |
| 通信・公開に必要な権限と記録 | [権限・監査・署名](#5-セキュリティ監査要件) |

<a name="1-cli-アーキテクチャ"></a>

## 公開 CLI とコマンド情報

<a name="14-public-ownerstage機械可読surface"></a>

### 公開コマンドと対応段階

利用者向けCLIの正準ownerは `reml` だけとする。`reml_frontend`、`remlc`、`reml_backend`、`reml_capability` などは、compiler stage、LSP、互換検証に利用できる内部ツールである。利用者向けの現行手順では正準表記にしない。現在の操作と内部binaryの廃止条件は[現行 CLI ガイド](../../../docs/guides/tooling/reml-cli-current.md)を参照する。

CLIのコマンド情報を機械可読形式へ射影する契約は `reml.cli-surface/1` とする。Rust型は `reml_contracts::cli_surface`、JSON Schemaは [reml-cli-surface.schema.json](../schemas/reml-cli-surface.schema.json)を正本とする。descriptorの各項目は次のように読む。

| 項目 | 役割 |
| --- | --- |
| `id`・`invocation` | コマンドの識別子と呼び出し表記 |
| `stage` | 対応段階。`stable`、`experimental`、`planned`、`deferred`、`internal` から選ぶ |
| `owner` | コマンドを担当するsubsystem。利用者が起動するCLI名とは別の項目である |
| `public` | 公開面かどうかを表す。`internal` のdescriptorは `false` とする |
| `output_policy`・`exit_policy` | 出力と終了状態の方針を表す |
| `required_capabilities` | 要求するcapabilityの集合 |

未実装コマンドを、成功するstubとして公開してはならない。文書の成熟度、コマンドの `stage`、実行engineやtargetごとの提供状況は、それぞれの参照先で確認する。Rust型・Schema・help・実出力の語彙と情報の一致は実行台帳F533で照合する。

`reml --help`、`reml --version`、各コマンドのhelpは、オフラインかつ決定論的に動作しなければならない。リモートのversion checkをhelpの成功条件に含めない。将来version checkを提供する場合は、明示操作または期限付きcacheとして扱い、network capability・timeout・privacy policyを別途定義する。

<a name="12-サブコマンド体系"></a>

### コマンドの責務と初期化

コマンドごとの責務と関連する契約を次に示す。利用者は `reml <command>` として呼び出す。公開面と対応段階は[公開コマンドの対応段階](#14-public-ownerstage機械可読surface)で確認する。

| コマンド | 主要責務 | 関連章 |
| --- | --- | --- |
| `new` | プロジェクト雛形生成、初期マニフェスト作成 | [std.encode](../../../libraries/std/encode/reference.md) |
| `add` | 依存追加とロックファイル更新、バージョン解決 | [レジストリと配布](registry-distribution.md) |
| `build` | 解析→型推論→効果検査→コード生成を実行し、成果物とメタデータを生成 | [ソースと名前](../../../spec/README.ja.md#ソースと名前), [値・式・型](../../../spec/README.ja.md#値式型), [効果と Capability](../../../spec/control/effects.md), [std.parse](../../../libraries/std/parse/reference.md) |
| `run` | ファイル、プロジェクト、インラインソースを選択したエンジンで実行し、版付きの実行結果を生成 | [実行モード](../../../compiler/execution/reference/execution-modes.md), [WebAssembly ターゲット](../../../compiler/backend/wasm/reference.md) |
| `test` | テストランナー呼び出し、ターゲット互換性検証、結果集計 | [std.testing](../../../libraries/std/testing/reference.md)、[official.testing](../../../libraries/plugins/testing/reference.md) |
| `fmt` | フォーマット適用、差分出力、終了コード管理 | [std.text](../../../libraries/std/text/reference.md), [std.system](../../../libraries/std/system/reference.md) |
| `check` | プロジェクトやソースの構文・型・効果を検査し、診断を出力 | [std.system](../../../libraries/std/system/reference.md) |
| `publish` | レジストリ連携、成果物署名、互換性チェック | [レジストリと配布](registry-distribution.md) |
| `registry` | レジストリの設定・同期・ステータス確認 | [レジストリと配布](registry-distribution.md) |
| `plugin` | 導入・検証・ドライランを提供し、状態確認と失効操作は計画中 | [拡張プラグインの共通ランタイム契約](../../../libraries/plugins/extension-plugin-runtime.md), [Parse Plugin と DSL 拡張](../../../libraries/plugins/core-parse/reference.md), [レジストリと配布](registry-distribution.md) |
| `target` | `TargetProfile` の管理、検証、キャッシュ制御 | [std.system](../../../libraries/std/system/reference.md) |
| `toolchain` | ランタイム/標準ライブラリ配布の取得・整合性確認 | [開発ツールチェーン](../../reference/developer-toolchain.md) |
| `engine` | 実行engineのsupport/profile/capability/adapterを照会 | [実行モード](../../../compiler/execution/reference/execution-modes.md) |
| `cache` | compiler artifact cacheの照会・明示prune | [実行モード](../../../compiler/execution/reference/execution-modes.md) |

`test` の参照先は、標準の値 API・言語構文と、独立packageのadvanced testingの担当を読み分けるためのものである。旧原稿の `3-10-core-test-support.md`（計画中）は旧案名として残す。CLI runnerとこれらの契約との接続は[テストの選択と結果](#34-reml-test)および実行台帳 E19 の引き継ぎで照合する。

初期化では、共通の実行文脈とマニフェストを必要とする条件を分ける。

| 対象・条件 | 初期化の契約 |
| --- | --- |
| すべてのサブコマンド | 共通の初期化ルーチンで `RunContext` を構築する |
| workspaceを入力とするコマンド | `reml.toml` の探索・整合性確認を行う。この処理はworkspaceを入力とするコマンドだけに適用する |
| workspaceに依存しないコマンド | `help`、`version`、`engine inspect` などにマニフェストを要求しない |
| 必要な初期化が失敗した場合 | `cli.init.failed` として一貫化し、フェーズ `Init` で終了する |

`RunContext` の具体的な構造と共通初期化の実装箇所、コマンド別の処理・診断との対応は実行台帳F531で照合する。表の共通契約と、現行CLIのすべての経路での適合確認を区別する。

<a name="11-設計原則"></a>

### 処理段階と診断の設計

[プロジェクトの目的](../../../docs/reference/project/project-purpose.md)が示す性能・安全性・段階的習得性を満たすため、CLI の設計では構造化診断を使い、入力の読み取りや順次検査は入力規模に対して線形時間を目標とする。

CLI が出力する診断は `CliDiagnosticEnvelope` を共通で用いる。最小構造と診断・監査の分担は [std.system §34・§34.1](../../../libraries/std/system/reference.md#34-stdsystemdiagnostics-cli-診断と監査)を参照する。

| エラーに付与する情報 | 役割 |
| --- | --- |
| `domain`・`phase` | エラーが属する領域と処理フェーズを明示する |
| `extensions` | ターゲットや DSL に関する情報を付与する |

実行パイプラインは `Input → Analyzer → Planner → Executor → Reporter` の5段で構成し、各段を冪等（idempotent）になるよう設計する。target 解決とフェーズ情報の担当は次のとおりである。

| 段階 | 担当 |
| --- | --- |
| `Planner` | `RunConfigTarget` を解決する |
| `Executor` | フェーズごとの `CliPhase` を供給する |

`RunConfigTarget` は target 解決結果をまとめる説明上のモデルである。構築・検証側と型検査側の責務、公開型や内部表現との区別は [型検査設定とターゲットの整合](../../../compiler/execution/reference/language-implementation.md#c8-runconfigtarget-と型検査の整合)を参照する。

線形時間性能の入力規模・対象操作、各段の冪等性を判定する状態・観測範囲と失敗後の再実行条件は、実行台帳F529で照合する。`CliDiagnosticEnvelope`・`CliPhase` と公式 CLI の出力形式・監査情報との対応は、同台帳F374・F398に引き継ぐ。これらの未確定な対応を、現在の全コマンド・全出力経路の適合確認済みという意味にはしない。

### LSP と Capability の入口

| コマンド | 段階・契約 |
| --- | --- |
| `capability list\|describe` | `experimental` な読み取り面。runtime/frontendの同一registry実装へprocess protocolで接続し、public dispatcher内に別registryを作らない |
| `lsp` | `stable` command。正準起動は `reml lsp --stdio` だけとする。public dispatcherはstdioを保持してfrontend serverへ委譲し、余分な引数は終了値 `2` で拒否する |

対応段階・help/guideとprocess protocol、関連コマンドの共有実装への接続は実行台帳F550に残す。fmt/checkのF544、project lifecycleのF537〜F541も併せて確認する。

<a name="2-マニフェスト統合"></a>

## プロジェクト設定とターゲット

<a name="21-ロードシーケンス"></a>

### マニフェストの読取りと検証

マニフェストを伴う `reml check`、`reml run`、`reml build` は、読み込みと構造検証を済ませてからソースを照合する。 `check` はプロジェクトディレクトリまたは `--manifest` でマニフェストを選べる。

| 順序 | 処理 | 結果・条件 |
| --- | --- | --- |
| 1 | `reml.toml` を読み込む | TOMLの構文エラーは `config.manifest.parse_error` を報告する |
| 2 | マニフェストの構造を検証する | 必須項目やバージョン範囲を検査して `ValidatedConfigManifest` を得る。実行・ビルドで依存を使う場合は、ここからlockを復元する |
| 3 | ソースとDSL宣言を照合する | 公開宣言、効果、権限、Stageを検査する。不一致にはマニフェストの項目とソース宣言を示す |
| 4 | 実際に使う設定を検証する | `run` はターゲット設定とCLIで解決した権限をマニフェストの要求と照合する。権限不足は `execution.capability.denied` を報告する |

公開APIでは `validate_manifest` が構造検証の成否を返し、`prepare_manifest` が検証済みの値を返す。CLIがマニフェストから読み取る権限は要求として扱う。実行時の付与には `--capability` またはターゲットの設定を使う。 [読み込みと検証の公開API](../../../libraries/std/encode/reference.md#3-stdencodemanifest-側の主要-api)

lockファイルの現行名は `reml.lock` である。旧原稿の `manifest.lock` と「`reml.lock` 仮称」という表記は履歴として扱う。現行の `reml.lock/1` と言語プロファイルの条件は[依存ロックの形式](#24-言語profileとedition境界)を参照する。存在判定・不整合時の停止と、復元するグラフ・現行CLIのproject contextとの対応もF534に残す。

<a name="24-言語profileとedition境界"></a>

### 言語プロファイル、エディション、依存ロック

新規projectは、`reml.toml` に次の言語identityを明記する。これは言語のprofile・version・edition・読取modeを表す。

省略された既存manifestは、移行互換として同じ既定値を読む。ただし、`reml new` とlock writerは省略形を生成しない。

```toml
[language]
profile = "reml.canonical"
version = 7
edition = "profile-7"
mode = "default"
```

`reml.lock/1` は、root projectと解決済みの各packageについて、同じ言語identityの4項目を保持する。manifestとlockの項目名は次のように対応する。

| `reml.toml` の `[language]` | lockの項目 | 上の宣言で使う値 |
| --- | --- | --- |
| `profile` | `profile_id` | `"reml.canonical"` |
| `version` | `profile_version` | `7` |
| `edition` | `edition` | `"profile-7"` |
| `mode` | `reader_mode` | `"default"` |

CLIのroot projectとdependencyは、current editionの `default` だけを選択できる。次の条件ではfail closedとする。

- profile IDまたはversionが一致しない。
- 未知のmodeまたは旧editionが指定される。
- manifestとlockでroot identityが一致しない。

`strict` と `legacy-reader` は廃止済みであり、受理しない。

ロックには、パッケージ名で並べた解決済みの版、成果物のチェックサム、言語identityを記録する。推移依存がある場合、`root_requirements` にマニフェストの直接依存を保持し、各パッケージの `dependencies` にその版が要求する依存条件を記録する。直接依存だけの旧形式では、各パッケージの `requirement` が直接依存の条件を表す。このJSON形式はパッケージAPIでも使用する。パッケージAPIのルートidentityは `validate` に渡した `PackageProfileId` を保持する。 [ロックのJSON Schema](../schemas/reml-lock.schema.json)

identityの省略を認める単位、readerの移行互換とwriterの明示出力、root・dependencyとlockの検証経路は実行台帳F538で照合する。既存manifestの読取り互換を、新規出力の省略許可や任意の旧editionの受理へ広げない。

<a name="13-クロスコンパイル支援"></a>

### ターゲットの指定と探索順

ターゲットの入力は `--target-json <path>` または `--target <name>` で指定する。両方を指定すると `cli.target.selector_conflict` となる。明示したJSONは起動ディレクトリを基準に読み込む。 `--target` で正準名 `native`、`wasm32-unknown-unknown`、`wasm32-wasip2` を指定すると組み込みのターゲットを選ぶ。 `--target profile:<id>` で明示的に名前付き定義を選べる。組み込み名以外の `--target <id>` も名前付き定義として扱う。CLI指定を省略すると、プロジェクト実行では `reml.toml` の `[execution].target`、その指定も省略すると `native` を使う。

名前付き定義は次の順に `<id>.json` を探し、最初に見つかった1ファイルの定義一式を採用する。プロジェクト内では `reml.toml` のあるディレクトリを探索起点とする。

| 順位 | 探索先 |
| --- | --- |
| 1 | プロジェクトの `.reml/targets` |
| 2 | プロジェクトの互換用 `profiles` |
| 3 | `REML_TARGET_PROFILE_PATH` のディレクトリ列を指定順に |
| 4 | `REML_TOOLCHAIN_HOME/profiles` |

環境変数の相対パスは起動ディレクトリを基準とする。定義の `capabilities` は正準IDの昇順とし、省略時は空集合として扱う。候補が見つからない場合は `target.profile.not_found` を返す。最初の候補がファイルとして開けない場合、JSONや定義が不正な場合、ファイルの `id` が指定名と異なる場合は、そのパスと原因を示して停止する。

ビルドと実行は、照会と同じ規則を使う。両版のoutcomeの `execution.target_resolution` には、指定内容を表す `selector`、正準ターゲット、採用した定義とパス、探索元の `origin` を記録する。ビルドプロファイルと実行プロファイルはそれぞれ独立した項目に、実際に選択したツールの版は `execution.toolchain.versions` に記録する。 `build --emit-metadata` にも、成功時のターゲット選択とツールの版を含める。 [ターゲット照会](#37-reml-target) [実行モードの選択と監査](../../../compiler/execution/reference/execution-modes.md#2-engineとprofile)

<a name="23-dsl-プロファイル連携"></a>

### DSL プロファイルとの照合

DSLの宣言とprofileの照合、未知capability、テンプレートへ反映する署名を次のように扱う。

| 対象・条件 | 契約 |
| --- | --- |
| `[dsl]` の宣言 | 記載された `capability` と `exports` を `DslCapabilityProfile` と突き合わせる |
| 未登録capability | `dsl.capability.unknown` として記録し、`--allow-unknown-capability` が無い限りエラー扱いにする |
| DSLコンパイルとテンプレート | `DslExportSignature` を参照し、`reml new` が出力するテンプレートに署名のstubを含める |

profile・互換レポートの責務は [std.system §27](../../../libraries/std/system/reference.md#27-stdsystemruntime-dsl-capability-utility)、manifest側のDSL metadataと効果の照合は [std.encode §2・§5](../../../libraries/std/encode/reference.md#5-dslmanifest-連携)を参照する。

`DslCapabilityProfile.sync` と公開操作、`capability` 表記とmanifestモデルの `capabilities`、結果を格納する `.extensions["dsl"]` の主体、現行のフラグ・署名stub生成との対応は実行台帳F391・F337・F430で照合する。ここで定める宣言の照合と、実行時のcapability付与を区別する。

<a name="22-キャッシュ管理"></a>

### マニフェストキャッシュの設計案

マニフェストのcacheは、保存先・キー・明示更新・利用の記録を分けて確認する。

| 対象 | 契約 |
| --- | --- |
| 保存先 | `ManifestCache` を `~/.reml/cache/manifest/<hash>.json` に配置する |
| キーの基準 | `hash = blake3(reml.toml + toolchain-revision)` とする |
| 明示更新 | CLIは `--refresh-cache` を提供し、利用者がcacheを手動で更新できるようにする |
| 利用の記録 | cache利用時は `CliDiagnosticEnvelope.summary.stats.manifest_cache_hit` を更新する |

`reml manifest sync` は将来追加する操作として想定する。上のキーに使う入力の表現、cacheの更新・失効条件、現行CLIでのフラグ受理と統計への接続は実行台帳F535で照合する。マニフェストのcacheとコンパイラ成果物のcacheは、担当する入力と契約を区別して読む。

<a name="3-サブコマンド仕様"></a>

## プロジェクトの作成・実行・検査

<a name="31-reml-new"></a>

### `reml new`

対応段階は `experimental` である。repositoryが管理する `minimal`（既定）または `lite` のassetを一時ディレクトリへ展開し、その後atomic renameする。`--dry-run` は検証のみ行い、filesystemを変更しない。その他のgallery templateは、assetと検証Gateが揃うまで受理しない。

| 入力 | 指定内容・条件 |
| --- | --- |
| `reml new <path>` | 指定パスに新規projectを生成する |
| `--template minimal` | 単一entryで、生成直後にgeneral native buildを検証できる既定template |
| `--template lite` | 学習・試作用の設定パーサーと、そのテストを生成する |
| `--dry-run` | テンプレート名と作成先を検証する |
| `--output human` / `--output json` | 作成結果をテキストまたはJSONで表示する |

両テンプレートに `reml.toml` と `src/main.reml` があり、`[build].entry` の初期値は `src/main.reml` である。作成したプロジェクトには `.reml/targets/native.json` を配置する。`lite` は `config.compatibility.json.profile = "json-relaxed"` と `dsl.lite.capabilities = []` で開始する。生成する `README.md` に実行例とテストの手順がある。

作成または検証に成功した場合のJSONは `reml.project-change/1` で、`path`、`template`、`applied` を返す。ドライランでは `applied` が `false` になる。作成先にファイルまたは空でないディレクトリがある場合は `cli.new.workspace_conflict`、対応していないテンプレート名には `cli.new.template_unavailable` を返す。

`core-app`、`std.concurrency.plan` を使う `pipeline`、`--dsl-entry` や `--audit-log` の追加は設計案として扱う。DSL テンプレートの構想は[学習用テンプレートの整備案](../../../docs/reference/ecosystem/community-content.md#22-テンプレート)、現行の操作例は[現行 CLI ガイド](../../../docs/guides/tooling/reml-cli-current.md)、旧原稿にあった設定名や診断の照合は実行台帳F537を参照する。

<a name="32-reml-add"></a>

### 依存の追加と更新（`reml add` / `reml update`）

対応段階は `experimental` である。`--offline-index <path>` で固定のインデックスを与える。`add` は直接依存と各版の推移依存を解決し、条件を満たす既存のロック済みの版を先に試す。保持できる版は、新規依存の選択を変えることで引き続き使える場合も保持する。新しく選ぶ版は、条件を満たす安定版を優先してSemVer順で選ぶ。マニフェストとロックは同じトランザクションで更新する。`--dry-run` は解決結果を表示する。

同じ要求で依存と成果物が希望する状態に達していれば、`reml.toml` と `reml.lock` の更新を省略して「変更なし」を表示する。JSONの `status` は `planned`、`applied`、`unchanged` のいずれかになる。`--audit-log PATH` は試行結果を記録する。

`add` と `update` の `--timings` は索引のバイト数、読み込みと解析、依存解決、コマンド内の処理の所要時間を個別に表示する。探索には試した候補数、バックトラック数、各上限を表示する。読み込みと順次検査の性能は対象のバイト数・件数を変えて測り、コンパイルと通信は個別に測る。成果物キャッシュが空の場合と再利用できる場合を個別に記録する。

`reml add --suggest [検索語] --offline-index PATH` は、レジストリ検索と同じ環境判定を使って適合するリリースを提案する。機能の一致度を優先し、同点では公開区分 `Stable` を優先する。機能や名前の一致、環境判定の根拠、過去30日のダウンロード数を表示する。実際に追加する場合は版を指定して `reml add` を実行し、解決した成果物を検証する。 [検索と推薦](registry-distribution.md#5-検索リコメンド)

入力と提供段階を、次のように読み分ける。

| 入力・機能 | 契約・提供段階 |
| --- | --- |
| `reml add <package>[@<constraint>]` | SemVer互換の制約を受け付ける。例は `~1.2`、`^0.5`、`>=1.0,<2.0` |
| `--replace OLD` | レジストリの移行案内に記載された移行先を明示指定した場合に、旧依存を新依存へ置き換える。マニフェストとロックを同じトランザクションで更新する |
| `--allow-prerelease` | 新たに選ぶ候補にプレリリースを含める。条件を満たす安定版を優先する |
| `--allow-downgrade` | 解決済みの依存の版を下げることを許可する |
| `--max-candidates N` と `--max-backtracks N` | 試す候補数と、候補の失敗後に次の候補を試す回数をそれぞれ制限する。CLIの既定値はともに10000 |
| `--git <url>` / `--rev <sha>` | Git由来の依存を追加し、取得後の `hash` を `reml.lock` に保存する |
| `--registry <name>` | 複数レジストリ環境向けに、`registry` セクションのaliasを参照する |
| Git・registry指定とnetwork取得 | `--git` / `--rev` / `--registry` とnetwork fetchは `planned` である。現在のexperimental実装で、成功するstubとして扱わない |

依存の解決と取得に関する処理は、次のとおりである。

| 処理 | 結果・条件 |
| --- | --- |
| `Resolver` による依存グラフの再構築 | 競合時は `resolver.conflict` を生成する。提案する解決策を `extensions` の `alternatives` に格納する |
| 依存のインストール | `downloads/` のcacheを利用し、`hash` が一致しなければ再取得する |

更新結果とsource buildの要否は、次のように報告する。

| 条件 | 出力 |
| --- | --- |
| 成功 | `reml.lock` を更新し、差分を `CliDiagnosticEnvelope.summary.changes.dependencies_added` に列挙する |
| source buildが必要なpackageを追加 | `requires_source_build = true` を検知して警告を表示し、利用者に `--allow-source-build` の利用を促す |

pluginの依存追加と実行有効化は、担当を分ける。

| 操作 | 責務 |
| --- | --- |
| `reml add` | 依存解決とlock更新 |
| `reml plugin install` | pluginの実行有効化。Capability登録、署名の最終判定、sandbox適用を行う |

オフラインインデックスの `packages` は、パッケージ名から版のリストへの対応を持つ。各版は `version` と `checksum` を持ち、`dependencies` に推移依存の条件を指定できる。`artifact` がある場合はインデックスのディレクトリを基準に取得する。`yanked` が真の版は新規の候補から除く。 実行台帳F539

#### `reml update`

`reml update PACKAGE[@REQUIREMENT] --offline-index PATH` は既存ロックに含まれるパッケージのうち、指定した対象を優先して新しい候補から解決する。他のパッケージは引き続き条件を満たす既存の版を優先する。直接依存で `@REQUIREMENT` を指定するとマニフェストにもその条件を反映する。推移依存の指定条件はその更新に適用する。省略時は現在の依存条件を使う。

`--dry-run` には変更前後の版、対象の指定や依存条件などの変更理由を表示する。`--output json` では `changes` と更新後に得られる `lock` を返す。依存条件の競合は `resolver.conflict`、ダウングレードの許可不足は `resolver.downgrade_permission_required`、探索上限は `resolver.limit_exceeded` として区別する。ダウングレードの診断には、影響を受けた依存と、元の版が満たせない条件がある場合はその依存元と条件を表示する。失敗とドライランでは `reml.toml` と `reml.lock` を保持する。

`--expected-lock-sha256 SHA256` を指定した更新では、読み取った `reml.lock` のハッシュを照合する。書き込み時はプロジェクトのロックを取得してから再度照合する。不一致の場合は `RevisionMismatch` と期待値・現在値を表示し、現在のロックを読み直すよう案内する。

<a name="33-reml-build"></a>

### `reml build`

source fileに加え、project directoryと、引数省略時のcurrent workspaceを受理する。project buildでは `build.entry` を解決し、fallbackとして `dsl.lite.entry` を使う。manifestとlockの依存集合が異なる場合は、`manifest.lock.outdated` でcodegen前に停止する。

project directoryを入力する場合、sourceの収集とfrontendへの受け渡しには次の条件を適用する。

- `build.source_root`（既定値 `src`）配下の `.reml` を決定的なpath順で収集する。探索中はsymlinkを追跡しない。`build.entry` と `build.source_root` の相対パスは `reml.toml` のあるディレクトリを基準とする。そこから収集する場合は `source_root = "."` を指定する。
- entryを先頭に置き、残りをsource moduleとして同じfrontend requestへ渡す。
- 依存ロックを指定した場合もすべてのsource moduleを検査し、各moduleの依存導入を同じロックで解決する。
- source root外のentryはcodegen前に拒否し、起動ファイルと収集ディレクトリを示す。複数ファイルの結合時に `module` 宣言が欠けていれば、対象ファイルと `module app.math` のような追記例を示す。重複する宣言、未知・非公開item、禁止された初期化cycleもcodegen前に拒否する。通常関数のcycleは許可する。

ビルドの入力オプションは次のとおりである。

| 入力 | 指定内容・条件 |
| --- | --- |
| `--target <profile>` / `--target-json <path>` | どちらかを指定できる。両者は排他である |
| `--emit-metadata <path>` | 成果物ディレクトリに保存する `build-metadata.json` と同じ `RunArtifactMetadata` を、指定したパスにも書き出す |
| `--profile (dev\|release\|custom)` | ビルドの最適化レベルを指定する |
| `--target` の解決 | [ターゲットの指定と探索順](#13-クロスコンパイル支援)に従って解決し、採用元を監査に記録する |
| `--trait-lock <path>` と `--trait-artifact <path>` | `package(Alias)` の参照先を解決し、ロックで検証した配布用environmentにあるシグネチャ・呼び出しの効果・効果の確定状況を型検査に使う。`--trait-artifact` は依存先ごとに指定できる。ロックのない依存導入は `language.package.lock_required` を報告する。hostとwebの導入では `profile.artifact.required` で必要なパッケージIDを示す |
| `--trait-code-artifact <path>` | 検証済みenvironmentと対になるMIRを結合する。使用する依存関数の実行コードが欠けていると `language.package.code_missing` を報告する |

処理段階、互換性、成果物とcacheを分けて確認する。

| 対象 | 処理・条件 |
| --- | --- |
| フェーズと統計 | `phase = Parse → TypeCheck → Effect → Codegen → Artifact` を割り当て、各フェーズの診断数・所要時間を `summary.stats` に記録する |
| targetと標準ライブラリ | `TargetProfile` と `StdlibVersion` の整合性を検査し、齟齬があれば即時停止する |
| 配布用成果物 | `targets = [...]` metadataを付与し、`publish` が再利用できるよう `artifact` ディレクトリを整備する |
| native buildの更新 | link後のprogramを実行しない。既存artifactを退避してtransactional commitで更新する。更新するバイナリのSHA-256をトランザクション内で記録する |
| runtime profileの選択 | host・webのネイティブ提供元への参照がある場合、プロファイルID、提供元、実行対象、成果物形式を表示する。`runtime_profiles` にプロファイルID、提供元、実行対象を記録する |
| source moduleとcache | source module集合の相対pathとcontent digestをcache keyに含める。body・signatureの変更、追加・削除・rename、探索順契約の変更でcacheを無効化する。失敗buildでは、前回成功artifactを今回の成果として公開しない |

プロジェクトのビルド記録 `reml.run-artifact/1` は、エントリ、ソースの相対パスと内容、実効マニフェスト設定、解決済みロックと依存成果物、明示した外部ビルド入力をバイナリのダイジェストに結び付ける。コンパイラと標準ライブラリの版、ターゲットの解決結果、ビルドプロファイルと最適化設定も記録する。リポジトリの説明文と配布用文書は、配布物の入力として記録する。文書が明示されたビルド入力でもある場合は、その内容もバイナリの照合に使う。

ビルド結果は、次のように報告する。

| 条件 | 出力 |
| --- | --- |
| 正常終了 | `cli.build.success` を `severity = Info` で報告し、`summary.stats.artifacts` に生成物一覧を格納する |
| `--allow-abi-drift` 未指定でABI不一致 | `Error` として終了コード `1` を返す |

projectの収集・module検査・target解決から実行要求への接続、上のフェーズ/統計と内部実行段階・公開metadata/診断の対応は実行台帳F540で照合する。nativeのtransaction、失敗時の成果物・metadata、source集合とcache経路の対応は同台帳F541に残す。target探索のF532、共通出力/終了のF536、[実行モードの共有契約](../../../compiler/execution/reference/execution-modes.md)も併せて読む。

<a name="311-reml-run--reml-engine--reml-cache"></a>

### 実行・エンジン情報・キャッシュ

実行、実行方式の確認、実行成果物cacheの管理を、次のコマンドで行う。

| コマンド | 入力と契約 |
| --- | --- |
| `reml run` | 入力を渡し、`--engine` と `--profile` で実行条件を選ぶ。 [ソース入力](../../../compiler/execution/reference/execution-modes.md#21-source入力) [エンジンと実行条件](../../../compiler/execution/reference/execution-modes.md#2-engineとprofile) |
| `reml engine inspect --output json` | 配布された実行ファイルが提供するエンジンの利用可否を取得する。 [利用可否のデータ形式](../../../compiler/execution/reference/execution-modes.md#10-descriptor--outcome-v2) |
| `reml cache inspect\|prune [--cache-dir <path>]` | execution artifact cacheと、モジュールの検査結果の保存を扱う。`--cache-dir` を省くと既定のキャッシュルート（`REML_CACHE_DIR` か `~/.reml/cache`）を使う。`prune` はwrite capabilityと監査の対象とし、対象のdirectoryの外を探索・削除しない |

エンジンの利用可否の報告、実行時の拒否、キャッシュの権限・監査・探索範囲と現行経路の対応は実行台帳F551で照合する。

<a name="37-reml-target"></a>

### `reml target`

この管理コマンド群は `experimental` である。照会は `--output json` で構造化出力を選べる。

| 操作 | 入出力と検証 |
| --- | --- |
| `list` | 名前付き定義を列挙する。同名の定義は探索順で採用したものを表示する。 |
| `show <name>` | ビルド・実行の `--target` と同じ規則で解決する。指定名、正準ターゲット、採用元を表示する。 |
| `show --target-json <path>` | ビルド・実行の `--target-json` と同じ明示パスを解決する。 |
| `scaffold <id>` | ワークスペースの `.reml/targets` に、指定したIDのJSONテンプレートを生成する。 |
| `validate <path>` | 指定したJSONファイルがターゲットプロファイルの形式と制約を満たすか検査する。 |
| `sync <id>` | `REML_TOOLCHAIN_HOME/profiles` の定義を検証し、ワークスペースの `.reml/targets` に取り込む。 |

`show` のJSONには `selector`、`canonical_target`、`source`、`origin`、`profile` が含まれる。組み込みターゲットの `source` は `canonical`、`profile` はnullとなる。名前付き定義の `source` は採用したファイルの絶対パスとなる。 `origin` は `builtin`、`explicit_json`、`project`、`compatibility`、`environment`、`toolchain` のいずれかを示す。解決失敗時のJSONは `valid: false` と `diagnostics` を含む。 [探索順と診断](#13-クロスコンパイル支援)

<a name="38-reml-toolchain"></a>

### `reml toolchain`

`list`、`install`、`update`、`prune`、`verify` は実験段階の管理操作である。取得元、署名、格納先、キャッシュを削除する範囲は[ツールチェーンの導入と更新](../../reference/developer-toolchain.md#3-toolchain-配布とターゲット管理)を参照する。コマンドと出力形式の照合は実行台帳F547で追跡する。

<a name="313-reml-language-profile--reml-language-migrate"></a>

### 言語プロファイルの照会と構文移行

2つのコマンドは、共有registryの確認と、sourceの移行情報の取得を担う。どちらもworkspace非依存かつofflineで決定論的に動作し、現在の実装段階は `experimental` とする。

| コマンド | 入力と出力 |
| --- | --- |
| `reml language profile` | 共有registryの `reml.canonical-language-profile/1` をJSONで返す。`--compact` はprofile identity、edition、canonical entry、compatibility entryの機械処理向け射影を返す。CLI内に別の正準名一覧を複製しない |
| `reml language migrate [--report json] <source>` | sourceをparserで解析し、互換構文の位置、role、compatibility entry ID、正準置換候補、FixIt安全性を `reml.canonical-migration-report/1` として返す |

移行reportのschemaの正本は[canonical migration report Schema](../schemas/canonical-migration-report.schema.json)とする。reportを読むときは、解析状態と置換の安全性を次のように確認する。

| 確認する情報 | 契約 |
| --- | --- |
| 入力の同一性・解析と移行の状態 | 入力sourceのSHA-256とparse完了状態を含み、`canonical` と `migration_required` を区別する |
| 意味解析が必要な置換 | 基本型の旧表記や path/member 表記は、型・名前解決が必要な候補として扱う。`canonicalReplacement` は `null`、`fixitSafe` は `false` とする |

`Int32` や `Str` の出現箇所は移行レポートで確認できる。LSP は旧名と正準名が同じ組み込み型を指す場合に、明示的なコードアクションで置換を提案する。たとえば `type alias i32 = u8` が有効な位置では `Int32` を `i32` に置き換えると意味が変わる。通常の `reml fmt` と `reml fmt --check` は型名の移行を行わない。 [基本型の名前解決](../../../spec/values/values-and-types.md#a1-プリミティブ基本型)

registryからの射影、parserの観測、reportの状態/位置/安全性と現行writer・Schemaの対応は実行台帳F555で照合する。language identity全般のF538、共通optionのF536とも接続する。

<a name="35-reml-fmt--reml-check"></a>

### `reml fmt` / `reml check`

整形の書戻しと、検査結果の出力を次のように区別する。

| コマンド・条件 | 動作 |
| --- | --- |
| `fmt` | `PATH ...` の整形結果を書き戻す。`--stdin` では標準入力を整形する。 |
| `fmt --check` | 入力を読み取り、整形差分があれば報告する。`--report json` は `reml.formatter/1` を出力する。 |
| `check` | 構文、型、効果などを検査し、診断を指定形式で出力する。 |

共通化の案では、検査の監査イベントを NDJSON で保存し、`formatting.changed_files` と `linting.violations` を `summary.stats` に集約する。現行の出力形式は[出力モード](#41-出力モード)、整形の処理境界は[フォーマッター](../../reference/developer-toolchain.md#21-フォーマッタ)を参照する。

上の出力・監査・統計契約と、現在のfrontendへの転送、formatter/checkの入力・結果の対応は実行台帳F544で照合する。共通出力/終了のF536、診断/監査のF398/F374とも接続する。

<a name="34-reml-test"></a>

### テストの選択と結果

`reml test` は第一級の `test` 宣言を選択して実行する。従来の `main` による動作確認は `--compat-main` で選ぶ。

生成するハーネス、エンジンの選択、既定の実行条件は[第一級テストの実行契約](../../../compiler/execution/reference/execution-modes.md#第一級テストの実行)を参照する。

<a name="7-reml-test-第一級test選択契約"></a>

#### 第一級テストの発見・選択・実行結果

##### 一覧と対象の選択

第一級test laneでは、一覧の取得と実行対象の選択に次の指定を使う。

| 指定 | 契約 |
| --- | --- |
| `reml test --list --report json [PATH]` | body、fixture、module initializerを実行せず、静的descriptorを列挙する |
| `--id ID` | 完全一致する正準selector |
| `--filter TEXT` | 人間向けの部分一致 |
| `--tag TAG` | tagによる選択 |

selectorは `path/package -> cfg -> ignore -> tag -> ID/filter -> shard` の順に適用し、各段階の件数をreportへ残す。0件選択は終了値 `2` とし、明示的な `--allow-empty` だけが成功を許す。再現commandの正本はshell文字列ではなくargv配列とする。

`@ignore` を付けた宣言は既定の選択から外す。`--id` でその宣言を個別に指定したときは `skipped` とし、JSONとNDJSONにIDと理由を記録する。このときテスト本体は起動せず、NDJSONの `test_finished` に `skipped` を記録する。`--ignored` を指定すると本体を実行する。構文・型検査に失敗した入力には、sourceのパスとコンパイラの診断を返す。

発見した宣言を選択段階で除外した場合、結果の状態は `excluded` になり、理由は最初に適合しなかった段階の `ignore`、`tag`、`id_filter`、`shard` のいずれかになる。選択後にsuite期限が切れ、本体を開始できなかったケースの状態は `not_run`、理由は `suite_timeout` になる。試行の実行中にエンジンがsuite期限切れを報告した場合は、その試行の失敗として記録する。再試行前に期限が切れた場合は、直前の試行結果と履歴を保持し、ケースの理由に `suite_timeout` を記録する。suite期限による中断を含む実行は終了値 `1` を返す。

`--io-fixture PATH` は、ネイティブターゲットの第一級テストで、選択した各テストと再試行に独立したメモリファイルを与える。MIRと、対応ランタイムを使うmacOS arm64のAOTで利用できる。ファイルの初期値、操作ごとの失敗、対応入口とレポートは[I/Oフィクスチャの契約](../../../libraries/std/io/reference.md#34-テストのファイルioフィクスチャ)に従う。

第一級テストの `--experimental-effects` と `--effect-stage STAGE` は、対象の一覧取得、MIRの検証実行、AOTテストのコンパイルに適用する。標準 `Io` の例では `--experimental-effects --effect-stage beta --capability runtime.io` を指定する。実ファイルへ委譲する場合の個別権限と対応エンジンは [Io効果の契約](../../../libraries/std/io/reference.md#31-効果ハンドラ正準-api計画-api) に従う。

##### 前回の失敗の再選択

`--failed` は、次の履歴から得たIDを同じselectorへ入力する。

| 対象・条件 | 扱い |
| --- | --- |
| 履歴の保存先 | source隣接の `target/reml/test-last-report-v2.json` |
| 復元するID | 直前の `failed`、`flaky`、`infrastructure` |
| 履歴の欠落 | `test.selection.failed_history_unavailable` でfail closedとする |
| schemaまたはJSONの不正 | `test.selection.failed_history_invalid` でfail closedとする |
| `--id` との併用 | ambiguousとして拒否する |

aggregate reportは、一時fileからrenameして更新する。選択順・件数・履歴読取りと保存の対応は実行台帳F565で照合する。

##### 安定したテスト ID

stable IDのowner部分は、sourceの種類に応じて選ぶ。

| source | owner部分 |
| --- | --- |
| package source | 既存の `PackageIdentity::canonical_id()` |
| standalone source | `workspace::<normalized-workspace-relative-path>` |

ID全体は `<owner>::<module-path>::<test-identifier>` とする。source hashは再現情報へ入れ、IDには入れない。従来のsource-`main` smokeを第一級discoveryへ暗黙に混在させてはならない。移行期間は `--compat-main` でのみ選択する。owner・module・pathの組立てと互換laneの対応は実行台帳F566に残す。

##### イベントと結果のデータ形式

出力の役割ごとに、次のprotocolを使う。

| 出力 | protocol | Schema |
| --- | --- | --- |
| 静的な一覧 | `reml.test-discovery/1` | [discovery](../schemas/test-discovery.schema.json) |
| 進行中のNDJSON | `reml.test-event/2` | [event v2](../schemas/test-event-v2.schema.json) |
| 集約JSON | `reml.test-report/2` | [report v2](../schemas/test-report-v2.schema.json) |
| 発見・コンパイル・選択・準備段階でレポートを生成できない場合 | `reml.test-run-error/1` | [開始前の診断](../schemas/test-run-error.schema.json) |

event writerは各行をbounded serializeして直ちにflushし、consumerの切断をinfrastructure failureとして扱う。reportには、次の情報を保持する。

- selection各段階の件数とattempt history。
- `flaky`、`unsupported`、`infrastructure`、`not_run`、`excluded` の独立した件数。`selected` は `excluded` を除いた件数。
- argv、hash、engine、profile、target、capability、環境key。
- seed、shuffle、shard、三種timeout。

集約JSONの `attempts` は各試行の状態、報告された診断コード、添付を保持する。後続試行が成功して `flaky` になったケースも、初回の失敗と添付を試行番号でたどれる。`test_finished` を読む集計処理は、イベントの添付を該当する試行に復元する。

開始しなかった `skipped`、`not_run`、`excluded` のケースは、集約JSONで `attempt: 0` と空の `attempts` を持つ。NDJSONの `test_started` は、本体の実行へ進む時点で通知する。開始しなかったケースは `attempt: 0` の `test_finished` で通知する。再試行前に期限が切れた場合の通知も `attempt: 0` とし、集計時に先行の試行履歴を復元する。

表形式・生成テストの子ケースは `<test-id>#<case-id>` を使う。親のテスト本体と子ケースをまとめて実行した場合、レポートの結果件数は親と子を含み、静的な選択件数は発見した宣言を数える。子ケースIDで選ぶと、対応するケースのコールバックを実行し、結果には同じ子ケースIDを使う。 [子ケースと再現用の添付](../../../libraries/std/tools/reference.md#53-snapshotとgoldencase)

集約レポートやイベントストリームを生成する前の失敗時は、JSON・NDJSONともに開始前の診断を1件出力する。元のID指定、入力、失敗した段階、診断を保持し、選択まで到達した場合は選択の各件数も記録する。終了値は `2`。第一級テストのNDJSONでは `run_discovered` に選択段階の件数、`test_finished` に取得できた失敗段階、`run_finished` にシードを記録する。これらのフィールドを持たない旧v2ストリームは、該当情報が未観測として扱われる。

CIとIDEでは同じ集計処理を使う。CIでは `reml_test_summary REPORT_PATH [PROCESS_EXIT_CODE]` で公開出力を読み取れる。標準入力を使う場合はパスを `-` とする。互換 `main` の候補・起動件数、第一級テストの宣言・選択件数、観測できた検査・操作件数を個別に記録する。互換v1の個別検査イベントは集約レポートの検査明細と同じものであり、重ねて計上しない。第一級テストの検査件数はケースごとの最終試行に記録された件数とし、NDJSONから取得した先行試行の添付と出力は履歴に保持する。取得できない数値は `null` とし、観測された0件と区別する。

v1 readerとsource-main v1 compatibility reportは、移行期間中維持する。protocolの版、writerの上限/flush・切断処理と情報保持の対応は実行台帳F567で照合する。既存のF542/F543、testingのF527/F528も保持する。
#### 互換 `main` スモークテスト

`reml test --compat-main` は、入力の `main` が公開の実行経路で動作することを確認する。

| 入力 | 契約 |
| --- | --- |
| 互換 `main` での絞り込み | 互換経路の指定と、過去に記述された glob 形式との対応は F542 で追跡する。第一級テストの `--filter TEXT` は[一覧と対象の選択](#一覧と対象の選択)に従う |
| `--engine <aot\|llvm_jit\|mir>` | 各sourceを実行するengineを選ぶ。省略時は `mir` |
| `--profile <normal\|deterministic\|debug\|const>` | 実行profileを選ぶ。smokeの省略時は `normal`。第一級テストの既定は `deterministic` であり、`normal` は明示した場合に選ぶ（[エンジンと実行条件](../../../compiler/execution/reference/execution-modes.md#2-engineとprofile)） |
| `--capability <name>` | 実行要求へ明示Capabilityを追加する。LLVM JITの `jit` も暗黙には付与しない |
| `--env <KEY=VALUE>` | testから選択engineへ再現可能な環境入力を転送し、reproduction commandとJSON optionsにも保存する |
| `--target` 系 | `build` と同一仕様。選択中のlaneでの受理・解決との対応はF542で照合する |
| `--runtime smoke` / `--runtime emulator=<name>` | 実行環境を切り替えるための入力。emulatorの対応を含む現在の受理範囲はF542で照合する |

smokeでは、sourceの検査と `main` の実行、観測した件数を分けて扱う。

| 段階・条件 | 処理と制約 |
| --- | --- |
| sourceの検査と起動 | 各sourceをfrontendで検査した後、同じ公開 `reml run` を子processとして選択engine・profileで起動する。frontend検査だけを `passed` としてはならない |
| discoveryと実行件数 | source一件をmain smoke case一件としてdiscoverする。`ExecutionOutcome` がmain実行への到達を示す場合だけ `executed_count` を増やす。main未解決、engine/toolchain利用不能、outcome未発行は0件実行の成功にしない |
| eventの回収 | `std.tools.test` eventを回収できるcaseでは、観測したassertion・test operationだけをcountする。観測不能な件数をsource文字列から推測しない |
| エミュレーションを使用する場合 | `TargetCapability.coverage` を収集し、`summary.stats.emulator_runs` に記録する |

smokeの互換結果は `reml.test-report/1` とする。第一級testの `reml.test-report/2` とは版・case単位・集計を区別する。v2 の契約は[第一級テストの結果](#7-reml-test-第一級test選択契約)を参照する。

| v1結果の情報 | 内容 |
| --- | --- |
| caseの段階と終了 | `source_checked`、`harness_accepted`、`main_executed`、program termination/exit、diagnosticを分離する。正常にmainが終了したときの `termination` 正準語彙は `exited` |
| summaryと各caseの件数 | `discovered_count`、`executed_count`、`assertion_count`、`operation_count` を持つ |
| 表示形式 | 同じ結果からhuman/JSON/JUnitを射影する |

失敗の原因は、次のように区別する。

| 条件 | 結果の分類 |
| --- | --- |
| テストの失敗 | `failed` |
| 能力拒否 | `capability_denied` |
| 実行中のengine値契約違反 | `engine_error` |
| target拒否 | `target_failure` |
| runner/toolchain/outcome不足 | `infrastructure_error` |

入力・lane・既定値と現行parser/選択経路の対応は実行台帳F542に残す。outcomeの到達判定、event入力と件数、再現情報、report/表示形式への情報保存は同台帳F543で照合する。[toolsのtest event](../../../libraries/std/tools/reference.md)と[testing章](../../../libraries/std/testing/reference.md)も併せて読む。

#### スナップショットの候補と承認

スナップショットの候補生成には `reml test --update-snapshots --id TEST_ID --snapshot-name NAME --candidate FILE SOURCE` を使う。ソースを1つ指定し、再試行なしで第一級テストを実行する。候補の生成後もテストの終了状態を保持するため、不一致のテストは終了コード1を返す。生成した候補のSHA-256は標準エラー出力に表示する。

`reml test --apply-snapshot FILE --approve-digest SHA256` は承認済み候補を1件適用する。適用結果はJSONで出力する。検証済みの候補についてケースID、保存先、差分、承認したダイジェストを記録する。結果が `applied` または `already_applied` の場合は終了コード0、`rejected` の場合は診断と終了コード1を返す。 [標準ツールのスナップショット](../../../libraries/std/tools/reference.md#53-snapshotとgoldencase) [公式パッケージのスナップショット](../../../libraries/plugins/testing/reference.md#5-snapshot-filesystem-policy)

## レジストリ・公開・拡張

<a name="39-reml-registry"></a>

### `reml registry`

現在の実装段階は `experimental` である。CLIはレジストリのURLを確定し、表示してから認証する。通常はシステムのブラウザーを開く。HTTPS接続は明示の `--network-capability` を必要とする。ローカルの平文HTTP認証は `--local-test` を指定したループバック接続で使える。

| 操作 | 処理と出力 |
| --- | --- |
| `reml registry list` | 利用可能なレジストリを表示し、`default`、`auth`、`mirror` 情報を提供する |
| `reml registry login <alias\|URL>` | 対話ではOIDCの認可コードとPKCEを使う。`--ci` は登録済みワークフローのOIDCアサーションを短命の資格情報に交換し、`--pat` は端末の非表示入力または `--token-env NAME` で渡されたPATを使う |
| `reml registry sync` | レジストリ側のメタデータとローカルキャッシュを同期し、結果を `summary.stats.registry_cache_hit` として出力する |
| `reml registry search [検索語]` | `--offline-index PATH`、`--registry-dir PATH`、または `--registry URL` からリリースを検索する。取得した公開区分と、利用環境との適合および判定理由を表示する |
| `reml registry init` / `inspect` | 隔離レジストリを初期化し、管理者、公式表示、公開版と移行案内を確認する |
| `reml registry propose-transfer` / `accept-transfer` | 現管理者の申請と移管先の承認を記録する |
| `reml registry update-release NAME@VERSION` | `--registry-dir PATH` で選んだ隔離レジストリで `--operation deprecate\|promote\|restore\|yank` を実行する。現在の管理権限、`--deadline` のUNIX秒、`--expected-revision`、`--key` を照合する |
| `reml registry mutation-result NAME@VERSION` | `--key` で確定済みの結果を照会する。照会時点の権限を確認する。記録がない場合は `status = unknown` と最新状態の読み直しを案内する |
| `reml registry fetch` | 既存ロックの配布名、版、チェックサムで成果物を取得する。マニフェストとロックを保持する |

別名は `~/.reml/registries.toml` または `--config PATH` の `[registries]` で定義する。`publish` では `--registry-config PATH` を使う。資格情報は解決したURLで引き出す。別名のURLを変えた場合は変更先の資格情報が必要となる。

検索時に `--capability ID` を繰り返して、その呼び出しで承認済みとみなすCapabilityを指定できる。`--dsl-capability ID` と `--effect TAG` はリリースの機能を絞る。 `--runtime-version VERSION` は判定対象のRemlランタイムの版、`--no-wasm` はWasmを利用できない環境を指定する。`--registry URL` で通信する場合は `--network-capability` と `--audit-log PATH` を指定する。`--output json` は `reml.registry-search/1` の結果を返す。

対話認証の `--save` はOSの資格情報保管庫を使う。保管庫が利用できない場合はセッションで利用できる。対話端末では子シェル、`-- COMMAND ...` を指定した場合はそのコマンドと子プロセスがセッションになる。CIでは `REML_CI_OIDC_TOKEN` または `--token-env NAME` からアサーションを読み、`-- COMMAND ...` のセッションで資格情報を使う。

監査の既定先は `~/.reml/registry-audit.ndjson` で、`REML_CONFIG_DIR` または `--audit-log PATH` で変更できる。接続先、方式、認証結果を記録してから資格情報を有効化する。書き込みに失敗した場合は監査の原因を表示し、既存の資格情報を保持する。トークンは出力、診断、監査に含めない。 [レジストリ側の認証契約](registry-distribution.md#12-api-境界) 実行台帳F548

<a name="36-reml-publish"></a>

### `reml publish`

現在の実装段階は `experimental` である。検証だけを行う場合と、送信する場合の範囲を次のように分ける。

| モード・範囲 | 契約 |
| --- | --- |
| `--dry-run` | project、artifact metadata、manifest/lock digest、Ed25519署名planをnetworkなしで検証する |
| `--registry-dir PATH` に公開 | 隔離レジストリで公開元のトークン、名前空間と管理権限を検査し、版と成果物を記録する |
| `--registry URL` または `--registry alias` に公開 | HTTPSまたはループバックで接続する。リクエスト前に `--network-capability` と `--audit-log` を必須とする |

現行のオフライン検証では `--project`、`--metadata`、`--dry-run` と `--signing-key <hex>` を使う。`<hex>` は Ed25519 の32バイトの鍵を16進数で表した値である。レジストリの別名と資格情報は `registry login` と同じ接続先URLで解決する。 [レジストリ認証](#39-reml-registry)

公開前にビルド記録を現在の実効入力と照合し、記録されたバイナリのSHA-256を実際の成果物と比較する。入力の変更、記録の不足、バイナリの不一致があれば公開を停止し、該当する入力と必要な操作を示す。マニフェストのコメントは実効設定の照合に影響しない。

`--compatibility-level Stable|Preview|Experimental` はリリースの公開区分を指定する。指定時はビルド記録のターゲット、対応ランタイムの版、マニフェストの機能と要求Capabilityを、署名する配布情報の `discovery` に格納する。公開済みの版で公開区分を変更するには新しい版が必要となる。 [検索で利用する配布情報](registry-distribution.md#51-検索-api)

配布用の説明文や `README.md` などが変わった場合、照合できたバイナリを再利用して配布物の内容を更新し、公開要求に署名する。`--dry-run` は配布内容と各ファイルのSHA-256、変更した配布入力、バイナリを再利用できるか、配布物を再生成するかを表示する。

公開には `[project].license` のSPDX式が必要である。`--dry-run --registry-dir PATH` は隔離レジストリと同じ同梱物、規則、個別例外を使い、判定結果と適用した版を表示する。ライセンス判定で拒否または審査保留となった場合は終了コード1を返し、成果物を登録しない。 [配布ライセンスの契約](registry-distribution.md#43-ライセンスと法令遵守)

`reml registry sync-license-policy --registry URL --cache PATH --license-trust TRUST --network-capability --audit-log PATH` は、公開先から署名付きポリシーを取得し、指定した信頼鍵で照合して保存する。`publish --dry-run --license-policy PATH --license-trust TRUST` は通信せず、検証した保存版の版と判定を返す。保存版を確認できない場合の `unverified` は、規則によって要審査と判定された `review_required` と区別する。

`publish --dry-run --check-registry --registry URL --network-capability` は公開先で判定だけを行う。`--previous-license-check PATH` に保存した事前判定を渡すと、公開時に版、配布内容、規則や例外による判定の差を表示する。

`--release-policy POLICY.json --release-evidence REQUEST.json` を指定すると、公開要求の送信前に実際の成果物をv3の公開ポリシーで照合する。署名付き例外承認を用いた場合は監査に元の検査結果と公開判断を記録する。 [公開検査の契約](../../../docs/reference/ecosystem/risk-governance.md#7-local-release-verificationとunknown-governance)

送信後に応答が途切れた場合は、同じバイト列と同じ冪等性キーを使って一度再送する。監査には各試行の結果、冪等性キー、通信にかかった時間を記録する。レジストリで確定済みの要求は変更なしの受領証を返す。 [レジストリの再送契約](registry-distribution.md#32-検証規則)

公開処理では、次の順序で成果物とメタデータを扱う。

| 順序 | 処理 |
| --- | --- |
| 1. 成果物の用意・検証 | `build` フェーズを再実行するか、既存成果物を検証する |
| 2. target情報の検証 | `RunArtifactMetadata` から `targets` 配列を収集し、`hash` と `signature` を検証する |
| 3. 送信と応答の保存 | レジストリへメタデータを送信し、応答の `publish_receipt` を保存する |

| 結果 | 出力 |
| --- | --- |
| 成功 | `cli.publish.success` を出力し、`summary.stats.targets_uploaded` にアップロード済みターゲットを列挙する |
| 失敗 | HTTPステータスを `extensions["registry"]` に含める |

current laneの機械可読契約とproduction側の公開手順は[公開と版の管理](registry-distribution.md#3-公開ワークフロー)を参照する。requestとreceiptの構造は[request Schema](../schemas/publish-request.schema.json)と[receipt Schema](../schemas/publish-receipt.schema.json)にある。署名plan、成果物の検証・送信、receipt保存・監査、上の診断/統計と現行経路の対応は実行台帳F545に残す。

<a name="310-reml-plugin"></a>

### `reml plugin`

公開 CLI はレジストリ参照かローカルバンドルを受け付け、ランタイムに導入可否の判定を求める。

| 操作 | 役割 |
| --- | --- |
| `reml plugin install <plugin-ref>` | レジストリ参照を解決して導入する。 |
| `reml plugin install --dev --bundle <path>` | `dev` 環境の開発用バンドルを導入する。 |
| `reml plugin verify` | 取得元と検証結果を表示する。 |
| `reml plugin dry-run` | 導入可否と理由、適用予定の権限を表示する。 |

`--bundle` とレジストリ参照は排他的に指定する。`--offline` を使う場合の保存情報の検証、`--artifact wasm|native` による成果物の選択、`--output json` の結果形式は共通契約に従う。 [入力経路](../../../libraries/plugins/extension-plugin-runtime.md#21-配布導線) [成果物の選択](../../../libraries/plugins/extension-plugin-runtime.md#23-runtime_artifacts) [各操作の結果](../../../libraries/plugins/extension-plugin-runtime.md#3-導入アクション契約)

操作の対応段階は、次のように区別する。helpとguideでも同じ区分を示す。

| 段階 | 操作と範囲 |
| --- | --- |
| `experimental` | `install` / `verify` / `dry-run`。public dispatcherからfrontendのversioned process protocolへ統合済み |
| `planned` | 実装・監査Gateを満たすまでの `status` / `revoke`。`status` は登録済みpluginとCapability Stage・署名状態を列挙し、`revoke <id>` は対象pluginを無効化して `plugin.revoke` 監査イベントを記録する操作として計画する |
| `deferred` | `package` / `sign` / `test` |

入力経路・判定責務・新規入力と旧結果の境界は[拡張プラグインruntime](../../../libraries/plugins/extension-plugin-runtime.md)を参照する。現行のparser、frontend resolver、runtime manager、install state保存、応答/監査との対応は実行台帳F549で照合する。

<a name="312-callable-package-runtime-profile"></a>

[Reml プログラムからパッケージを扱う API](../../../runtime/profiles/package/reference.md)は、独立したランタイムプロファイルの契約を参照する。

<a name="4-出力形式と-ux"></a>

## 出力と終了コード

<a name="41-出力モード"></a>

### 出力モード

出力形式の意味を次に示す。対応する形式はコマンドごとに決まる。

| 出力形式 | 内容 |
| --- | --- |
| `--output human`（既定） | カラーリングを行い、TTYでは256色まで利用する。非TTYでは自動的にカラーを無効にする |
| `--output json` | コマンドに対応する JSON を出力する。診断主体のコマンドでは `CliDiagnosticEnvelope` を使い、照会などはそれぞれの版付き形式を使う。 |
| `--output ndjson` | 診断ごとに1行のJSONを出力し、ストリーミング処理に適合させる |
| `--output lsp` | Language Server Protocol互換の通知を生成し、IDEへのパイプラインに使用する |

| 現行コマンド | 選択できる形式 |
| --- | --- |
| `reml check` | `human`、`json`、`lsp`。`lsp-derive` は parse driver 専用。 |
| `reml build` | `--output` は受理しない。成果物の機械可読メタデータは `--emit-metadata` で書き出す。 |
| `reml publish` | `human` と `json`。 |
| `reml plugin install`、`verify`、`dry-run` | `human` と `json`。 |

共通化の案では `--output` や `--log-path` の指定を揃える。現行の形式、ログの指定、終了値はコマンド別の契約を確認する。第一級テストは `--report json` や NDJSON のイベントを、それぞれのテスト用形式で返す。 出力の追加と照合 F536 [テストのデータ形式](#イベントと結果のデータ形式)

#### プログラム出力の分離

`reml run` の機械可読な結果やイベントは `--outcome` と `--event-stream` で受け取る。出力先と標準出力・標準エラーとの境界は[プログラム出力とプロトコル](../../../compiler/execution/reference/execution-modes.md#プログラム出力とプロトコル)に従う。

#### プロセスの終了値

management/build/check系では、次の分類を使う。

| 終了値 | 分類 |
| --- | --- |
| `0` | `success` |
| `1` | `diagnostics/policy error` |
| `2` | `usage/infrastructure error` |

`reml run` の終了値は、プログラムの終了か、実行前の拒否や処理系の失敗かによって決まる。 [実行の終了種別と終了値](../../../compiler/execution/reference/execution-modes.md#終了種別と-cli-の終了値)

上の形式/既定・TTYカラー・envelopeと個別commandのwriterの対応は実行台帳F556、program stream/outcome/eventと終了値の対応は同台帳F557に残す。共通optionのF536、診断情報のF398/F374も併せて確認する。

<a name="42-フラグと環境変数"></a>

### フラグと環境変数

表示方法と、診断を失敗として扱う条件は、次のフラグで指定する。

| オプション | 対象 | 規則 |
| --- | --- | --- |
| `--summary (auto\|always\|never)` | サマリ行の表示 | 出力を制御する。`auto` はTTYの場合だけ表示する |
| `--fail-on-warning` | 警告による失敗 | `Warning` 診断が存在する場合も、終了コード `1` を返す |
| `--fail-on-performance` | 性能診断による失敗 | `Diagnostic.domain = Performance` が検出された場合は、失敗として扱う |
| `--color (auto\|always\|never)` | カラーリング | 色の使用を制御する |
| `--locale <tag>` | メッセージのロケール | ロケールを選択する。既定はシステムロケールとする |

ログ保存先とCLIキャッシュルートについては、環境変数の役割と未設定時の扱いを分けて読む。

| 環境変数 | 用途 | 未設定時 |
| --- | --- | --- |
| `REML_CLI_LOG` | ログ出力先ファイルを指定する | 標準エラーへ出力する |
| `REML_CACHE_DIR` | CLIキャッシュルートを指定する。空の値を設定すると、既定では何も保存しない | `~/.reml/cache` を使用する |

`--cache-dir` を付けない `reml build`、`reml run`、`reml check` も、モジュールの検査結果をキャッシュルートの `incremental/frontend` に保存し、次の検査で使う。入力が1つでも違えば使わないので、診断と生成物は変わらない。14日間使わなかったものと、合計512 MiB を超えた分は自動で消す。

フラグの受理とsummary・診断policyへの適用は実行台帳F558、環境値と明示引数・既定値の接続は同台帳F559で照合する。カラーと出力形式はF556、終了値はF557、共通optionの適用範囲はF536も参照する。

<a name="43-アクセシビリティ"></a>

### アクセシビリティ

エラーメッセージの構造と、ロケールの扱いには、次の条件を設ける。

| 対象・条件 | 要件 |
| --- | --- |
| エラーメッセージ | 番号付きリストを併記し、スクリーンリーダーが認識しやすい構造を保つ |
| 未対応のロケール | 英語へのフォールバックを保証する |
| `--locale` の指定 | 指定時の検証を行う |

番号付き表示、ロケールの検証、翻訳と英語フォールバックの実装・検証範囲は実行台帳F560へ引き継ぐ。診断情報の保持はF398/F374とも照合する。

<a name="5-セキュリティ監査要件"></a>

## 権限・監査・署名

<a name="51-capability-要求"></a>

### Capability 要求

現行の HTTPS による認証やリモート公開には、各コマンドで `--network-capability` を明示する。公開には監査ログも指定する。依存解決には固定したオフラインインデックスを使える。 [公開](#36-reml-publish) [レジストリ認証](#39-reml-registry) [依存追加](#32-reml-add)

CLI の権限とマニフェストを結び付ける共通化案は次のとおりである。

| 操作・条件 | 権限 | 確認と失敗・警告 |
| --- | --- | --- |
| `publish`、`registry`、`toolchain` サブコマンド | `SecurityCapability::NetworkAccess` を要求する | マニフェスト上で `capabilities.network = true` を確認できない場合は、実行前に警告を表示する |
| `add` による外部リソースのダウンロード | `SecurityCapability::FilesystemWrite` を確認する | CIモード（`REML_CI=1`）で未許可の場合は、即時失敗する |

capabilityの表記と公開型・manifest、実行前の確認と警告/拒否、currentの明示引数・offline経路の対応は実行台帳F561で照合する。publishのF545、toolchainのF547、registryのF548、addのF539とも接続する。

<a name="52-監査ログ"></a>

### 監査ログ

監査ログの共通化案と、公開・認証で使う監査ログの現在の条件を示す。

| 共通の規約 | 内容 |
| --- | --- |
| 指定 | 監査ログの保存先を `--audit-log <path>` で指定できるようにする |
| 形式 | ログをNDJSON形式で記録する |
| 記録内容 | `run_id`、`timestamp`、`command`、`phase`、`diagnostic_id` を含める |

`AuditEnvelope` の内容モデルは[std.system.audit](../../../libraries/std/system/reference.md#6-stdsystemaudit-auditenvelope)を参照する。上のログ形式への写像と、envelopeそのものの内容を区別する。

| `publish` / `registry login` の規約 | 内容 |
| --- | --- |
| `registry login` の監査 | 指定先または既定先に記録を要求する。`--local-test --allow-missing-audit` を明示した場合は、ローカル試験で監査先の指定を省略できる |
| `publish` の監査 | リモート公開では `--audit-log PATH` を要求する |

全サブコマンドの受理、必須ログとoverride、未指定時の警告と継続/停止、共通の記録内容と各writer・監査相関の対応は実行台帳F562に残す。F398/F374と、各操作のF545/F547/F548も併せて照合する。

<a name="53-署名と検証"></a>

### 署名と検証

packageの署名を付ける操作と、取得したartifactを検証する操作を分ける。

| 操作 | 署名・検証の規則 |
| --- | --- |
| `publish` | 現行 CLI は `--signing-key <hex>` の値を鍵として読み、公開で使用する署名を生成する。成果物とマニフェストの双方に署名を付与する仕様案の保存先は `targets[*].signature`。 |
| `add` / `build` | 取得したartifactを検証する。署名がない場合は `Warning` を通知し、`--enforce-signature` の指定時は未署名packageを拒否する |

pluginの署名検証ポリシーは、次の順序と既定値で解決する。

| 項目 | 規則 |
| --- | --- |
| 入力の優先順位 | `CLI 引数 > 設定ファイル > 環境変数 > 既定値` |
| 既定値 | `prod = Strict`、`dev = Permissive` |
| 本番での拒否 | `prod` で `Permissive` が検出された場合は失敗させる（fail closed） |

pluginのintegrity検査と暗号署名の境界は[plugin runtime §4.1](../../../libraries/plugins/extension-plugin-runtime.md#41-integrity署名-policy)も参照する。packageの署名対象/検証とplugin policyの全入力経路への対応は実行台帳F563へ引き継ぐ。F545/F548/F549も併せて照合する。

<a name="6-今後の作業"></a>

## 追補する文書と検証基準

次の項目は、今後整備する文書・検証基準である。

| 作業 | 整理する内容 |
| --- | --- |
| CLI optionの正式なリファレンス | `Appendix` として表を追加し、短縮形・環境変数との対応を整理する |
| `CliDiagnosticEnvelope` のJSON Schema | [既存の Schema](../../../compiler/frontend/schemas/diagnostic.schema.json)との対応を整理し、[診断出力フォーマット](../../../docs/guides/tooling/diagnostic-format.md)の整形・運用規約と同期する |
| 性能ベンチマーク | テストシナリオとしきい値を策定し、`build` / `test` の `--fail-on-performance` が参照する基準値を別途定義する |

Schemaと表示・運用の分担は[std.system §34.1](../../../libraries/std/system/reference.md#341-clidiagnosticenvelope-の最小契約)を参照する。旧案内の `../guides/cli-workflow.md` は履歴として残し、現在の同期先と既存guide・Schemaの残件を実行台帳F564で追跡する。性能基準はF558とも接続する。

> メモ: 本章は Draft から Working Draft へ移行した。個別サブコマンドの詳細実装例および JSON スキーマは次版で追加予定。

このメモは成熟度移行時の記録である。既存の契約・Schema・実装段階の確認と、上の整備作業を分けて扱う。
