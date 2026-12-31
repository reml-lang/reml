# レジストリと配布

<a name="registry--distribution"></a>

公開先の選択、パッケージの検索・公開・更新、プラグインの配布を扱う。コマンドの指定は[レジストリ操作](package-manager-cli.md#39-reml-registry)と[公開操作](package-manager-cli.md#36-reml-publish)を参照する。

<a name="0-仕様メタデータ"></a>

本文はドラフトである。現在の実験段階の CLI は、隔離ファイルレジストリ、試験用ループバック、HTTPS での認証とレジストリ要求に対応する。中央レジストリと一般公開サービスの運営、TUF による配布は整備計画に含む。 [公開手順](#3-公開ワークフロー) [配布基盤の整備計画](#7-ロードマップ)

| 調べたいこと | 参照先 |
| --- | --- |
| レジストリの取得経路、認証、接続障害の扱い | [接続先と認証](#1-レジストリアーキテクチャ) |
| 検索結果と対応環境の読み方 | [検索と推薦](#5-検索リコメンド) |
| 成果物を公開する、送信を再開する、公開済みの版を管理する | [公開と版の管理](#3-公開ワークフロー) |
| 名前空間、移管、ライセンスの条件 | [配布条件](#4-配布ポリシー) |
| プラグインのメタデータと導入経路 | [プラグインの配布](#プラグインの配布) |
| 操作の記録と脆弱性の通報 | [監査とアドバイザリ](#6-セキュリティ監査) |

<a name="1-レジストリアーキテクチャ"></a>

## 接続先と認証

<a name="12-api-境界"></a>

### 認証とメタデータ API

現在のレジストリ認証は、対話または CI の OIDC と、明示的に選択する Personal Access Token（PAT）を扱う。対話OIDCでは、レジストリURLに付けた `GET /auth/oidc` の `reml.registry-oidc/1` 応答から `authorization_endpoint` と `client_id` を取得する。CLIはブラウザーを使い、ループバックのリダイレクトで `state` を検証する。`POST /auth/session` の `oidc` 方式は、認可コード、リダイレクトURI、PKCE検証子、nonceを受け取り、レジストリが発行者と認可応答を検証する。 [ネイティブアプリのブラウザー認証](https://www.rfc-editor.org/rfc/rfc8252)

`POST /auth/session` の `ci_oidc` 方式は、Bearer認証に渡されたCIのOIDCアサーションを検証し、発行者、対象者、有効期限、登録済みワークフローの条件を照合する。`pat` 方式はBearer認証に渡されたPATの権限を検証する。応答は `access_token` と `expires_at_unix` を返し、CIの資格情報は15分以内に失効する。資格情報は実際のレジストリURLで管理する。再利用を選んだ場合はOSの資格情報保管庫に保存する。 [CLIの認証と監査](package-manager-cli.md#39-reml-registry) 実行台帳F570

#### メタデータ API の設計案

メタデータの照会は、用途に応じて次の入口を設ける案である。

| 方式 | エンドポイントと用途 |
| --- | --- |
| REST | `/v1/packages`、`/v1/search`、`/v1/advisories` を提供する |
| GraphQL | 大規模クエリ向けに `/graphql` を提供し、IDEがDSL情報を引き出せるようにする |

パッケージの応答内容は[メタデータ API の応答案](#21-基本構造)、検索は[リリースの検索と適合判定](#51-検索-api)、アドバイザリの公開は[脆弱性の通報と公開](#62-脆弱性通報)も参照する。

<a name="11-ハイブリッド構成"></a>

### 中央レジストリとミラーの設計案

中央レジストリとミラーは、次の役割を担う。

| 担当 | 役割 |
| --- | --- |
| 中央レジストリ（仮称 `registry.reml-lang.org`） | **正規メタデータ**と署名を管理する |
| 地理的に分散したミラー | 静的アーティファクトを配布する |

クライアントは `registry.json`（`~/.reml/registries`）に定義された優先順でエンドポイントを解決する。ネットワーク障害時は接続先をミラーへ切り替える（フェイルオーバー）。その際、`CliDiagnosticEnvelope.summary.stats.registry_failover` を更新する。

現在の接続先と操作条件は[公開手順](#3-公開ワークフロー)と[レジストリ操作](package-manager-cli.md#39-reml-registry)で確認する。上の接続設定・優先順・切替条件と統計出力の対応は実行台帳F569に残す。

<a name="13-耐障害性"></a>

### 障害時の取得と署名付きメタデータ

配布基盤の計画では、パッケージ一覧、バージョン、アドバイザリを TUF（The Update Framework）互換のメタファイルで署名し、キャッシュの改変を検知できるようにする。 [TUF の導入計画](#63-tuf-互換性検討)

基盤側の CDN とクライアントの差分同期は、次の役割を想定する。

| 対象 | 処理 |
| --- | --- |
| CDNレイヤ | 静的資産（`.remlpkg`、ドキュメント）の配布に利用し、オリジンサーバーの負荷を軽減する |
| クライアント | `ETag` と `If-None-Match` を使用して差分同期を行う |

プラグイン取得の現行実装では、上流でタイムアウトやサーバー障害が発生した場合、同じレジストリのミラーを設定順に試す。認証拒否と配布情報の署名不一致は、その時点で拒否する。資格情報は実際の取得先URLに対応するものを使う。

新規解決では、信頼する鍵で署名され、有効期限内で、前回受理した版以降の配布情報を使う。`ETag` と `304 Not Modified` で転送を省略できるが、受理した版や有効期限は変わらない。ロック済みの成果物は、期待するハッシュと現在の利用条件を満たせば保存版から取得できる。CLIと監査イベントには取得先、切替理由、配布情報の版と期限、署名・ハッシュの検証結果、上流の最新版を確認できたかを記録する。 [プラグインの配布導線](../../../libraries/plugins/extension-plugin-runtime.md#21-配布導線)

TUFの導入段階は[TUF の導入計画](#63-tuf-互換性検討)と[整備計画](#7-ロードマップ)、current transportとの区別は[公開と版の管理](#3-公開ワークフロー)を参照する。署名検証・キャッシュの改竄検知と、CDN・差分同期の具体的な検証条件は実行台帳F571に残す。

<a name="5-検索リコメンド"></a>

## 検索と推薦

レジストリのリリース情報を使って利用環境への適合を調べられる。依存の導入時には、選んだ版の成果物と権限を改めて照合する。

<a name="51-検索-api"></a>

### リリースの検索と適合判定

横断検索には、次のエンドポイントを使う。

`GET /v1/search?q=<query>&capability=<cap>&effect=<tag>`

検索対象は、パッケージ名、説明、DSLで宣言した機能やCapability、効果タグである。メタデータAPI全体での位置付けは[認証とメタデータ API](#12-api-境界)を参照する。

| 項目 | 契約 |
| --- | --- |
| 検索結果の単位 | パッケージ内のリリースごとに、版、公開区分、適合状態、判定理由、機能の一致、`score`、`downloads_last_30d` を表示する |
| `compatibility_level` の指定 | `publish --compatibility-level` で `Stable`、`Preview`、`Experimental` のいずれかを指定する |

検索APIの応答は `packages` にパッケージ名と各リリースの配列を持つ。同じ構造を `reml registry search --offline-index` と隔離レジストリの索引でも使う。各リリースは `version` と、取得できる場合は `description`・`downloads_last_30d`・署名対象の配布情報に由来する `discovery` を含む。`discovery` には `compatibility_level`、SemVerの対象範囲 `runtime`、成果物の `targets`、`required_capabilities`、`features`、`dsl_capabilities`、`effects` を格納する。ネイティブのターゲットはOSとアーキテクチャ、Wasmは `wasm32-unknown-unknown` または `wasm32-wasip2` で示す。必要なCapabilityがないと明示する場合は空配列を使う。

CLIは指定された環境のRemlランタイムの版、OS・アーキテクチャ、Wasmの利用可否、承認済みCapabilityを照合する。

| 適合状態 | 判定 |
| --- | --- |
| `compatible` 条件に適合 | 対応する成果物があり、必要なCapabilityを満たす |
| `requires_approval` 要承認 | 対応する成果物があり、未承認のCapabilityがある |
| `excluded` 対象外 | ランタイムやターゲットが対応範囲外、または公開取り下げ済み |
| `unverified` 未確認 | 適合に必要な情報を確認できない |

実際の導入・実行時には、選択した成果物とその利用時の権限を確認する。 [CLIのレジストリ検索](package-manager-cli.md#39-reml-registry) 実行台帳F582

<a name="52-レコメンド指標"></a>

### 推薦と表示する指標

DSLの提案と、その判断に使う類似度を次のように扱う。

| 対象 | 契約 |
| --- | --- |
| CLIでの提案 | `reml add --suggest` で環境と承認条件を満たすリリースを提示する |
| レジストリの返却情報（設計案） | `similar_packages` を返す |
| CLIの一致度 | 各検索語で機能・Capability・効果の一致、名前の完全一致、名前に含む語、説明に含む語の順に重く評価する。同点では `Stable`、`Preview`、`Experimental` の順を優先する |
| 参考指標 | 過去30日のダウンロード数を表示する。件数が提供されない場合は未確認とする |

コミュニティ評価の共有を導入する場合は、スターやレビューに対する審査の有無を `moderated` で示す。

検索APIの入力・返却項目は[リリースの検索と適合判定](#51-検索-api)を参照する。提案・類似度・評価情報の具体的な形式と、[CLIの依存追加](package-manager-cli.md#32-reml-add)との対応は実行台帳F583に残す。類似度と検索結果の `score` の関係や、`moderated` の値・審査基準は、名前だけから補わない。

<a name="2-パッケージメタデータ"></a>

## パッケージの配布メタデータ

各パッケージの応答に含める依存、成果物の対象環境、アドバイザリを示す。現在の公開要求と受領証には[公開と版の管理](#3-公開ワークフロー)の JSON Schema を使う。

<a name="21-基本構造"></a>

### メタデータ API の応答案

`GET /v1/packages/{name}/{version}` の応答は、次の構造に従う。これは省略を含むJSON応答の構造説明であり、JSON Schema文書ではない。`...` と `[...]` は内容の省略を表し、そのまま送受信するJSON値ではない。

```
{
  "name": "reml/std-pipeline",
  "version": "1.2.0",
  "summary": "Pipeline DSL primitives",
  "description": "...",
  "license": "MIT",
  "targets": [...],
  "dependencies": [...],
  "dsl": {
    "capabilities": ["core", "pipeline"],
    "exports": ["pipeline::compose"]
  },
  "advisories": [...],
  "signatures": {
    "package": "...",
    "artifacts": {"desktop-x86_64": "..."}
  }
}
```

`dependencies` は `name`、`constraint`、`kind`、`optional` を持つ。`kind` は `runtime`、`build`、`dev` のいずれかである。

`dsl` ブロックは、[std.system §27](../../../runtime/reference/diagnostics-audit-capabilities.md#27-stdsystemruntime-dsl-capability-utility)が定める `DslCapabilityProfile` と照合され、互換性判定の根拠となる。

この応答構造と、[現行CLIのoffline依存解決](package-manager-cli.md#32-reml-add)・[publish](package-manager-cli.md#36-reml-publish)で使うデータとの対応は実行台帳F572に残す。上の省略表現から、未記載の必須条件や既定値を補わない。

<a name="22-ターゲットメタデータ"></a>

### ターゲットごとの成果物

| フィールド | 型 | 説明 |
| --- | --- | --- |
| `profile_id` | `string` | `TargetProfile.id` を表し、`reml target list` と一致する。 |
| `triple` | `string` | LLVM triple（例：`x86_64-unknown-linux-gnu`）。`RunArtifactMetadata.llvm_triple` と突合する。 |
| `runtime_revision` | `string` | ランタイム互換リビジョン。CLI 側のランタイムと一致する必要がある。 |
| `stdlib_version` | `SemVer` | バンドル済み標準ライブラリのバージョン。`std.platform.system.env.resolve_run_config_target` が検証する。 |
| `capabilities` | `List<string>` | `TargetCapability` の文字列tokenを列挙する。名前の扱いは[std.system §22](../../../runtime/reference/diagnostics-audit-capabilities.md#22-stdsystemruntime-stage-と-capability-検証)に従う。 |
| `artifact` | `Url` | 当該ターゲット用アーティファクト（`.remlpkg`, `staticlib` 等）への署名付き URL。 |
| `hash` | `Digest` | `RunArtifactMetadata.hash`。`sha256:` などアルゴリズムのプレフィクスを含む。 |
| `format` | `string` | `"remlpkg"`, `"staticlib"`, `"cdylib"` 等。MIME の判定に用いる。 |
| `signature` | `Optional<string>` | Ed25519/Minisign 等の署名値。 |

レジストリは `profile_id` ごとにインデックス化し、CLIからの `GET` 要求に次のように応答する。

| 条件 | 応答 |
| --- | --- |
| ターゲットを提供している | 最適なターゲットを返す |
| ターゲットを未提供 | `targets = []` とし、`requires_source_build = true` を明示する |

現在のCLIが使うJSONの正本は、[target profile Schema](../schemas/target-profile.schema.json)と[成果物メタデータSchema](../schemas/run-artifact-metadata.schema.json)で確認する。上の `TargetProfile`・`RunArtifactMetadata` の項目、互換性検証とターゲット選択をcurrent形式へ対応付ける課題は実行台帳F573に残す。

<a name="23-セキュリティ情報"></a>

### アドバイザリと署名のメタデータ

アドバイザリとパッケージ署名は、次の情報を持ち、CLIの警告・監査に使われる。

| 情報 | 内容 | 利用する処理 |
| --- | --- | --- |
| `advisories` | `id`、`severity`、`affected`、`patched`、`references` を含む | CLIが `reml add` 実行中に警告を表示する |
| `signatures.package` | マニフェスト（`reml.toml` ベースのメタデータ）の署名 | `publish` クライアントが署名者情報を `AuditEnvelope` に記録する |

アドバイザリの公開は[脆弱性の通報と公開](#62-脆弱性通報)、監査イベントは[監査イベント](#61-監査イベント)も参照する。上の警告・署名対象・署名者情報と、[公開と版の管理](#3-公開ワークフロー)が区分するcurrent CLIでのデータ・出力との対応は実行台帳F574に残す。

<a name="3-公開ワークフロー"></a>

## 公開と版の管理

current experimental CLIで使うrequest・receiptと、正本のJSON Schemaを次に示す。

| メッセージ | schema | 正本 |
| --- | --- | --- |
| 公開request | `reml.publish-request/1` | [publish-request.schema.json](../schemas/publish-request.schema.json) |
| 公開receipt | `reml.publish-receipt/1` | [publish-receipt.schema.json](../schemas/publish-receipt.schema.json) |

検証だけを行う場合と、公開先へ送る場合のオプションは[CLI の公開操作](package-manager-cli.md#36-reml-publish)を参照する。

<a name="31-アップロードシーケンス"></a>

### 公開要求・転送・確定

| 順序 | 処理 |
| --- | --- |
| 1. 成果物の検証 | `reml publish` がビルド記録と成果物のSHA-256を照合する。公開先、パッケージ名、版、配布情報、成果物の名前・サイズ・ハッシュを冪等性キーに結び付け、公開要求に署名情報を添える |
| 2. 受領位置の確認 | 公開先URLに要求を送る。レジストリは要求を照合し、確定済みの受領証または `reml.publish-upload/1` の `received` を返す。検証済みの同一成果物がある場合はそのサイズと `reused` を返す |
| 3. 成果物の転送 | 公開先URLに付けた `/uploads/{key}` に残りを送る。各要求は `offset` とBase64の `data` を持ち、返された受領位置に続けて転送する。途中で応答が途切れた場合は公開要求を再送して現在の位置を確認する |
| 4. 公開の確定 | `/uploads/{key}/complete` で確定を要求する。レジストリは全バイト数、成果物のSHA-256、配布情報と適用条件を照合して公開記録と受領証を確定する |

転送中の `received` は受領済みのバイト数を示す。完了時の受領証は公開レコードの版、配布情報と成果物のハッシュおよびリビジョンを返せる。 [転送進捗のJSON Schema](../schemas/publish-upload-progress.schema.json)

成果物とターゲット情報の対応は[ターゲットごとの成果物](#22-ターゲットメタデータ)、公開手順・検証条件とcurrent処理の対応は実行台帳F576で確認する。

<a name="32-検証規則"></a>

### 再送時の判定と公開条件

#### 本番レジストリで計画する検証

次の検査はレジストリが担当する設計案である。

| 検査 | 条件・処理 | 結果・記録 |
| --- | --- | --- |
| ランタイム互換性 | 各ターゲットの `runtime_revision` をチャネル別互換表と照合する | 不一致は `409 target.abi.mismatch` を返す |
| Capability | レジストリが把握していないcapability名が含まれる場合を検査する | `400 target.capability.unknown` を返す。将来の拡張に備え、`custom_capabilities` フィールドでは事前登録済みカスタムcapabilityのみ許容する |
| 再現性 | 既存成果物のハッシュと実際の内容を照合する | 一致した成果物を別の版でも再利用し、版の公開情報を新たに登録する |
| 署名 | 署名が添付されている場合、公開鍵チェーンを `Key Transparency Log` に照合する | 結果を `AuditEnvelope.metadata["signature"]` に書き込む |

#### 公開要求の再送

| 再送と競合の条件 | 応答 |
| --- | --- |
| 同じキーで確定済みの要求を再送 | 同じ公開記録を参照する `status = unchanged` の受領証を返す |
| 同じキーで転送中の要求を再送 | 受領位置を返す。公開記録の確定は全内容の検証を終えたあとに行う |
| 同じキーで配布内容、成果物、公開先を変更 | `registry.publish.replay_conflict` を返す |
| 同じパッケージ・版で確定済みの配布情報や成果物を変更 | `registry.release.conflict` を返し、新しい版での公開を案内する。既存のロックは元の成果物を参照する |

production側の拒否・署名照合・監査とcurrent処理の対応はF576、再送key・payload・package/versionとreceiptの対応は実行台帳F577に残す。clientがreceiptを受理したことと、registry側の競合判定を検証したことは分けて確認する。

#### 公開済みの版の状態変更

公開済みリリースの非推奨化、チャネル変更、復元、取り下げでは、レジストリが対象の管理権限と期限を検証する。操作、リリース、入力、更新前のリビジョンを冪等性キーに結び付け、状態、更新記録と受領証を同じトランザクションで確定する。条件が一致した再送では同じ受領証を返す。期限後は、照会時点の権限を検証して受領証を返す。該当する成功記録がない場合は結果不明を返し、更新を発行しない。 [公開CLIの操作](package-manager-cli.md#39-reml-registry)

<a name="33-ロックファイル連携"></a>

### 公開時の依存ロックの照合案

公開先とクライアントで依存グラフを照合する設計案では、次の情報を受け渡す。

| 担当 | 処理 |
| --- | --- |
| レジストリ | `ResolvedDependencyGraph` のサマリを `publish_receipt.lock_digest` として返す |
| クライアント | 受け取った情報を `reml.lock` の整合性チェックに使う |

この連携と、[current receiptのSchema](../schemas/publish-receipt.schema.json)・[CLIの公開処理](package-manager-cli.md#36-reml-publish)との対応は実行台帳F578に残す。依存グラフのサマリと、現在の成果物メタデータが持つlockファイルのdigestを同一とみなさずに照合する。

<a name="4-配布ポリシー"></a>

## 配布条件

<a name="41-名前空間"></a>

### 名前空間と移管

公式とコミュニティの名前空間を、次のように扱う。

| 対象 | 管理・使用する名前 |
| --- | --- |
| 公式名前空間 `reml/*` | コアチームが管理する |
| コミュニティパッケージ | `community/*`、`org.<name>/*` などのプリフィクスを使用する |

予約語 `core`、`std`、`experimental` は、配布名の先頭の要素にある場合に大文字と小文字を問わず公開を拒否する。たとえば `std/parser` は拒否し、`org.acme/std` は `org.acme` の権限を検査する。現在の名前空間付き配布名は `namespace/package` の2要素とし、ASCII小文字・数字・ハイフン・アンダースコア・ドットを使う。各要素は空や `.`、`..` を許さず、`org.` には組織名を続ける。既存の単独名は依存解決時に引き続き使える。

隔離レジストリは、管理者が指定したポリシーで公開元と名前空間の権限を照合する。`reml` の権限はコアチームに登録する。公式表示は、レジストリが認証し、`reml` の公開権限を確認した公開元に基づく。版ごとに公開時の公開元を保持する。受け取ったパッケージ名や成果物だけで公式表示を付与しない。

公開要求の署名には、パッケージ名、照合されたビルド記録、版、説明文、同梱ファイルの内容とチェックサムを含める。隔離レジストリは、バイナリを参照する `artifact` と、配布内容を参照する `distribution` を版ごとに保持する。配布内容が更新された場合も、既存ロックの `artifact` とチェックサムは同じバイナリを参照する。 [公開前の照合](package-manager-cli.md#36-reml-publish)

同名の移管では、現管理者が移管を申請し、移管先が別の操作で承認する。レジストリは承認時にも双方の権限と申請時の管理者を確認する。承認と移管履歴は同じ更新で記録し、承認済み申請の再送は同じ結果を返す。配布名、公開済みの版、成果物のチェックサムと公開元は保持する。

改名を伴う場合は、承認時に移行先の名前を確保し、旧名に移行先と移行期間を記録する。期間は承認時から指定された終了時刻までとし、いずれも UTC の UNIX 秒で表す。旧名はその後も予約し、旧名の公開済みの版は取得できる。依存解決は指定された名前を使い、移行先への変更は利用者が明示する。

| 隔離レジストリの操作 | CLI |
| --- | --- |
| 信頼済みポリシーで初期化する | `reml registry init --registry-dir PATH --policy PATH` |
| 版と成果物を公開する | `reml publish --registry-dir PATH --token TOKEN` にプロジェクト、メタデータ、署名鍵を指定する |
| 管理者、公式表示、版、移行案内を確認する | `reml registry inspect NAME --registry-dir PATH` |
| 現管理者として申請する | `reml registry propose-transfer NAME --to PUBLISHER --registry-dir PATH --token TOKEN`。改名では `--new-name NAME --until SECONDS` も指定する |
| 移管先として承認する | `reml registry accept-transfer ID --registry-dir PATH --token TOKEN` |
| 既存ロックで指定した成果物を取得する | `reml registry fetch --registry-dir PATH --project PATH` |
| 依存を移行先へ変更する | `reml add NEW --replace OLD --offline-index PATH/index.json` |

ポリシーの `schema` は `reml.registry-policy/1` とする。`publishers` は公開元IDをキーとし、各公開元に `token_sha256` と許可する `namespaces` を指定する。`token_sha256` はトークンの SHA-256 を小文字16進で表した64桁の値である。名前空間なしの公開を許可する公開元に限り、`unqualified` を `true` にする。レジストリのディレクトリとポリシーは運用者が管理する。公開の受理、移管の承認、取得時のチェックサム照合をこのレジストリの状態で行う。 [コミュニティ運営ハンドブック](../../../docs/reference/ecosystem/community-handbook.md) 先行課題F579

<a name="42-アクセス制御"></a>

### プライベートレジストリとミラーの設計案

private registryの設定と、認証できない場合の扱いを次に示す。

| 対象・条件 | 処理 |
| --- | --- |
| プライベートレジストリ | `visibility = private` を設定する |
| `registry login` がアクセストークンを取得できない場合 | 401を返す |
| CLIに `--require-auth` を指定し、未ログインの場合 | 即時に失敗する |

ミラーの関連付けと差分同期には、次の情報を使う。

| 情報 | 用途 |
| --- | --- |
| `mirror_of` | ミラーリングの関連付け |
| `snapshot` / `targets` メタファイル | 差分同期の管理 |

中央レジストリとミラーの分担は[中央レジストリとミラーの設計案](#11-ハイブリッド構成)、TUFの導入段階は[TUF の導入計画](#63-tuf-互換性検討)も参照する。上の認証・ミラー契約と、[`reml registry`](package-manager-cli.md#39-reml-registry)および[公開と版の管理](#3-公開ワークフロー)が示すcurrent loopbackの範囲との対応は実行台帳F580に残す。

<a name="43-ライセンスと法令遵守"></a>

### 配布物のライセンス判定

公開要求には `reml.toml` の `[project].license` をSPDX式の文字列で指定する。欠落、値の型違い、形式不正は修正箇所とともに拒否する。宣言は署名付きの配布記録に含める。ライセンス宣言だけを変更したときは、照合できたバイナリを再利用し、配布内容と署名を更新する。 [SPDX式の仕様](https://spdx.github.io/spdx-spec/v2.3.1/SPDX-license-expressions/)

レジストリはライセンスの組み合わせを次のように扱う。

| 場面 | 処理 |
| --- | --- |
| 組み合わせの判定 | レジストリの `license-policy.json` にある規則を、配布物に含まれる依存に適用する |
| 規則に合わない組み合わせ | 規則IDと該当する依存を返し、公開を拒否する |
| 本文・許諾・同梱の根拠が不足する場合 | 審査保留とし、提出が必要な情報を返す |
| ポリシーの版と適用開始 | 公開前検査とレジストリの結果に `policy_version` と `effective_from_unix` を含める |

同梱物があるプロジェクトでは `distribution-components.json` の `include` に実際に添付するファイルを、`components` にそれぞれのパッケージ名、版、ライセンス、対応するファイルを指定する。ビルドが記録したリンク入力にも依存の情報を対応付ける。配布物から外れたテスト専用ファイルは同梱規則の対象外とする。

隔離レジストリの管理者は、個別審査の結果を `license-policy.json` の `exceptions` に登録できる。例外には許可された審査者と根拠、対象パッケージ、版、配布記録・バイナリ両方のSHA-256と規則IDを指定する。いずれかが異なる公開要求には、その例外を適用しない。

配布するポリシーは `reml.license-policy/1` 形式とし、レジストリ識別子、発行鍵ID、規則の改訂版・適用開始時刻と承認済み例外をEd25519署名に含める。検証者は別途受け取った `reml.license-policy-trust/1` のレジストリ識別子と発行鍵を使う。隔離レジストリは、公開時に設定されている適用版で再判定する。 [署名付きポリシーのJSON Schema](../schemas/license-policy.schema.json) [信頼鍵のJSON Schema](../schemas/license-policy-trust.schema.json)

レジストリの事前判定は、公開先URLに付けた `/license-precheck` で受け付ける。バイナリと配布記録のハッシュ、パッケージのライセンス、同梱物の対応だけを受け取り、アップロードや登録を実行せずに判定を返す。

データ保持方針の案では、適用する要件と保持方針をリージョンごとの `retention_policy` に記録し、API で参照できるようにする。

ライセンス判定・保持ポリシーの具体的な形式と更新・参照の処理は実行台帳F581に残す。[リスクとガバナンス](../../../docs/reference/ecosystem/risk-governance.md)にある監査・プライバシー方針との対応も、対象データと適用範囲を分けて確認する。

## プラグインの配布

<a name="24-plugin-メタデータ正式配布"></a>

### プラグインと実行成果物のメタデータ

Pluginはpackageと同様にregistryで正式配布する。plugin配布の真実源（source of truth）はregistry metadataとする。

公式導線のplugin metadataは `runtime_artifacts[]` を正準とする。registryは公開時に、正準フィールドの完全性（必須項目・`sha256:` 形式digest）を検証する。

最小情報を、pluginエントリ全体の項目と、各実行artifactの項目に分けて読む。pluginエントリには次の項目を持たせる。

| フィールド | 型 | 説明 |
| --- | --- | --- |
| `plugin_id` | `string` | Plugin 識別子 |
| `plugin_version` | `SemVer` | Plugin バージョン |
| `capabilities` | `List<string>` | 公開 Capability ID |
| `stage` | `string` | Stage 要件（`at_least:beta` など） |
| `runtime_artifacts` | `List<Object>` | 実行成果物の記述。レジストリで配布する全成果物に `digest` が必要 |
| `signature` | `Object` | 署名情報 |

各成果物の項目と経路ごとの必須条件は[実行成果物の選択](../../../libraries/plugins/extension-plugin-runtime.md#23-runtime_artifacts)に従う。レジストリに保存する最終メタデータは `runtime_artifacts[]` の正準形を使う。旧 `module_path` と保存済み監査の互換条件は[旧形式の入力と保存済み記録](../../../libraries/plugins/extension-plugin-runtime.md#25-module_path-互換入力)を参照する。公開時の完全性検証、各利用先での変換と最終検証の対応は実行台帳F575で照合する。

<a name="34-plugin-公開導入フロー正式"></a>

### 公開・取得・導入

公開時の登録・検証と、導入時の最終検証を分けて示す。配布するmetadataの正準項目は[プラグインのメタデータ](#24-plugin-メタデータ正式配布)を参照する。

| 段階 | 担当 | 処理 |
| --- | --- | --- |
| 公開時の登録 | `reml publish` | plugin metadata（`capabilities`, `stage`, `runtime_artifacts[]`, `signature`）をregistryへ登録する |
| 公開時の検証 | registry | 署名・ダイジェスト・Capability要件を検証し、失効/不整合時は公開を拒否する |
| 導入時の最終検証 | `reml plugin install` | registry解決を正規経路とし、取得済みmetadataを用いて最終検証する |

取得済みの配布情報から導入する場合や、開発用バンドルを使う場合の条件は[レジストリと開発用バンドル](../../../libraries/plugins/extension-plugin-runtime.md#21-配布導線)に従う。導入の可否は、[実行成果物の選択](../../../libraries/plugins/extension-plugin-runtime.md#23-runtime_artifacts)でメタデータとハッシュの照合規則を確認する。公開時の検証と導入時の照合の対応は実行台帳F575で追跡する。

<a name="6-セキュリティ監査"></a>

## 監査とアドバイザリ

<a name="61-監査イベント"></a>

### 監査イベント

レジストリは `publish`、`yank`、`advisory` を監査イベントとして保管する。CLIからは、[監査の記録](../../../runtime/reference/diagnostics-audit-capabilities.md#6-stdsystemaudit-auditenvelope)と互換のJSON形式で取得できる。

pluginの公開・導入に関するイベントは、次のように扱う。

| 対象・条件 | 記録するイベント |
| --- | --- |
| pluginの公開・導入 | `plugin.publish`、`plugin.verify_signature`、`plugin.install`、`plugin.revoke` |
| 署名ポリシーの逸脱時 | `plugin.signature.policy_violation` |

pluginの導入判定（`install` / `verify` / `dry-run`）では、[拡張プラグインruntime §5.1](../../../libraries/plugins/extension-plugin-runtime.md#51-監査イベント6区分)に合わせて、次の6区分のイベントを必須で記録する。

| 区分 | 監査イベント |
| --- | --- |
| 解決 | `plugin.resolve` |
| 整合性検証 | `plugin.verify_integrity` |
| Capability評価 | `plugin.evaluate_capability` |
| Sandbox評価 | `plugin.evaluate_sandbox` |
| API登録 | `plugin.register_api` |
| 有効化 | `plugin.activate` |

この6区分の整合性検証は `plugin.verify_integrity` であり、上の署名検証イベント `plugin.verify_signature` と区別する。

`manifest-only` モードでは、`plugin.register_api` に `status = "not_applicable"` を必須で残す。これにより、`register-enabled` と同じ監査クエリ軸で比較できるようにする。

拒否時の監査メタデータには、[拡張プラグインruntime §5.3](../../../libraries/plugins/extension-plugin-runtime.md#53-失敗分類)の `failure_class` を必須で含める。次の4分類で集計できるようにする。

- `policy_violation`
- `integrity_failure`
- `compatibility_failure`
- `runtime_failure`

重大アドバイザリが公開された場合、レジストリは `registry advisory push` のWebhookを発行する。CLI側の取り込みには `reml audit fetch`（計画中）を使う。

レジストリの保管・取得・アドバイザリ配信と、[CLIの監査ログ](package-manager-cli.md#52-監査ログ)との接続は実行台帳F584に残す。pluginの6区分、モード別の記録、失敗分類と各出力先への対応はF585で照合する。イベント名の一覧、responseの `audit_events`、収集した監査レコードは、それぞれの内容と対応を確認する。

<a name="62-脆弱性通報"></a>

### 脆弱性の通報と公開

脆弱性の通報から公開までは、次の順で進める。

| 順序 | 通報・対応の流れ |
| --- | --- |
| 1 | レポーターからの通報 |
| 2 | セキュリティチーム |
| 3 | 初期対応（72時間以内） |
| 4 | 修正告知 |
| 5 | 公開 |

非公開の通報窓口は未決です。確定後の連絡先と手順は [SECURITY.md](../../../SECURITY.md) に掲載します。通報内容は機密として扱い、公開の Issue や PR には記載しないでください。

既知脆弱性の公開には `GET /v1/advisories/{id}` を使う。`affected` セクションには、`package`、`version_range`、`patched` を含める。

アドバイザリのパッケージ情報は[アドバイザリと署名のメタデータ](#23-セキュリティ情報)、配信と取り込みは[監査イベント](#61-監査イベント)も参照する。初期対応の期限・通報先と鍵、公開情報の具体的な形式は実行台帳F586に残す。[リスクとガバナンス](../../../docs/reference/ecosystem/risk-governance.md#21-技術リスク軽減)の修正公開期限や緊急時の意思決定期限と、本節の初期対応期限は、対象となる対応を分けて確認する。

<a name="7-ロードマップ"></a>

## 配布基盤の整備計画

本章で計画する整備段階を、次のように整理する。

| 段階 | 期間表記 | 整備する範囲 |
| --- | --- | --- |
| Phase 1 | 0–6ヶ月 | メタデータAPI、`publish` パイプライン、署名検証、基本検索機能を実装する |
| Phase 2 | 6–12ヶ月 | ミラー展開、TUFメタファイル、アドバイザリ配信を導入し、CLIとIDEの検索統合を行う |
| Phase 3 | 12–18ヶ月 | AI支援レビュー、自動互換性チェック、ダウンロードトレンドのダッシュボード化を行う |

期間の起点と各段階の達成条件はF587で照合する。上の期間表記だけから暦日や現在の達成段階を決めず、現在使える操作は[現行CLIガイド](../../../docs/guides/tooling/reml-cli-current.md)で確認する。

**文書整備の予定:** APIリファレンス、JSON Schema、サンプルレスポンスは別添付録として整理する予定である。CLIの利用文書と同期し、CLI実装との相互参照を強化する。

旧原稿の同期先 `../guides/cli-workflow.md` と現行の利用ガイドの対応、付録・既存 Schema の整備範囲は実行台帳F588に残す。現行request・receiptのSchemaは[公開と版の管理](#3-公開ワークフロー)、CLI側の文書整備は[追補する文書と検証基準](package-manager-cli.md#6-今後の作業)を併せて確認する。
<a name="63-tuf-互換性検討"></a>

### TUF の導入計画

TUFメタファイルの採用と、そのローテーションの自動化を段階に分ける。

| 段階 | 計画 |
| --- | --- |
| Phase 2 | TUFの `root`、`snapshot`、`targets`、`timestamp` メタファイルを採用する |
| Phase 3 | ローテーションの自動化を目指す |

署名・キャッシュの役割は[障害時の取得と署名付きメタデータ](#13-耐障害性)、段階ごとの整備範囲は[整備計画](#7-ロードマップ)を参照する。[公開と版の管理](#3-公開ワークフロー)が示すとおり、production側のTUFはplannedである。採用・自動化の具体的な条件と現行処理の対応は実行台帳F587に残す。
