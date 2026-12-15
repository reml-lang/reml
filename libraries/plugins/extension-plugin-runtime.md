# 拡張プラグインの共通ランタイム契約

<a name="extension-plugin-runtime--拡張プラグイン共通契約"></a>

<a name="0-位置付けとステータス"></a>

## 適用範囲と提供状況

Reml 拡張プラグインの配布、導入判定、起動と呼び出し、監査に共通する規則を定める。文書の段階は Draft である。本文の「必須」は共通契約の要求を表し、実装の対応範囲は操作と実行環境ごとに確認する。

| 確認したいこと | 参照先 |
| --- | --- |
| 何を導入し、どの形式で配布するか | [プラグインを有効にする仕組み](#1-用語と境界)、[配布と成果物の解決](#2-配布アーティファクトマニフェスト) |
| 導入に必要な署名・権限と、各操作の結果 | [導入を許可する条件](#4-セキュリティcapabilitysandbox)、[導入・検証・ドライラン](#3-導入アクション契約) |
| 導入済みプラグインをどう呼び出すか | [起動と呼び出し](#起動と呼び出し) |
| 失敗をどこで確認し、どの層が処理するか | [監査・診断・失敗分類](#5-監査診断失敗分類)、[処理系の責務](#6-層責務と実装対応) |
| 旧入力や未提供の機能をどう扱うか | [互換性と移行](#7-互換移行)、[今後の設計課題](#8-今後の改善論点) |

CLI の `install`、`verify`、`dry-run` は実験段階で、`status` と `revoke` は計画中である。DSL 固有の登録契約は [Parse Plugin](core-parse/reference.md)、低レベル Capability の提供範囲は[公式プラグインの概要](official-plugins-overview.md#低レベル-capability)を参照する。 [CLI の対応段階](../../tools/reml/reference/package-manager-cli.md#14-public-ownerstage機械可読surface)

既存実装との相違は、契約と照合した結果を記録して、文書または実装の変更として判断する。 [要求と応答](../../runtime/src/runtime/plugin_action_contract.rs) [マニフェストの検証](../../runtime/core/src/config/manifest_bridge.rs) [導入方針の解決](../../runtime/core/src/config/plugin_policy.rs) [導入判定](../../runtime/src/runtime/plugin_runtime_manager.rs) [CLI 入力](../../compiler/frontend/src/bin/reml_frontend.rs) [バックエンドの伝播テスト](../../compiler/backend/llvm/tests/plugin_metadata_passthrough.rs)

当初の設計と実証は対象時点・経路・検証範囲を確認して読む。 実装計画 設計の決定事項 Phase 4 の検証計画と完了記録

<a name="1-用語と境界"></a>

## プラグインを有効にする仕組み

<a name="11-拡張プラグイン"></a>

### 拡張プラグインの定義

拡張プラグインは、Reml 標準 API だけでは直接公開しない能力を追加する配布単位である。

能力の追加は、Capability Registry と runtime policy の管理下で行う。典型例は次のとおり。

- `std.parse` や DSL ツールチェーンへ追加 parser/schema/diagnostic を提供する。
- OS、プロセス、メモリ、シグナル、ハードウェア、リアルタイム制御のような低レベル能力を capability として接続する。
- WASM または native artifact を含み、runtime の sandbox/policy 判定を必要とする。

拡張プラグインは Reml コア構文を拡張しない。`package` 宣言や `use plugin` のような専用構文は持たせず、manifest、registry metadata、CLI、Capability Registry を通じて有効化する。

定義とPackage境界・有効化導線の適用は、実行台帳F743で照合する。

有効化に使う manifest は[プラグインマニフェスト](#プラグインマニフェスト)、導入要求は[共通の要求形式](#共通の要求形式)を参照する。

<a name="12-package-との境界"></a>

### パッケージとの境界

Reml の公開名前空間を使うライブラリは、依存として解決したパッケージの契約に従う。公式パッケージが版付きのネイティブ提供元を持つ場合も、依存解決とパッケージ固有の利用条件を適用する。 [公式パッケージの一覧](official-plugins-overview.md#独立配布の公式パッケージ)

Capability を追加する拡張プラグインは、プラグインマニフェストを宣言し、成果物の形式に応じた整合性、署名、Capability、サンドボックス、ランタイム方針の判定を経て導入する。

各コマンドが扱う処理は、次のとおりである。

| コマンド | 担当する処理 |
| --- | --- |
| `reml add` | 依存宣言、lock 更新、registry 解決。 |
| `reml plugin install` | integrity、対応する版の暗号署名、Capability、Sandbox、Capability Stage、導入可否の最終判定。 |

Plugin コマンドの担当範囲は、導入全体の処理を示す。CLI が入力を解釈して request を組み立て、runtime が導入可否を最終判定する。

### 成熟度の要求と導入環境

マニフェストや導入結果で使う語彙を次に示す。

| 型 | 語彙 | 用途 |
| --- | --- | --- |
| `CapabilityStage` | `experimental` / `beta` / `stable` | Capability の成熟度 |
| `StageRequirement` | `Exact(stage)` / `AtLeast(stage)` | Capability / artifact が要求する成熟度。意味上の型 |
| `PluginDeploymentStage` | `dev` / `staging` / `prod` | plugin action の実行環境 |
| `[project].stage` | `minimal` / `lite` など | プロジェクトテンプレートの識別子 |

たとえば `stable` は Capability の成熟度、`prod` は plugin action の実行環境を表す。名前に stage を含んでいても、異なる型の語彙を混ぜない。

`[plugin].stage` は `StageRequirement` を表す互換フィールド名である。導入環境は `PluginDeploymentStage` で指定する。

新しい API、監査キー、本文では、上記の完全な型名を使用する。

`StageRequirement` の境界表現は、用途ごとに固定する。

| 用途 | 正準の表現 |
| --- | --- |
| manifest / bundle / registry の著者入力 | 小文字 string の `exact:<stage>` / `at_least:<stage>`。 |
| 型付き runtime response | serde tagged object の `{"Exact":"stable"}` / `{"AtLeast":"beta"}`。 |

入力表現と応答表現を暗黙に混在させず、validator / adapter が意味型へ変換する。

公開型とwire・互換入力、Stage変換の適用先は、実行台帳F744で照合する。

導入時の policy と安全性は[導入を許可する条件](#導入を許可する条件)、CLI / runtime の分担は[処理系の責務](#処理系の責務)を参照する。

<a name="14-dsl-export-discovery-contract"></a>

### DSL の公開情報

`@dsl_export` は `reml.dsl-export/1` descriptor へ正規化する。

descriptor は name、declaration kind、public、category、version、allows effects、requires capabilities、stage bounds を持つ。

各層では、この情報を次のように照合・公開する。

| 主体 | 照合・公開する情報 |
| --- | --- |
| frontend | manifest 付き check で同じ export signature と比較し、CLI JSON と MIR へ同じ descriptor を出力する。 |
| LSP | initialize 応答の `experimental.reml.dslExportDiscoveryProvider.descriptorSchema` で、対応 schema を広告する。 |
| registry discovery | manifest の `dsl.*.exports[*].signature` projection を読む。 |

descriptor schema の公開は、DSL 本体の実行許可ではない。

category/effect/capability/stage に不一致（drift）がある export は、discovery へ載せる前に構造化診断で拒否する。

descriptor の公開・照合と実行許可の境界は、実行台帳F337で継続して照合する。

DSL / parse 固有の契約は[Parse Plugin](core-parse/reference.md)、共通の導入要求・応答は[導入・検証・ドライラン](#導入検証ドライラン)を参照する。

<a name="2-配布アーティファクトマニフェスト"></a>

## 配布と成果物の解決

| 調べたいこと | 参照先 |
| --- | --- |
| registry / bundle の導線と remote 取得・cache | [レジストリと開発用バンドル](#レジストリと開発用バンドル) |
| plugin の宣言と識別子 | [プラグインマニフェスト](#プラグインマニフェスト) |
| 実行アーティファクトと WASM 呼び出し | [実行成果物の選択](#実行成果物の選択) |
| bundle の構造と検証 | [バンドル JSON と署名](#バンドル-json-と署名) |
| 旧 `module_path` 入力の扱い | [旧形式の入力と保存済み記録](#旧形式の入力と保存済み記録) |

<a name="21-配布導線"></a>

### レジストリと開発用バンドル

公開プラグインは、レジストリのメタデータを基準に配布する。

利用者は `reml plugin install <plugin-ref>` で導入する。

開発やローカルでの検証にはバンドルを使う。

| 文脈・条件 | bundle 直導線の扱い |
| --- | --- |
| `dev` 環境で `--dev --bundle PATH` を指定 | ローカルバンドルを導入候補として検証する。 |
| `--dev` の省略、または `staging`・`prod` 環境 | ランタイムは拒否し、`plugin.install.bundle_rejected` を監査に残す。 |

`--offline` は、レジストリ経路で取得済みの情報を使う場合に指定する。ローカルバンドルの導入には、導入環境 `dev` と `--dev` の両方を要求する。 [バンドル経路の判定](../../runtime/src/runtime/plugin_manager_policy_lane.rs)

現行実装の remote registry 設定と接続先の扱いは、次のとおりである。

| 設定・条件 | 扱い |
| --- | --- |
| `reml.toml` の `[registry].upstream` | remote registry の正準設定。 |
| 上流のタイムアウト、接続障害、5xx | `registry.mirrors[]` を設定順に試す。期限切れや受理済みより古い署名付き配布情報も採用せず、次の取得先を試す。 |
| 4xx | registry 側の確定応答として扱い、mirror fallback しない。 |
| `[registry].metadata_identity` | 応答の署名対象に含めるレジストリ識別子。省略時は `upstream` の設定値を使う。 |
| `[registry.metadata_keys]` | 配布情報を検証するために固定する Ed25519 公開鍵。鍵IDをキーとし、32バイトの公開鍵を16進数で指定する。 |
| `[registry.auth.tokens_by_url]` | 接続先のベースURLごとに指定するBearerトークン。取得物への資格情報の送信も同じオリジンかつそのベースパス内に限る。 |
| `[registry.auth].token` | 上流用の既定Bearerトークン。ミラーの資格情報は `tokens_by_url` で個別に指定する。 |
| username/password | 予約項目であり、初期実装では使わない。 |

`reml plugin install|verify|dry-run reml:...` は、`--registry-fixture` がなければ remote registry resolver を使う。resolver は次の HTTP contract を呼ぶ。

```http
GET {base}/plugins/resolve?ref=<percent-encoded registry-ref>
```

次の JSON は、レジストリ解決の応答形式を示す。配布情報の検証と導入判定はこの応答の受信後に行う。

```json
{
  "ref": "reml:pkg/plugin.demo@0.1.0",
  "bundle_url": "https://registry.example/bundles/plugin.demo/0.1.0/bundle.json",
  "metadata": {
    "plugin": {
      "plugin_id": "plugin.demo",
      "plugin_version": "0.1.0",
      "runtime_artifacts": []
    }
  },
  "metadata_proof": {
    "schema": "reml.plugin-registry-metadata/1",
    "registry": "https://registry.example",
    "version": 12,
    "expires_at_unix": 4102444800,
    "key_id": "distribution",
    "signature": "<Ed25519署名の16進表記>"
  }
}
```

次のいずれかに該当する response は、fail closed とする。

- `ref` が request ref と一致しない。
- `bundle_url` がない。
- `metadata.plugin.runtime_artifacts[]` がない。
- 配布情報の識別子、鍵、署名のいずれかを検証できない。

配布情報には `runtime_artifacts[].digest` が必須である。署名対象は `[schema, registry, version, expires_at_unix, key_id, ref, bundle_url, metadata]` をこの順で並べたUTF-8のJSON配列である。キー順で安定化したJSONオブジェクトを使用し、区切りの空白を省く。版は1以上の整数で、期限はUnix時刻の秒で指定する。同じ版で配布内容が異なれば拒否する。署名と発行元の信頼を確かめ、実際の成果物のハッシュを照合してから受理する。

frontend resolver は取得物を `.reml/plugins/remote/<uuid-v5(upstream + ref)>/snapshots/` に保存する。最後に受理した版は、取得物の削除後も `.reml/plugins/registry-watermarks/` に保持する。

取得したパスと metadata は、次のように扱う。

| 対象・入力形式 | 取得先・保存先・runtime への引き渡し |
| --- | --- |
| bundle JSON の `plugins[*].manifest_path`、registry metadata の `runtime_artifacts[].path_or_uri` が相対パスの場合 | `bundle_url` の親 URL から取得し、cache 内の同じ相対パスへ保存する。 |
| `path_or_uri` が absolute HTTP(S) URL の場合 | cache 内の `artifacts/<filename>` へ保存し、runtime へ渡す `extensions["registry.plugin_metadata"]` では cache/bundle 相対パスに正規化する。 |
| 元の remote response | audit/debug 用に `extensions["registry.remote_metadata"]` に残す。 |

remote client の現行の運用値と再試行条件は、次のとおりである。

| 項目・条件 | 値・動作 |
| --- | --- |
| 1 request の試行回数 | 最大3試行。 |
| 指数 backoff | 20 ms から開始し、待機は20/40 ms。 |
| remote entry 上限 | 16件。 |
| 再試行する失敗 | タイムアウト・接続障害と5xx。転送中に読み取りが失敗した場合も次の取得先を試せる。 |
| 処理を終了する失敗 | 4xx、非UTF-8、JSON・識別子・署名・ハッシュの不整合。 |
| 次の取得先への移行 | 再試行可能な失敗が続いた場合、または署名付き配布情報が期限切れ・旧版の場合に進む。 |

cache entry の利用と更新には、次の条件を適用する。

| 項目 | 条件・動作 |
| --- | --- |
| 保存版の検証 | 保存した配布情報の署名と受理記録、発行元署名、成果物のハッシュを照合する。期限と版は署名付き応答から確認する。 |
| 条件付き取得 | 同じ取得先の保存版を検証できた場合に `If-None-Match` を送る。 `304` で署名済みの版や期限は更新しない。 |
| 公開 | 一時ディレクトリで検証した後、保存先と受理記録をアトミックに切り替える。 |
| materialize の排他 | `.materialize.lock` の create-new で process 間排他する。1秒以内に取得できなければ、`registry.cache.concurrent_timeout` で fail closed とする。 |
| 上限超過時の削除（evict） | current entry を保持し、mtime が古い他の entry から削除する。 |

これは可用性のための local cache であり、trust/revocation 判定を迂回しない。

`--offline` はネットワークへ接続せず、同じレジストリ設定と参照名で保存した配布情報と成果物を照合する。未取得の場合は、接続できる環境で同じ参照名と信頼設定を使って `reml plugin verify` を実行しておく。`--locked-sha256 <hex>` で選択する成果物の期待ハッシュを指定すると、期限切れの保存版も使用できる。署名付き配布情報を導入する前に取得した保存版には、オフラインで期待ハッシュを指定する。発行元署名と実際の成果物を照合し、配布情報の版・署名は未確認として扱う。

CLIの `extensions["registry.fetch"]` と監査イベント `plugin.registry.fetch` には、取得先および切替理由、配布情報の版と有効期限、署名とハッシュの検証結果を記録する。ミラーやオフラインの保存版で確認した場合、`latest_checked` は `false` になる。

runtime は network を持たない。

frontend から runtime へは、次のように引き渡す。

| 情報 | 引き渡し・保持する値 |
| --- | --- |
| `bundle_ref` | frontend が materialize した local bundle path。runtime action contract に渡す。 |
| `PluginActionRequest.plugin_ref`、`install.route`、`install.locator` | registry ref のまま保持する。 |
| runtime action response と audit の `source` / route | `registry` でなければならない。 |

`--registry-fixture <path>` は、dev/test fixture として残す。fixture は registry ref、bundle path、registry metadata を持つ local JSON である。

指定された場合は remote registry へ接続せず、fixture を `bundle_ref` と `extensions["registry.plugin_metadata"]` に解決する。

registry/bundle の適用条件と remote 取得・cache の保証範囲は、実行台帳F746で照合する。

導入要求の契約は[共通の要求形式](#共通の要求形式)、導入可否を判定する runtime の責務は[ランタイム](#ランタイム)を参照する。

<a name="22-plugin-manifest"></a>

### プラグインマニフェスト

plugin manifest は、`reml.toml` の `[plugin]` セクションで plugin の情報を宣言する。最低限表現する項目を、次の例に示す。

次の TOML は manifest の構造と項目を示す例である。`sha256:<hex>` などの placeholder を含み、この記載だけで artifact の実行や導入成功を示すものではない。

```toml
[project]
name = "plugin.demo"
version = "0.1.0"
kind = "plugin"

[plugin]
plugin_id = "plugin.demo"
plugin_version = "0.1.0"
capabilities = ["plugin.demo.audit"]
stage = "at_least:beta"
entrypoints = ["plugin.echo"]
abi_version = "reml.bytes.v1"
signature = { scheme = "digest-only-v1", value = "opaque-metadata" }

[[plugin.runtime_artifacts]]
kind = "wasm"
target = "native"
path_or_uri = "plugin/plugin.wasm"
digest = "sha256:<hex>"
signature = "opaque-artifact-metadata"
capability_profile = "safe"
stage_requirement = "exact:stable"
```

manifest の宣言と識別子の役割は、次のとおりである。

| 項目 | 役割 |
| --- | --- |
| `[project].kind = "plugin"` | plugin manifest として扱う意図を示す。 |
| `[plugin].plugin_id` と `plugin_version` | registry metadata、bundle metadata、監査ログで同一 plugin を追跡する識別子。 |

`PluginId` の正準形と identity の扱いは、次のとおりである。

| 観点 | 規則 |
| --- | --- |
| 文字と区切り | NFC の小文字 ASCII、dot 区切りとする。 |
| segment と全体の形 | 各 segment は `[a-z][a-z0-9]*(?:-[a-z0-9]+)*`、全体は `segment("." segment)+` を満たさなければならない。 |
| 非正準入力 | 大文字小文字の自動変換はせず、拒否する。 |
| prefix の予約・割り当て | `core.*`、`std.*`、`reml.*` は公式配布に予約する。第三者 plugin は、registry が割り当てた非予約 prefix を使用する。 |
| identity | manifest、registry key、bundle、cache、監査では、同じ byte 列を identity とする。 |

manifest の識別子・宣言と各層の identity は、実行台帳F747で照合する。

stage の型と入力表現は[成熟度の要求と導入環境](#成熟度の要求と導入環境)、`entrypoints` と `abi_version` の契約は[Wasm のバイト ABI](#wasm-のバイト-abi)を参照する。

<a name="23-runtime_artifacts"></a>

### 実行成果物の選択

`runtime_artifacts[]` は実行成果物の正準形式である。バンドルの JSON では `kind`、`target`、`path_or_uri` を必須とする。導入経路や実行形式によって、ダイジェストと ABI の版も要求する。 [バンドルの入力スキーマ](../../tools/reml/schemas/plugin-bundle-registration.schema.json)

| フィールド | 説明 |
| --- | --- |
| `kind` | 実行形式。最低 `wasm` / `native` を許可する |
| `target` | ターゲットまたは runtime profile |
| `path_or_uri` | bundle 相対パス、ローカルパス、または取得 URI |
| `abi_version` | 成果物が要求する実行ABIの版。指定時はバンドルの正準ハッシュに含める |
| `digest` | `sha256:<hex>` 形式の digest |
| `signature` | artifact 単位の将来用 opaque metadata。bundle の Ed25519 envelope とは別契約 |
| `capability_profile` | `safe` / `privileged` / `unsafe` |
| `stage_requirement` | Stage 要件。bundle 入力では `exact:<stage>` / `at_least:<stage>` 形式 |

runtime は、registry metadata、plugin manifest、bundle overlay から artifact 情報を解決する。

最終判定に利用した正規化済み artifact は、response の `resolved_runtime_artifacts[]` に返す。

既定では、公開実行の対象に合うWasmをバンドルの宣言順に選ぶ。`--artifact native` を明示した場合は対象OS・アーキテクチャ・ABIと承認の不足を個別に表示する。ネイティブ成果物は、対象トリプルとABI識別子 `reml.native.v1` を宣言する。

Wasmの正式配布対象は、レジストリ経路で発行元署名を確認し、公開バイトABI `reml.bytes.v1` と入口を宣言した `safe` の成果物である。`extensions.artifact_assessments` は成果物ごとの選択結果、発行元署名、公開実行と正式配布の可否、拒否した理由を返す。複数成果物を含むバンドルでは、各成果物のハッシュに加え、所属するマニフェスト、宣言順、権限プロファイル、成熟度要件を正準ハッシュに含める。

メタデータの優先順位は `registry > manifest > bundle` とする。レジストリまたはマニフェストが優先され、バンドルにも成果物の一覧がある場合は、件数・順序・各項目の実行形式・ターゲット・ABI・パスを照合する。複数の成果物がある場合は権限プロファイルと成熟度要件も照合する。不一致は `bundle metadata mismatch` で拒否する。 [成果物の解決](../../runtime/src/runtime/plugin_manager_bundle_lane.rs) [照合する項目](../../runtime/src/runtime/plugin.rs)

digest は導線ごとに次のように扱う。

| 導線・対象 | digest の条件と結果 |
| --- | --- |
| レジストリ経由の `runtime_artifacts[]` | 全成果物に `digest` が必要。対応するバンドル内の成果物のハッシュと一致しない場合は、`integrity_failure` として拒否する。 |
| ローカル開発用バンドル | 成果物単体の digest 未指定時は、runtime が算出した module hash を response/audit へ残す。バンドルの正準ハッシュは同梱されたすべての成果物を含む。 |

artifact の必須項目・優先順位と digest の適用範囲は、実行台帳F748で照合する。

artifact の実行モデルは[実行形式と対応環境](#実行形式と対応環境)、registry / bundle の配布導線は[レジストリと開発用バンドル](#レジストリと開発用バンドル)を参照する。

<a name="24-bundle-json"></a>

### バンドル JSON と署名

bundle JSON は、開発導線の入力である。registry metadata の代替真実源ではない。

以下の2つの JSON は bundle と publisher 署名 envelope の構造例であり、placeholder を含む。これらの記載だけで導入成功や署名検証成功を示すものではない。

```json
{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [
    {
      "manifest_path": "plugin/reml.toml",
      "runtime_artifacts": [
        {
          "kind": "wasm",
          "target": "native",
          "path_or_uri": "plugin/plugin.wasm",
          "digest": "sha256:<hex>",
          "signature": "sig-artifact",
          "capability_profile": "safe",
          "stage_requirement": "exact:stable"
        }
      ]
    }
  ],
  "signature": {
    "algorithm": "digest-only-v1",
    "bundle_hash": "sha256:<hex>"
  }
}
```

`plugins[*].manifest_path` は、bundle JSON からの相対パスとして解釈する。

bundle 側の `runtime_artifacts[]` は、ローカル検証用 overlay として扱う。正規配布では registry metadata を優先する。

機械可読な契約の正本は、次のように分かれる。

| 契約 | 正本 |
| --- | --- |
| 入力契約 | [`plugin-bundle-registration.schema.json`](../../tools/reml/schemas/plugin-bundle-registration.schema.json) |
| install JSON 出力契約 | [`plugin-install-response.schema.json`](../../tools/reml/schemas/plugin-install-response.schema.json) |

remote registry から materialize された bundle は、cache 内の manifest path で runtime が再読込できる形に正規化される。

`bundle_hash` の計算とパス検証は、次の規則に従う。

| 観点 | 規則 |
| --- | --- |
| 計算方式 | `reml.plugin.bundle-digest.v1` で計算する。 |
| SHA-256 への入力 | bundle ID/version、正規化した bundle 相対 path、manifest bytes、選定 runtime artifact の kind/target/相対 path/content を、長さ付き・順序正規化して入力する。 |
| 順序と bytes の差 | entry 順は digest へ影響しない。manifest/artifact の byte 差は、改行差を含めて影響する。 |
| 入力に含めない情報 | cache root、絶対 path、mtime、取得 mirror。 |
| 不正・重複 path | 絶対 path、`..`、backslash、case-insensitive 重複は、`plugin.integrity.path_invalid` または `plugin.integrity.path_duplicate` で拒否する。 |

`algorithm = "digest-only-v1"` は、publisher を認証する暗号署名ではない。宣言 digest と実測 digest の一致だけを示す。

成功状態は `integrity_checked` であり、`signature_verified` ではない。

publisher の署名を行う場合は、次の版付き envelope を使う。

```json
{
  "version": "reml.plugin.signature/1",
  "algorithm": "ed25519",
  "key_id": "publisher.example/2026",
  "bundle_hash": "sha256:<64-hex>",
  "signature": "<128-hex>",
  "expires_at": "2027-01-01T00:00:00Z"
}
```

署名 payload は、次の順序で連結する。

1. domain separator の `reml.plugin.signature.v1\0`。
2. bundle ID。
3. bundle version。
4. canonical `bundle_hash`。

bundle ID、bundle version、canonical `bundle_hash` は、それぞれ bytes の長さを表す 8 byte big-endian length と、その bytes を組にして連結する。

runtime の検証と拒否は、次のとおりである。

| 段階・条件 | 動作 |
| --- | --- |
| 最初の照合 | canonical digest を照合する。 |
| digest 照合後の検証 | `key_id` で local trust store を引き、Ed25519 署名、envelope 期限、key 期限、失効時刻を検証する。 |
| 未知 algorithm/version/key、wrong key、改竄、期限切れ、失効 | fail closed とする。 |

bundle の正規化・digest・署名と Schema の境界は、実行台帳F751で照合する。

実行 artifact の項目は[実行成果物の選択](#実行成果物の選択)、integrity・署名の policy は[整合性と署名の方針](#整合性と署名の方針)を参照する。

<a name="4-セキュリティcapabilitysandbox"></a>

## 導入を許可する条件

本節では、導入判定の条件を次の順に示す。

| 順序 | 導入判定の条件 |
| --- | --- |
| 1 | [integrity・署名 policy](#41-integrity署名-policy) |
| 2 | [Capability class](#42-capability-class) |
| 3 | [Sandbox profile](#43-sandbox-profile) |
| 4 | [permissive の監査要件](#44-permissive-監査8項目) |

各層の担当範囲は[処理系の責務](#処理系の責務)、導入判定に対応する監査イベントは[監査イベントの種類](#監査イベントの種類)を参照する。

<a name="41-integrity署名-policy"></a>

### 整合性と署名の方針

plugin policy は、CLI 引数、設定ファイル、環境変数、既定値の順に、優先順位の高い入力から解決する。

環境変数は、次のとおりである。

| 環境変数 | 対象 |
| --- | --- |
| `REML_PLUGIN_STAGE` | deployment stage |
| `REML_PLUGIN_POLICY` | policy |

`strict` は、canonical digest の integrity envelope を必須とする。公開CLIの `install`、`verify`、`dry-run` は、レジストリ導入と `staging`・`prod` での利用に、ハッシュの一致と発行元署名の検証成功を求める。`dev` で `--dev` とローカルバンドルを明示した開発用の導入では、ハッシュが一致すれば暗号署名のないものを許可し、`unsigned_development` を報告する。

integrity envelope と暗号署名の関係は、次のとおりである。

| 検証対象・条件 | 意味・報告できる状態 |
| --- | --- |
| `digest-only-v1` だけの場合 | 正準ハッシュを照合する。発行元署名が必須の場合は `plugin.signature.required` を報告する。 |
| Ed25519 envelope | 対象プラグインに対応付けた鍵で検証が成功すると、`signature_verified` を報告する。開発用のバンドルに署名が添付された場合も同じ検証を行う。 |

local trust store は、[`plugin-trust-store.schema.json`](../../tools/reml/schemas/plugin-trust-store.schema.json)の `reml.plugin.trust-store/1` に従う。

各 key は、次の情報を持つ。

| 項目 | 内容 |
| --- | --- |
| `key_id` | key の識別子。 |
| public key | 32 byte の公開鍵を16進数で表した値。 |
| `plugin_ids` | この鍵が署名できるプラグインID。複数のプラグインを含むバンドルでは、すべてのIDが必要である。 |
| `expires_at` | 任意の項目。 |
| `revoked_at` | 任意の項目。 |

CLI は `--trust-store <local-json>` で、`install` / `verify` / `dry-run` へ同じ store を渡す。

ハッシュと暗号署名の結果は個別に示す。未知の鍵、発行元の不一致、署名の不一致、期限切れ、失効は、それぞれ専用の理由で拒否する。

hosted trust service や Key Transparency の運用状況は、この local interface の完了から外挿しない。

公開CLIは deployment stage にかかわらず `strict` を既定とする。明示された方針は所定の優先順位で解決する。

ランタイムのアクション要求では `policy_profile` が既定の方針を指定する。

`prod + permissive` は、常に fail closed とし、`failure_class=policy_violation` を返す。

`balanced` は action contract の入力語彙として維持する。

実装が strict / permissive の二値 policy へ正規化する場合は、監査に解決結果を残す。

policy の解決・既定値と本番拒否の情報保持は、実行台帳F760で照合する。

local trust store と署名検証・監査の対応は、実行台帳F761で照合する。

integrity envelope と署名 envelope の形式・検証手順は[バンドル JSON と署名](#バンドル-json-と署名)、導入アクションの共通入力は[共通の要求形式](#共通の要求形式)を参照する。

<a name="42-capability-class"></a>

### Capability の分類

Capability class は、plugin の用途と、それぞれに求める最低要件を表す。class は次の3段階に分かれる。

| class | 用途 | 最低要件 |
| --- | --- | --- |
| `safe` | 高隔離で標準的に許可可能な plugin | network なし、file は scoped read-only、CPU/memory 上限 |
| `privileged` | 制限付き OS/IO/ネットワーク能力 | restricted network/file、監査必須、明示 capability |
| `unsafe` | native や高特権操作を伴う能力 | 明示承認、追加審査、本番での承認トークン |

class と profile に関する制約は、次のとおりである。

| 条件 | 規則 |
| --- | --- |
| 本番 | capability class を低く見せる downgrade を禁止する。 |
| class / profile が不一致の場合 | fail closed とし、`plugin.evaluate_capability` または `plugin.evaluate_sandbox` で拒否理由を監査する。 |

class の最低要件と profile の適用・拒否監査は、実行台帳F762で照合する。

Sandbox profile の条件は[サンドボックスの方針](#サンドボックスの方針)、拒否理由を記録する監査イベントの区分は[監査イベントの種類](#監査イベントの種類)を参照する。

<a name="43-sandbox-profile"></a>

### サンドボックスの方針

Sandbox profile は `strict` / `balanced` / `permissive` を扱う。

profile は環境差を表現するための policy である。

Capability class の最低要件を下回ってはならない。

各 profile の用途と条件は、次のとおりである。

| profile | 用途・環境 | 条件 |
| --- | --- | --- |
| `strict` | 公開CLIの既定 | integrity envelope、digest、sandbox、Capability Stage を厳格に要求する。レジストリ経路では発行元署名も必要とする。 |
| `balanced` | staging や検証環境向け | 安全制約を維持しつつ、警告扱いの余地を限定的に持つ。 |
| `permissive` | dev / offline 向け | [監査8項目](#44-permissive-監査8項目)と失効時刻を必須とする。 |

[整合性と署名の方針](#整合性と署名の方針)の既定 policy の表と、本節の Sandbox profile の用途・条件は、それぞれの役割に沿って読む。Sandbox profile は、Capability class の最低要件を守る必要がある。

profile と class の制約、評価と実行時の強制の対応は、実行台帳F762で照合する。

permissive 例外の期限切れと監査項目の不足は[Permissive の監査と期限](#permissive-の監査と期限)、各条件を評価する runtime の責務は[ランタイム](#ランタイム)を参照する。

<a name="44-permissive-監査8項目"></a>

### Permissive の監査と期限

runtime が `permissive` を受理する場合は、対応する監査イベントに次の8項目を必ず含める。

| フィールド | 説明 |
| --- | --- |
| `reason_code` | 例外適用理由のコード |
| `reason_detail` | 補足説明 |
| `actor_id` | 実行者 ID |
| `actor_authn` | 認証方式または認証強度 |
| `target_plugin` | 対象 plugin |
| `target_digest` | 対象 artifact digest |
| `effective_scope` | 例外の有効範囲 |
| `expires_at` | 例外の失効時刻 |

permissive 例外が期限切れの場合と、監査項目が不足する場合の扱いを示す。

| 条件 | 扱い |
| --- | --- |
| permissive 例外が期限切れの場合 | strict として再評価する。 |
| 監査項目が不足する場合 | `policy_violation` として拒否する。 |

ここでの再評価と拒否の規則は、permissive 例外とその監査項目を対象とする。

permissive の監査情報・期限の検証と監査イベントへの反映は、実行台帳F763で照合する。

Sandbox profile の条件は[サンドボックスの方針](#サンドボックスの方針)、拒否時に記録する失敗分類は[失敗分類](#失敗分類)を参照する。

<a name="3-導入アクション契約"></a>

## 導入・検証・ドライラン

導入アクションには `install`、`verify`、`dry-run` がある。

以下では、共通 request と層の責務を先に示し、各操作の response を順に定める。

各操作の response は、次の節を参照する。

| 操作 | response の契約 |
| --- | --- |
| `install` | [導入結果](#導入結果) |
| `verify` | [検証結果](#検証結果) |
| `dry-run` | [ドライランの結果](#ドライランの結果) |

<a name="31-共通-envelope"></a>

### 共通の要求形式

`install` / `verify` / `dry-run` は、`PluginActionRequest` を受け取る。

この envelope に対する層の責務は、次のとおりである。

| 層 | 責務 |
| --- | --- |
| frontend | envelope を組み立てる。 |
| runtime | 最終判定を行う。 |

`PluginDeploymentStage` の語彙は `dev` / `staging` / `prod` である。

`deployment_stage` と、その `Option` 型の互換項目 `requested_deployment_stage` に用いる。

Capability の成熟度と `StageRequirement` との違いは、[パッケージとの境界](#パッケージとの境界)を参照する。

```reml
pub type PluginActionRequest = {
  action: PluginActionKind,                 // install | verify | dry_run
  request_id: string,
  deployment_stage: PluginDeploymentStage, // dev | staging | prod
  plugin_ref: string,                          // plugin id / registry ref / bundle ref
  policy_profile: PluginVerificationPolicy, // strict | balanced | permissive
  artifact_digest: Option<string>,
  caller_context: Map<string, Json>,
  bundle_ref: Option<string>,                  // compat
  requested_deployment_stage: Option<PluginDeploymentStage>, // compat
  policy: Option<PluginVerificationPolicy>, // compat
  dev_mode: bool,
  offline_mode: bool,
  legacy_module_path: bool,
  extensions: Map<string, Json>,
}
```

検証と最終判定の担当範囲を、次のように分ける。

| 層 | 担当範囲 |
| --- | --- |
| frontend | 行ってよい検証は、CLI 入力、必須フィールド、型、排他的入力、明白な deployment stage / policy 値の不整合に限る。 |
| runtime | integrity、対応する版の暗号署名、Capability、Sandbox、Capability Stage、bundle 本番拒否の最終判定を行う。 |

request の wire・互換項目と検証の責務は、実行台帳F753で照合する。

配布導線と参照の解決は[レジストリと開発用バンドル](#レジストリと開発用バンドル)、deployment stage と policy の解決は[整合性と署名の方針](#整合性と署名の方針)を参照する。

<a name="32-install-response"></a>

### 導入結果

```reml
pub type PluginInstallResponse = {
  decision: PluginDecision, // allow | deny
  source: Option<string>,      // registry | bundle
  resolved_runtime_artifacts: List<PluginResolvedRuntimeArtifact>,
  audit_event_id: string,
  failure_class: Option<PluginFailureClass>,
  bundle_id: Option<string>,
  bundle_version: Option<string>,
  installed_plugins: List<PluginInstalledEntry>,
  integrity_status: Option<string>, // integrity_checked | skipped
  signature_status: Option<string>, // 実暗号署名を検証した場合だけ設定
  audit_events: List<string>,
  extensions: Map<string, Json>,
}
```

`integrity_status` は `integrity_checked` / `skipped` を表す。

`signature_status` は、実暗号署名を検証した場合だけ設定する。

digest の照合と publisher 認証の違いは、[バンドル JSON と署名](#バンドル-json-と署名)を参照する。

`install` の判定結果と動作は、次のとおりである。

| 判定 | 動作・返却情報 |
| --- | --- |
| 許可時 | 導入を実行する。 |
| 拒否時 | `decision=deny` と `failure_class` を返し、該当する監査イベントを残す。 |

install の判定・失敗分類と監査情報の返却は、実行台帳F754で照合する。

失敗分類は[失敗分類](#失敗分類)、監査イベントと必須メタデータは[監査イベントの種類](#監査イベントの種類)と[監査に必要なメタデータ](#監査に必要なメタデータ)を参照する。

<a name="33-verify-response"></a>

### 検証結果

```reml
pub type PluginVerifyResponse = {
  decision: PluginDecision,
  source: Option<string>,
  resolved_runtime_artifacts: List<PluginResolvedRuntimeArtifact>,
  integrity_result: PluginVerificationResult,  // pass | warn | fail | not_applicable
  signature_result: PluginVerificationResult,  // 検証成功ならpass、暗号署名なしならnot_applicable
  capability_result: PluginVerificationResult,
  sandbox_result: PluginVerificationResult,
  failure_class: Option<PluginFailureClass>,
  bundle_id: Option<string>,
  bundle_version: Option<string>,
  integrity_status: Option<string>,
  signature_status: Option<string>,
  bundle_hash: Option<string>,
  manifest_paths: List<string>,
  audit_events: List<string>,
  extensions: Map<string, Json>,
}
```

`verify` の評価対象は、canonical digest、対応する Ed25519 envelope、Capability、Sandbox、導線制約である。

この操作は登録の副作用を持たない。

暗号署名 envelope に関する結果は、次のとおりである。

| 条件 | `signature_result` | `signature_status` と監査イベント |
| --- | --- | --- |
| ハッシュが一致するローカル開発用バンドルに暗号署名 envelope がない場合 | `not_applicable` | `signature_status=unsigned_development` とする。 |
| 暗号署名の検証成功時 | `pass` | `signature_status=signature_verified` とし、`plugin.verify_signature` を返す。 |

canonical digest の照合と Ed25519 envelope による署名検証の区別は、[バンドル JSON と署名](#バンドル-json-と署名)を参照する。

verify の評価結果・署名状態と非登録の確認範囲は、実行台帳F755で照合する。

deployment stage と policy の解決は[整合性と署名の方針](#整合性と署名の方針)、失敗分類は[失敗分類](#失敗分類)を参照する。

<a name="34-dry-run-response"></a>

### ドライランの結果

```reml
pub type PluginDryRunResponse = {
  decision: PluginDecision,
  source: Option<string>,
  resolved_runtime_artifacts: List<PluginResolvedRuntimeArtifact>,
  would_install: bool,
  blocking_reasons: List<string>,
  warnings: List<string>,
  failure_class: Option<PluginFailureClass>,
  action: Option<PluginActionKind>,
  deployment_stage: Option<PluginDeploymentStage>,
  checks: List<PluginDryRunCheck>,
  planned_plugins: List<string>,
  audit_events: List<string>,
  extensions: Map<string, Json>,
}
```

`dry-run` は、導入可否を説明するための判定専用操作である。

この操作は、導入・登録・有効化の副作用を持ってはならない。

`would_install`、`blocking_reasons`、`warnings` は、導入可否とその理由・警告を説明する項目である。

適用予定の権限を算定した場合、`extensions.planned_capabilities` にプラグインIDから権限ID一覧への対応を入れる。

dry-run の導入可否・阻害理由と副作用の確認範囲は、実行台帳F756で照合する。

導入を実行する `install` の契約は[導入結果](#導入結果)、拒否時の共通規則は[結果に共通する規則](#結果に共通する規則)を参照する。

<a name="35-response-共通規則"></a>

### 結果に共通する規則

各 response に共通する規則は、次のとおりである。

| 項目・条件 | 規則 |
| --- | --- |
| `source` | `registry` または `bundle` とする。 |
| CLIの `extensions.acquisition` / `extensions.locator` | 取得方法（`registry`、`registry_cache`、`local_development`）と元の参照名またはバンドルパスを返す。 |
| CLIの `extensions.registered` / `extensions.activated` | その操作が登録・有効化した場合に `true` とする。 |
| CLIの `extensions.deployment_stage` | 導入アクションを評価した環境を表す。成果物の `stage_requirement` で指定する Capability の成熟度要件と合わせて読める。 |
| `resolved_runtime_artifacts[]` | runtime が実際に判定へ使った artifact 集合を返す。 |
| `extensions.legacy_format=true` | 保存済みの旧結果を読み取る場合に限り、保持してよい。新規 action がこの値を生成してはならない。 |
| 拒否時 | 可能な限り `failure_class` を付与する。 |

共通項目の情報保持と旧結果の読取・新規 action の境界は、実行台帳F757で照合する。

`source` に対応する配布導線は[レジストリと開発用バンドル](#レジストリと開発用バンドル)、artifact の契約は[実行成果物の選択](#実行成果物の選択)、監査は[監査イベントの種類](#監査イベントの種類)と[監査に必要なメタデータ](#監査に必要なメタデータ)、互換終了後の読取りは[旧形式の入力と保存済み記録](#旧形式の入力と保存済み記録)を参照する。

<a name="36-install-state-cache"></a>

### 導入状態の保存

`install` 成功時、frontend CLI は通常導入を `.reml/plugins/installed.json`、ローカル開発用を `.reml/plugins/development.json` にアトミックに書き込む。同じIDの開発用プラグインは、対象プロジェクトの `dev` 環境で優先して有効になる。`REML_PLUGIN_STAGE=staging` または `prod` でビルドすると通常導入を用いる。`installed.json` に残っている旧形式のローカル導入も `dev` に限り扱う。

保存先の project root は、次のように決める。

| 条件 | project root |
| --- | --- |
| 祖先に `reml.toml` がある場合 | 最寄りの `reml.toml` があるディレクトリ。 |
| 祖先に `reml.toml` がない場合 | current working directory。 |

cache の schema version は `reml.plugin.install-cache/2` である。

v2 は、公開 invoke に必要な entrypoint、ABI、trust state、runtime artifact identity を保存する。

v1 は読取時に移行できる。

新規保存では v1 を生成しない。

最小形は次のとおり。

以下の JSON は保存形式を示す例である。パスや digest の値は説明用であり、特定の plugin の導入結果ではない。

```json
{
  "schema_version": "reml.plugin.install-cache/2",
  "plugins": [
    {
      "plugin_id": "plugin.demo",
      "plugin_version": "0.1.0",
      "bundle_id": "bundle.demo",
      "bundle_version": "0.1.0",
      "bundle_hash": "sha256:<hex>",
      "install_route": "bundle",
      "locator": "bundle.json",
      "manifest_path": "plugin/reml.toml",
      "capabilities": [
        { "id": "plugin.demo.audit", "stage": "beta", "declared_effects": ["audit"] }
      ],
      "runtime_artifacts": [{
        "kind": "wasm",
        "target": "native",
        "path_or_uri": "/absolute/project/plugin/plugin.wasm",
        "digest": "sha256:<hex>",
        "capability_profile": "safe"
      }],
      "entrypoints": ["plugin.echo"],
      "abi_version": "reml.bytes.v1",
      "policy_stage": "dev",
      "policy_mode": "strict",
      "integrity_status": "integrity_checked"
    }
  ],
  "created_at": "2026-05-01T00:00:00Z",
  "updated_at": "2026-05-01T00:00:00Z"
}
```

cache の変更と破損時の扱いは、次のとおりである。

| 操作・条件 | 規則 |
| --- | --- |
| `verify` / `dry-run` | cache を変更してはならない。 |
| cache が壊れている場合 | frontend は `--emit-mir` 時に warning ではなく error として fail closed する。 |

cache の保存・移行と失敗時の扱いは、実行台帳F758で照合する。

公開 invoke の契約は[公開 API の呼び出し](#公開-api-の呼び出し)、cache から起動までの情報伝播は[固定パイプラインの起動](#固定パイプラインの起動)を参照する。

## 起動と呼び出し

<a name="13-実行モデル"></a>

### 実行形式と対応環境

| 観点・形式 | 位置付け・制約 |
| --- | --- |
| 目標上の実行モデル | `wasm` と `native` の併設。 |
| 現在の公開実行 | safe Wasm と、LLVM AOT が選択した署名済みネイティブ成果物。ネイティブは macOS arm64、GNU 系 Linux の対応対象、Windows MSVC x64 を扱う。 [公開 ABI の対象トリプル](#233-ネイティブの公開バイトabi) |
| native artifact/metadata の解決 | 解決できても、実行可能とはみなさない。 |
| `wasm` | 既定の優先導線。Wasmtime/WASI 系 sandbox を前提に、移植性と隔離を優先する。 |
| `native` の用途・要件 | 高特権、低レベル OS 連携、性能上の理由がある場合に限定する。`privileged` または `unsafe` capability class と追加監査を必要とする。 |
| production native bridge | `reml.native.v1` の対象環境で、署名・同一性・起動権限の確認後にload/invoke/unloadを行う。 |

backend は plugin の可否判定を行わない。backend は必要なメタデータを透過し、runtime の判定結果を変化させてはならない。

導入時の metadata 観測と、テスト用の固定処理は、次のように分ける。

| bridge | 役割と範囲 |
| --- | --- |
| `PluginMetadataBridge` | install/verify action が使う、capability stage の観測専用bridge。native code をロードしない。 |
| `NativePluginTestBridge` | 旧 `plugin.echo` 等の固定 dispatcher を隔離した test double。公開 source、CLI action、production route のいずれからも選択しない。 |

native 実行の提供条件は次の5項目で構成する。対応対象と共通契約は[ネイティブの公開バイト ABI](#ネイティブの公開バイト-abi)に示す。

- 版を明示した ABI（versioned ABI）。
- symbol allowlist。
- pointer/length ownership。
- panic/unwind・SEH isolation。
- 同時実行中の unload 安全性。

Wasmの選択とmetadata/test bridgeの保証範囲は、実行台帳F745で照合する。

現在の公開 invoke の契約は[公開 API の呼び出し](#公開-api-の呼び出し)、backend の責務は[バックエンド](#バックエンド)を参照する。

<a name="37-fixed-pipeline-bootstrap"></a>

### 固定パイプラインの起動

固定パイプラインで導入情報を伝える正準の経路は、次のとおりである。

1. `reml plugin install` が導入経路に対応する状態ファイルを書く。manifest / artifact の local path は、install 時に絶対 path へ正規化する。
2. `reml_frontend --emit-mir` が cache を読み、MIR JSON top-level の `plugin_bootstrap[]` に capability と公開 invoke identity を埋める。
3. `reml_backend` が `plugin_bootstrap[]` を読む。C ABI `main` wrapper の冒頭に、safe Wasm用の `reml_std_system_runtime_bootstrap_plugin(ptr json)`、またはネイティブ用の `reml_std_system_runtime_bootstrap_native_plugin_v1(ptr json, ptr launch)` を挿入する。
4. runtime FFI が JSON からplugin 1件分を読み、`CapabilityRegistry` にplugin capabilityを登録する。safe Wasmはtrust state、マニフェストとの同一性と成果物のダイジェストを照合する。ネイティブは同一性に加え、発行元の署名と起動時の権限付与を照合してから読み込む。
5. bootstrap に失敗した場合、generated `main` は user `main` を呼ばず、exit code `70` を返す。

install cache と MIR payload の schema version は、別々の軸として扱う。

| 対象 | schema version |
| --- | --- |
| install cache 自体 | `reml.plugin.install-cache/2` |
| MIR `plugin_bootstrap[]` payload | 後方互換な加法拡張として、`reml.plugin.install-cache/1` を維持する。 |

`REML_PLUGIN_MANIFEST_PATHS` はデバッグとスモークテスト向けの代替入力である。本節の固定パイプラインでは状態ファイルを使う。

bootstrap の情報伝播・起動前の検査と失敗時の扱いは、実行台帳F759で照合する。

起動時の runtime と backend の責務は、[ランタイム](#ランタイム)と[バックエンド](#バックエンド)を参照する。

<a name="232-公開-plugininvoke"></a>

### 公開 API の呼び出し

初期公開面は次の1操作に限定する。

```reml
type PluginInvokeError = {
  code: string,
  message: string,
}

fn std.system.runtime.plugin.invoke(
  plugin_id: string,
  entrypoint: string,
  payload: bytes,
) -> Result<bytes, PluginInvokeError>
```

`PluginInvokeError` は、invoke 境界だけが生成する readonly record である。

`code` は、内部 enum の case 集合ではなく、`runtime.plugin.invoke.*` の stable diagnostic code を保持する。

bootstrap、未 load、入力 decode、feature unavailable を含む失敗について、`message` とともに情報を保存する。

safe Wasmの公開経路では、install cache から MIR `plugin_bootstrap[]` へ、次の情報を固定する。

- plugin ID/version。
- manifest 絶対 path、entrypoint allowlist、ABI version。
- WASM artifact 絶対 path と digest、integrity/signature 状態、policy mode。

runtime は、user `main` より前に次のすべてを検査する。

| 検査対象 | 必須条件・失敗時の動作 |
| --- | --- |
| policy と integrity | `policy_mode=strict` かつ `integrity_status=integrity_checked` である。 |
| manifest と bootstrap の同一性 | manifest の plugin ID、entrypoints、ABI version が bootstrap identity と一致する。 |
| 選択 artifact | `kind=wasm`、`capability_profile=safe` で、digest が実 bytes と一致する。 |
| runtime build の feature | `wasm_plugin_host` が有効である。無効なら、`runtime.plugin.invoke.feature_unavailable` で bootstrap を失敗させる。 |

invoke 時の検査と instance の扱いは、次のとおりである。

| 項目 | 規則 |
| --- | --- |
| 検査 | allowlist、`reml.bytes.v1`、payload/response 上限、memory/fuel 制約を、内部 bridge と同じ規則で検査する。 |
| unload | 初期 slice は、1回の invoke 後、成功・失敗のどちらでも instance を unload する。 |
| 成功へ変換しない失敗 | unknown entrypoint、missing export、malformed length、trap、resource exhaustion、unload failure。 |

この公開 API は、ビルド時に導入状態を固定する[固定パイプライン](#37-fixed-pipeline-bootstrap)で提供する。

safe Wasmの初期範囲からは次の機能を除く。

- 任意 host import。
- privileged/unsafe class。
- WASI filesystem/network。
- 長寿命 instance。
- production registry trust service。

公開 code・bootstrap と invoke/unload の適用範囲は、実行台帳F750で照合する。

呼び出し時に使う内部 bridge の規則は[Wasm のバイト ABI](#wasm-のバイト-abi)、install state cache は[導入状態の保存](#導入状態の保存)、fixed pipeline の起動時処理は[固定パイプラインの起動](#固定パイプラインの起動)を参照する。

<a name="231-wasm-invoke-bridge-contract"></a>

### Wasm のバイト ABI

WASM bridge は runtime 側（host）から WASM module 側（guest）を呼び出す。呼び出し許可は、次の規則に従う。

| 項目・条件 | 規則 |
| --- | --- |
| `[plugin].entrypoints` | runtime 内部の WASM bridge が呼び出してよい export の allowlist である。 |
| module に export が存在するだけの場合 | その理由だけで呼び出しを許可してはならない。 |
| allowlist を宣言する場合 | `[plugin].abi_version = "reml.bytes.v1"` を必須とする。 |

`reml.bytes.v1` は次の最小 exchange-window ABI を表す。

| ABI の要素 | 規則 |
| --- | --- |
| guest の ABI version | `reml_plugin_abi_version: () -> i32` を export し、値 `1` を返す。 |
| allowlist の各 entrypoint | `(pointer: i32, length: i32) -> response_length: i32` とする。 |
| 入力・応答の場所 | host は guest linear memory の offset 0 から入力 bytes を書き、呼び出し後に同じ offset 0 から応答 bytes を読む。 |
| exchange window の有効期間 | invoke 中だけ有効とする。 |
| host 入力 pointer | guest は保持してはならない。 |
| この ABI に含めない処理 | 応答 buffer の所有権移譲と guest allocator 呼び出し。 |
| payload・response の長さ | 各 16 MiB 以下とする。 |
| 長さ・memory の不正 | 負の応答長、checked conversion 不能、linear memory 範囲外は、安定した `runtime.plugin.invoke.*` failure を返す。 |

資源制限と失敗は、次のように扱う。

| 項目・失敗 | 制限・動作 |
| --- | --- |
| `memory_limit_mb` | Wasmtime store limiter に接続する。未指定時は 64 MiB、上限は 256 MiB とする。 |
| `cpu_limit_millis` の予算化 | deterministic fuel budget に変換する。1 ms あたり 100,000 fuel、最大 60,000 ms 相当とする。 |
| timeout の方式 | 現行 bridge は blocking host function を公開しないため、wall-clock timeout は用いない。 |
| trap、fuel 枯渇、ABI mismatch、missing export、signature mismatch | panic や成功値へ変換せず、分類済み invoke failure とする。 |

ABI・資源制限と検査段階・失敗の対応は、実行台帳F749で照合する。

公開 API の呼び出し・bootstrap・unload の契約は[公開 API の呼び出し](#公開-api-の呼び出し)、sandbox profile の制約は[サンドボックスの方針](#サンドボックスの方針)を参照する。

<a name="233-ネイティブの公開バイトabi"></a>

### ネイティブの公開バイト ABI

LLVM AOTでは、ホストトリプルに一致する署名済み `reml.native.v1` 成果物を `plugin.invoke` から呼び出せる。ローダーの対象は `aarch64-apple-darwin`、`aarch64-unknown-linux-gnu`、`x86_64-unknown-linux-gnu`、`x86_64-pc-windows-msvc` とする。マニフェストと成果物の両方にABIの版を記し、マニフェストに操作名と1件以上の起動権限、成果物に `privileged` または `unsafe` を宣言する。導入時は `--artifact native` と承認トークンを指定し、発行元署名を検証する。

導入結果にはバンドル、マニフェスト、選択した成果物のパスとダイジェストを固定する。起動元は `REML_NATIVE_PLUGIN_TRUST_STORE` に発行元のトラストストアを指定し、署名済みマニフェストが要求するCapabilityとStageを付与する。ランタイムは起動時に署名とファイルの同一性を再検査し、検証した実体の複製を読み込む。macOSはMach-O、GNU系LinuxはELF、WindowsはPEの共有ライブラリをロードする。Windowsでは複製の書き込みと差し替えを拒否する読み取りハンドルを、照合からアンロードまで保持する。ロード時の依存DLL探索にはシステムディレクトリを指定する。エントリーポイントと型付き関数表の各呼び出し先は、検証済みの同じライブラリに属する必要がある。ネイティブコードはホストと同一プロセスの信頼境界を共有する。 [macOSの動的ロード](https://keith.github.io/xcode-man-pages/dlopen.3.html) [WindowsのDLL探索](https://learn.microsoft.com/en-us/windows/desktop/dlls/dynamic-link-library-search-order)

| Cの固定シンボル | 契約 |
| --- | --- |
| `reml_native_plugin_open_v1` | 成功時にプラグインが所有する非nullの状態を1件返す。失敗した場合は初期化途中の資源をプラグインが解放する。 |
| `reml_native_plugin_invoke_v1` | 状態を借りる。操作名と入力はバイト列の借用であり、有効期間は呼び出し中とする。出力はホストが所有し、プラグインは書いたバイト数を返す。入力・出力はそれぞれ16 MiB以下。並行呼び出しを受ける状態の同期はプラグインが担う。 |
| `reml_native_plugin_close_v1` | 受付済みの呼び出しが終わってから状態を消費し、プラグインのコードを実行する全処理を終端させる。終了に失敗しても状態の消費と処理の終端は完了させる。 |

三関数はC ABIを使い、成功を0、失敗を1で返す。invokeは領域不足を2で返せる。パニックや例外は提供元が境界内で処理し、失敗状態として返す。関数シグネチャは共有契約のRust宣言を参照する。 [ネイティブABIの型](../../compiler/contracts/src/native_plugin.rs)

1つの起動で同じプラグイン状態を最後まで保持する。エントリーポイントを照合してから呼び、ホスト領域を超える応答長は失敗として扱う。利用者の処理終了後にインスタンスを逆順で終了する。起動途中で失敗した場合も、先に起動したインスタンスを終了する。終了失敗は診断に残し、利用者の実行結果が0の場合のプロセス終了値は70とする。

`core.realtime` は版付きの型付きタイマー関数表を追加で提供する。各シンボルと呼び出し先を同じ検証済み成果物に限定し、終了処理に入ったインスタンスへの呼び出しを拒否する。提供元は終了前に、保持中のハンドラーとそれを実行するスレッドを回収する。 [公式ネイティブ提供元](realtime/reference.md#公式ネイティブ提供元)

`with_scheduler` を宣言する `core.realtime` は、`realtime` の `stable` 宣言と版付きのスケジューラー関数表を備える。ホストは設定、同期コールバック、復元が終わるまで成果物を保持する。公開バイトABIで呼び出せるRealTimeの入口は `clock_resolution` とする。 [型付きスケジューリング範囲](realtime/reference.md#型付きスケジューリング範囲)

`core.process` と `core.memory` は、署名済みマニフェストに型付きの入口を宣言し、検証済み成果物からそれぞれの版付き関数表を公開する。対応する `process` と `memory` の起動時付与を要求する。標準Capabilityの登録とOS資源の所有権はランタイムが管理し、関数表と各呼び出し先の提供元を同じ成果物に限定する。これらの型付き操作を `plugin.invoke` で呼び出すと `entrypoint_not_allowed` を返す。 [Process提供元](process/reference.md#31-署名済みネイティブ提供元) [Memory提供元](memory/reference.md#61-署名済みネイティブ提供元)

`core.hardware` はGNU Linux x86-64の版付き関数表からTSCを読み取る。起動時に `hardware` を要求し、現在のOSスレッドの読取りポリシーを操作ごとに検査する。公開 `plugin.invoke` は `rdtsc` と `rdtscp` を関数表へ中継する。 [Hardware提供元](hardware/reference.md#署名済みネイティブ提供元)

<a name="5-監査診断失敗分類"></a>

## 監査・診断・失敗分類

本節では、導入判定の監査と失敗の報告を次の順に示す。

| 順序 | 確認する内容 |
| --- | --- |
| 1 | [監査イベントの区分](#51-監査イベント6区分) |
| 2 | [必須メタデータ](#52-必須メタデータ) |
| 3 | [失敗分類](#53-失敗分類) |
| 4 | [診断コードの層分離](#54-診断コードの層分離) |

導入アクションの入力と最終判定の担当範囲は[共通の要求形式](#共通の要求形式)、各層の責務は[処理系の責務](#処理系の責務)を参照する。

<a name="51-監査イベント6区分"></a>

### 監査イベントの種類

導入判定の監査では、次の6区分のイベントを必須とする。

この要件は、`manifest-only` / `register-enabled` の両 API モードに適用する。

| 区分 | 監査イベント |
| --- | --- |
| resolve | `plugin.resolve` |
| verify_integrity | `plugin.verify_integrity` |
| evaluate_capability | `plugin.evaluate_capability` |
| evaluate_sandbox | `plugin.evaluate_sandbox` |
| register_api | `plugin.register_api` |
| activate | `plugin.activate` |

`register_api` の扱いは、API モードに応じて次のように分かれる。

| API モード | `register_api` の扱い |
| --- | --- |
| `manifest-only` | `plugin.register_api` に `status="not_applicable"` を必ず残す。 |
| `register-enabled` | `register_api` を実行対象として監査する。 |

監査イベントを残すことと、`register_api` を実行対象にすることは、別の要件である。

6区分の監査と API モード別の実行対象・状態の対応は、実行台帳F764で照合する。

条件ごとの必須メタデータは[監査に必要なメタデータ](#監査に必要なメタデータ)、実行モデルと bridge の位置付けは[実行形式と対応環境](#実行形式と対応環境)を参照する。

<a name="52-必須メタデータ"></a>

### 監査に必要なメタデータ

記録対象と条件ごとに、次のメタデータを必須とする。

| 対象・条件 | 必須メタデータ |
| --- | --- |
| `plugin.resolve` | `plugin.resolve.source` と `plugin.resolve.legacy_format` を持つ。 |
| 拒否時 | `plugin.failure_class` を持つ。 |

`prod` で bundle 導線を拒否した場合は、`plugin.install.bundle_rejected` を出力する。

この本番での bundle 導線の拒否では、route / source / deployment_stage / policy / failure_class を監査に残す。

導入判定の監査イベントの区分は、[監査イベントの種類](#監査イベントの種類)を参照する。

本節では、記録するメタデータを定める。

必須メタデータと本番 bundle 拒否の監査情報は、実行台帳F765で照合する。

導入経路と本番での bundle 拒否の条件は[レジストリと開発用バンドル](#レジストリと開発用バンドル)、導入判定の policy は[整合性と署名の方針](#整合性と署名の方針)を参照する。

<a name="53-失敗分類"></a>

### 失敗分類

導入判定の失敗は、次の4分類に統一する。

| 分類 | 意味 |
| --- | --- |
| `policy_violation` | deployment stage / policy / capability / sandbox / 承認条件の違反 |
| `integrity_failure` | canonical digest、bundle hash、artifact 整合性、または暗号署名の失敗（詳細診断と監査イベントは integrity / signature を分離） |
| `compatibility_failure` | version、`StageRequirement`、target、schema 互換性の失敗 |
| `runtime_failure` | runtime load、bridge、IO、実行時失敗 |

frontend、runtime、CLI は、詳細エラーを返してよい。

導入判定の集計軸として、上記の `failure_class` を維持する。

`failure_class` は導入判定の集計用の分類である。

詳細な診断コードの層分離は、[診断コードの担当範囲](#診断コードの担当範囲)を参照する。

失敗分類の変換と詳細エラー・監査での情報保持は、実行台帳F766で照合する。

応答に `failure_class` を含める条件は[結果に共通する規則](#結果に共通する規則)、必須の監査メタデータは[監査に必要なメタデータ](#監査に必要なメタデータ)を参照する。

<a name="54-診断コードの層分離"></a>

### 診断コードの担当範囲

診断コードは、担当する層・処理ごとに分離する。

| 診断コード | 担当する層・処理 |
| --- | --- |
| `plugin.input.*` | frontend / CLI の入力検証。 |
| `runtime.plugin.*` | runtime の最終判定、load、bridge、policy。 |
| `plugin.audit.*` | 監査メタデータ欠落や CI 検証。 |

層別コードは衝突してはならない。

診断名から、次の2種類の問題を区別できるようにする。

- 入力修正で解消すべき問題。
- runtime policy / artifact を調べるべき問題。

層別の診断コードと CLI・監査・CI での対応は、実行台帳F767で照合する。

frontend の入力処理は[フロントエンド](#フロントエンド)、runtime の判定・報告は[ランタイム](#ランタイム)を参照する。

<a name="6-層責務と実装対応"></a>

## 処理系の責務

本節では、CLI 入力から導入判定・生成バイナリの実行へ進む際の責務を、次の層に分けて示す。

| 参照先 | 担当する層 |
| --- | --- |
| [フロントエンド](#フロントエンド) | frontend |
| [ランタイム](#ランタイム) | runtime |
| [バックエンド](#バックエンド) | backend |

導入アクションの共通入力は[共通の要求形式](#共通の要求形式)、固定パイプラインの情報伝播は[固定パイプラインの起動](#固定パイプラインの起動)を参照する。

<a name="61-frontend"></a>

### フロントエンド

frontend は CLI 入力を解釈し、`PluginActionRequest` を組み立てる。

frontend が担当する入力処理、結果の表示、保存を、処理の段階ごとに示す。

| 処理の段階 | frontend の責務 |
| --- | --- |
| サブコマンド入力 | `install` / `verify` / `dry-run` の入力を扱う。 |
| 入力経路の検証 | `--bundle` と registry ref の排他チェックを行う。 |
| fixture の解決 | `--registry-fixture` の local fixture を解決する。registry ref とだけ併用でき、`--bundle` との併用は入力エラーとする。 |
| 入力語彙の検証 | deployment_stage / policy / output などの入力語彙をチェックする。 |
| 結果の表示 | human / json 出力に `source`、`resolved_runtime_artifacts[]`、`legacy_format`、`failure_class` を反映する。 |
| install cache の更新 | `install` 成功時に導入経路に対応する状態ファイルを更新する。 |
| MIR の生成 | `--emit-mir` 時に install cache を検証し、`plugin_bootstrap[]` を生成する。 |

frontend は最終可否を決めない。

frontend の入力・出力・cache/MIR の対応は、実行台帳F768で照合する。

配布導線と fixture の扱いは[レジストリと開発用バンドル](#レジストリと開発用バンドル)、install cache の保存形式は[導入状態の保存](#導入状態の保存)を参照する。

<a name="62-runtime"></a>

### ランタイム

runtime は plugin 導入判定の正本である。

runtime は次を担当する。

| 処理の段階 | runtime の責務 |
| --- | --- |
| metadata の解決 | registry / bundle / manifest から plugin metadata を解決する。 |
| artifact の正規化 | `runtime_artifacts[]` を正規化する。 |
| 入力と履歴の区別 | 新規入力の `module_path` を拒否し、`runtime_artifacts[]` を要求する。保存済み監査の `legacy_format` は、読取り専用の履歴フィールドとして扱う。 |
| 導入条件の評価 | integrity、対応する版の暗号署名、Capability class、Sandbox profile、Capability Stage、policy を評価する。 |
| 監査と失敗の報告 | 監査6区分と失敗分類を出力する。 |
| install の実施 | capability の登録、有効化、必要な rollback を行う。 |

生成バイナリの起動時は、MIR由来のplugin capabilityを登録し、選定された成果物を公開invoke用に読み込む。 [固定パイプラインの起動処理](#37-fixed-pipeline-bootstrap)

`reml_std_system_runtime_plugin_invoke(ptr, ptr, ptr)` は、`bytes -> Result<bytes, PluginInvokeError>` を実行する。

safe Wasmのインスタンスはinvoke後に解放する。ネイティブのインスタンスは利用者の処理終了時に解放する。

導入条件の詳細は[導入を許可する条件](#導入を許可する条件)、監査と失敗分類は[監査・診断・失敗分類](#監査診断失敗分類)を参照する。

導入時の処理と、上記の生成バイナリ起動時・invoke 時の処理は、それぞれの段階の責務として読む。

runtime の導入判定・監査・rollback の範囲は、実行台帳F769で照合する。

起動時の登録と公開 invoke・unload の対応は、実行台帳F770で照合する。

公開 invoke の適用範囲は[公開 API の呼び出し](#公開-api-の呼び出し)、入力互換の移行は[`module_path` の移行記録](#module_path-の移行記録)を参照する。

<a name="63-backend"></a>

### バックエンド

backend は plugin policy の判定を行わない。

許可・拒否は runtime が判定する。

backend の責務は、次の3点に限定する。

- metadata passthrough（メタデータの受け渡し）。
- runtime bootstrap の呼び出し。
- `std.system.runtime.plugin.invoke` から C ABI への機械的な変換（lowering）。

旧 `std.system.runtime.Plugin.invoke` は、M0 互換 alias として M4 major review まで同じ lowering へ引き渡す。

CLI 入力と保存・MIR 生成は[フロントエンド](#フロントエンド)、導入判定と実行時の処理は[ランタイム](#ランタイム)を参照する。

backend の受け渡し・bootstrap・lowering と互換 alias の対応は、実行台帳F771で照合する。

固定パイプラインの bootstrap 伝播は[固定パイプラインの起動](#固定パイプラインの起動)、公開 invoke の契約は[公開 API の呼び出し](#公開-api-の呼び出し)を参照する。

<a name="7-互換移行"></a>

## 互換性と移行

本節では、旧入力や表記の扱いを次の順に整理する。

| 参照先 | 扱う内容 |
| --- | --- |
| [`module_path` の移行記録](#module_path-の移行記録) | `module_path` の移行 |
| [CLI の表記](#cli-の表記) | CLI 表記 |
| [管理操作の提供状況](#管理操作の提供状況) | 未実装・限定実装の操作 |

配布導線は[レジストリと開発用バンドル](#レジストリと開発用バンドル)、導入要求の共通契約は[共通の要求形式](#共通の要求形式)を参照する。

<a name="25-module_path-互換入力"></a>

### 旧形式の入力と保存済み記録

互換期間中の挙動と現在の契約を、次のように区別する。

| 時点・対象 | 契約 |
| --- | --- |
| 位置付けと現行入力 | `module_path` は PoC 互換入力であり、正準項目ではない。現行入力では拒否する。 |
| 終了済みの互換期間 | `runtime_artifacts[]` へ正規化し、`legacy_format=true` を残していた。 |
| 維持する互換性 | 保存済み response / 監査の読取り互換だけを維持する。 |
| 互換終了日と拒否範囲 | **2026-07-01** を終了日とし、同日以降の `module_path` 単独入力を全 deployment stage で拒否する。 |
| `--legacy-module-path` | 廃止対象であり、新規 action 入力として受理しない。 |

互換終了後の入力拒否と保存済み記録の読取りは、実行台帳F752で照合する。

正準の実行 artifact 記述は[実行成果物の選択](#実行成果物の選択)、`module_path` の移行契約は[`module_path` の移行記録](#module_path-の移行記録)を参照する。

<a name="71-module_path-移行"></a>

### `module_path` の移行記録

`module_path` の移行では、次の期間ごとに扱いを分ける。

| 期間 | 扱い |
| --- | --- |
| 2026-02-13 から 2026-05-31 | `module_path` を受理し、`runtime_artifacts[]` へ正規化。`legacy_format=true` を監査する |
| 2026-06-01 から 2026-06-30 | CI は `module_path` 残存を fail 扱いへ移行。`--legacy-module-path` は dev/offline 限定 |
| 2026-07-01 以降 | `module_path` 単独入力は拒否。`runtime_artifacts[]` 必須 |

表は、受理・正規化、CI での残存検出と限定受理、単独入力の拒否という3段階を示す。

期間ごとの扱いを分けて読む。

移行期間と現在の入力拒否・履歴読取り・CI の対応は、実行台帳F772で照合する。

`runtime_artifacts[]` への移行入力は[旧形式の入力と保存済み記録](#旧形式の入力と保存済み記録)、新規入力と履歴を区別する runtime の責務は[ランタイム](#ランタイム)を参照する。

<a name="72-cli-表記"></a>

### CLI の表記

公式表記は `reml plugin ...` である。

旧分離 CLI 表記は、過去の経緯を辿るための導線としてのみ扱う。

仕様本文では使用しない。

CLI 入力と結果表示の責務は、[フロントエンド](#フロントエンド)を参照する。

公式 CLI 表記と現行・将来操作、関連ガイドの対応は、実行台帳F773で照合する。

導入アクションと依存追加の違いは[パッケージとの境界](#パッケージとの境界)、配布導線は[レジストリと開発用バンドル](#レジストリと開発用バンドル)を参照する。

<a name="73-未実装または限定実装の扱い"></a>

### 管理操作の提供状況

`status` / `revoke` などの管理操作は、仕様上の将来導線として扱う。

現行実装の正準契約は、次の3操作を中心に読む。

- `install`。
- `verify`。
- `dry-run`。

現行3操作の応答は、[導入結果](#導入結果)、[検証結果](#検証結果)、[ドライランの結果](#ドライランの結果)を参照する。

共通の導入要求は[共通の要求形式](#共通の要求形式)、導入判定を行う runtime の責務は[ランタイム](#ランタイム)を参照する。

<a name="8-今後の改善論点"></a>

## 今後の設計課題

以下は今後の設計課題である。

| 論点 | 改善・拡張の対象 |
| --- | --- |
| registry のメタデータと鍵運用 | registry サーバ側の plugin metadata schema と署名鍵運用を、client contract と同じ粒度まで固定する。 |
| `register-enabled` の公開条件 | 審査条件、許可 token、IDE / diagnostic hook の公開範囲を具体化する。 |
| 権限と ABI | WASI 権限モデル、host function、native ABI の安定化方針を別章または付録で定義する。 |
| CLI の管理操作 | `status` / `revoke` / `package` / `sign` の CLI 実装状況と仕様語彙を再同期する。 |
| ガイドの更新 | [プラグイン開発ガイド](../../docs/guides/dsl/plugin-authoring.md)から、共通の導入手順と DSL 固有の登録契約を案内する。 |
| 公開 invoke の実行形式と拡張 | [公開 API の呼び出し](#公開-api-の呼び出し)でsafe Wasmの単一呼び出し、[ネイティブの公開バイト ABI](#ネイティブの公開バイト-abi)で対応するホストトリプルでのネイティブ実行を定める。Wasmの追加クラス、任意のWASI host import、長寿命インスタンスと本番レジストリ運用は公開Wasm APIの計画で追う。 |

本章の位置付けは[適用範囲と提供状況](#適用範囲と提供状況)、現在の公開 invoke の境界は[公開 API の呼び出し](#公開-api-の呼び出し)を参照する。

非正準の改善論点と限定公開・関連計画の対応は、実行台帳F774で照合する。

Capability class の最低要件は[Capability の分類](#capability-の分類)、Sandbox profile の条件は[サンドボックスの方針](#サンドボックスの方針)を参照する。
