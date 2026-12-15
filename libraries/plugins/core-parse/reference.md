# Parse Plugin と DSL 拡張

<a name="parse-plugin--dsl-拡張プラグイン契約"></a>

Parse Plugin は、プロジェクト単位で DSL のパーサー・スキーマ・診断を追加する。ここでは、DSL 固有のマニフェスト情報、`manifest-only` と `register-enabled` の登録条件、失敗の報告を扱う。

標準の型とフックは [std.parse.plugin](../../std/parse/reference.md#13-stdparseplugin)、成果物の配布・署名・導入と監査の共通規則は[拡張プラグインの共通ランタイム契約](../extension-plugin-runtime.md)を参照する。 宣言例と標準型の照合 F334

<a name="0-仕様メタデータ"></a>

## 対象とメタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | ドラフト（再検討中／`std.parse` 拡張） |
| プラグインID | `core.parse.plugin` |
| 効果タグ | `effect {plugin}`, `effect {runtime}`, `effect {audit}`, `effect {security}` |
| 依存モジュール | `std.parse`（[std.parse](../../std/parse/reference.md)）、`std.parse.embedded`（[std.parse](../../std/parse/reference.md)）、`std.system`（[std.system](../../std/system/reference.md)）、`std.tools`（[std.tools](../../std/tools/reference.md)） |
| 相互参照 | [Extension Plugin Runtime](../extension-plugin-runtime.md)（共通契約）、[開発用バンドルの検証](../../../docs/guides/dsl/plugin-authoring.md)（操作手順）、[std.parse §13 `std.parse.plugin`](../../std/parse/reference.md#13-stdparseplugin)（Capability 要求パターン） |

このメタデータと、標準側の公開型・登録操作、個別操作の効果・権限、共通の導入判定との対応は、実行台帳F719で照合する。

<a name="1-プラグインメタデータとマニフェスト"></a>

## 配布時の宣言

plugin metadata、bundle、runtime artifact、署名 policy に共通するフィールドは、[拡張プラグインの共通ランタイム契約の配布と成果物の解決](../extension-plugin-runtime.md#配布と成果物の解決)を正準とする。

本章では、parse plugin が追加で必要とする互換性情報と Capability 宣言だけを定義する。

<a name="11-idバージョン互換性"></a>

### ID・バージョン・互換性

parse plugin の識別情報と互換性情報を、次の宣言断片で示す。フィールドごとの検証条件は、宣言に続く表を参照する。

```reml
pub type PluginId = string       // 例: "reml.web.templating"
pub type PluginSemVer = SemVer

pub type alias PluginMetadata = {
  id: PluginId,
  version: PluginSemVer,
  checksum: Option<Digest>,
  description: Option<string>,
  homepage: Option<Url>,
  license: Option<string>,
  required_core: SemVerRange,         // Reml コア互換範囲
  required_cli: Option<SemVerRange>,  // `reml` CLI 互換範囲
}
```

| フィールド | 条件と扱い |
| --- | --- |
| `checksum` | マニフェスト内で提供された場合に限り、CLI / Runtime の検証に用いる。省略された場合は、CLI が取得元のハッシュを計算し、`PluginSignature` に含める。integrity と署名の扱いは[整合性と署名の検証結果](#整合性と署名の検証結果)を参照する。 |
| `required_core` | parse plugin API の互換範囲を示す。`register_plugin` は呼び出し時に、現在の言語・標準ライブラリ互換範囲と照合する。範囲外の場合は `PluginError::IncompatibleCore` を返す。 |
| `required_cli` | バンドル管理に使う CLI の互換バージョン範囲を表す。ランタイムのみで利用する場合は省略できる。 |

各フィールドの型・公開名、版の範囲と最小バージョンの関係、ハッシュの格納先と検証の接続は、実行台帳F721で照合する。

<a name="12-capability-宣言"></a>

### Capability 宣言

parse plugin が提供する Capability の情報を、次の宣言断片で示す。フィールドごとの条件と用途は、宣言に続く表を参照する。

`StageRequirement` は成熟度の要求を表し、`Experimental`・`Beta`・`Stable` は要求に渡す成熟度の値である。

```reml
pub type alias ParserPluginCapability = {
  name: CapabilityId,              // 例: "parser.atomic"
  version: PluginSemVer,
  stage: StageRequirement,         // 要求: 完全一致 Exact / 下限 AtLeast
  effect_scope: Set<EffectTag>,
  traits: Set<string>,                // 追加メタデータ（"cut", "telemetry" 等）
  since: Option<PluginSemVer>,
  deprecated: Option<PluginSemVer>,
}
```

| フィールド | 条件と扱い |
| --- | --- |
| `stage` | Capability Registry で検証する成熟度の要求を、`StageRequirement` で指定する。`Exact(stage)` は完全一致、`AtLeast(stage)` は下限を表す。たとえば `StageRequirement::AtLeast(Beta)` は `Beta` 以上を要求し、`verify_capability_stage` と連携する。型と検証の定義は[std.system §22](../../std/system/reference.md#22-stdsystemruntime-stage-と-capability-検証)、plugin 共通の型・境界表現は[拡張プラグインの共通ランタイム契約のパッケージとの境界](../extension-plugin-runtime.md#パッケージとの境界)を参照する。 |
| `effect_scope` | capability の登録・実行で発生する言語効果タグの集合であり、`with_capabilities` 契約と `effects.contract.stage_mismatch` 診断（[std.system](../../std/system/reference.md)）の根拠となる。parser の backtrack / cut / trace は、この集合へ `parser` 効果として追加せず、`CapabilityId` と `traits` で表現する。 |
| `traits` | Capability 固有の性質を列挙する。たとえば cut 処理や、ハイライト用 semantic tokens を表す。DSL ガイドや IDE 連携での機能選択に利用する。 |

公開される Capability の情報と、登録・使用時の要求、効果タグ・traits・診断への接続は、実行台帳F722で照合する。

<a name="13-依存とバンドル構造"></a>

### 依存とバンドル構造

依存先への要求は `PluginDependency`、複数の parse plugin をまとめるバンドルは `PluginBundleManifest` で表す。次のコードは型の宣言断片である。CLI 入力の JSON 形式は、続く「Bundle JSON 形式」で扱う。

```reml
pub type alias PluginDependency = {
  id: PluginId,
  version: SemVerRange,
  capabilities: Set<CapabilityId>,
}

pub type alias PluginBundleManifest = {
  bundle_id: string,
  bundle_version: PluginSemVer,
  plugins: List<ParserPlugin>,
  signature: Option<PluginSignature>,
}
```

| 対象 | 条件と扱い |
| --- | --- |
| 依存先の Capability | `PluginDependency.capabilities` で、依存先プラグインから最低限必要な Capability を指定する。`register_plugin` は、依存する Capability が Stage 条件を満たすか検証する。 |
| バンドルと個別プラグインの識別 | CLI は `bundle_id` / `bundle_version` をキャッシュ・更新判定に利用する。`plugins` 内の各プラグインは `metadata.id` で一意に識別される。 |
| 配布単位と検証結果 | バンドル（`register_bundle`）は、複数プラグインをまとめて配布する単位である。現行の `signature.algorithm = "digest-only-v1"` は、互換フィールド名を持つ integrity envelope であり、publisher の暗号署名ではない。暗号署名を検証した場合だけ `signature_verified` を返してよい。 |

依存先の版・Capability・Stage、バンドルと個別プラグインの型・識別情報、登録の順序と失敗時の扱いは、実行台帳F723で照合する。

<a name="bundle-json-形式cli-連携用"></a>

#### CLI に渡すバンドル JSON

共通の bundle JSON 形式と `runtime_artifacts[]` の必須フィールドは、[拡張プラグインの共通ランタイム契約の実行成果物の選択](../extension-plugin-runtime.md#実行成果物の選択)と[拡張プラグインの共通ランタイム契約のバンドル JSON と署名](../extension-plugin-runtime.md#バンドル-json-と署名)を正準とする。

CLI が読み込むバンドルファイルは JSON とする。次の parse plugin 用テンプレートは、ファイルの配置と artifact 記述の形を示す。共通契約と矛盾する場合は [拡張プラグインの共通ランタイム契約](../extension-plugin-runtime.md)を優先する。

JSON 中の `signature` は、置く位置によって役割が異なる。

| JSON 内の位置 | このテンプレートでの役割 |
| --- | --- |
| `signature` | `algorithm = "digest-only-v1"` と `bundle_hash` で表す、bundle 全体の integrity envelope。publisher の暗号署名とは区別する。 |
| `plugins[*].runtime_artifacts[].signature` | 将来の artifact 署名用 opaque metadata。発行元署名はバンドルの署名情報で検証する。 |

`sha256:<hex>` はプレースホルダーである。利用時には、artifact の digest と、`reml.plugin.bundle-digest.v1` による bundle hash を、それぞれ実際の値に置き換える。

```json
{
  "bundle_id": "bundle.demo",
  "bundle_version": "0.1.0",
  "plugins": [
    {
      "manifest_path": "plugins/demo/reml.toml",
      "runtime_artifacts": [
        {
          "kind": "wasm",
          "target": "wasm32-wasip2",
          "path_or_uri": "plugins/demo/plugin.wasm",
          "digest": "sha256:<hex>",
          "signature": "opaque-artifact-metadata",
          "capability_profile": "safe",
          "stage_requirement": "at_least:beta"
        }
      ]
    },
    {
      "manifest_path": "plugins/extra/reml.toml",
      "runtime_artifacts": [
        {
          "kind": "wasm",
          "target": "wasm32-wasip2",
          "path_or_uri": "plugins/extra/plugin.wasm",
          "digest": "sha256:<hex>",
          "signature": "opaque-artifact-metadata",
          "capability_profile": "safe",
          "stage_requirement": "at_least:beta"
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

| 対象 | 条件と扱い |
| --- | --- |
| `plugins[*].manifest_path` | バンドル JSON からの相対パスとして解釈する。 |
| `plugins[*].runtime_artifacts[]` | 実行時に利用するアーティファクト記述の正式な正準項目とする。正規配布では registry metadata を真実源とし、bundle の同項目は開発・ローカル検証向けのオーバーレイとして扱う。 |
| 旧入力の拒否 | `plugins[*].module_path` の互換受理は終了している。現行入力では `runtime_artifacts[]` を必須とし、`module_path` 単独入力と `--legacy-module-path` を拒否する。 |
| `bundle_hash` | [拡張プラグインの共通ランタイム契約のバンドル JSON と署名](../extension-plugin-runtime.md#バンドル-json-と署名)の `reml.plugin.bundle-digest.v1` から算出する。bundle の配置先には依存しない。 |
| integrity envelope がない場合 | `VerificationPolicy::Permissive` では検証をスキップし、`Strict` では失敗とする。 |

`runtime_artifacts[]` の最小必須フィールド:

| フィールド | 説明 |
| --- | --- |
| `kind` | 実行形式。最低 `wasm` / `native` を許可 |
| `target` | ターゲットプロファイル識別子（例: `wasm32-wasip2`） |
| `path_or_uri` | bundle 相対パスまたは取得 URI |
| `digest` | `sha256:<hex>` 形式のダイジェスト |
| `signature` | 将来の artifact 署名用 opaque metadata。発行元署名はバンドルの署名情報で検証する |
| `capability_profile` | `safe` / `privileged` / `unsafe` などの能力プロファイル |
| `stage_requirement` | Capability Stage 要件。正準 wire encoding は `exact:stable` / `at_least:beta` 形式 |

`kind` に `native` を指定できることと、native artifact を実行できることは区別する。共通の実行条件と現行の制限は、[拡張プラグインの共通ランタイム契約の実行形式と対応環境](../extension-plugin-runtime.md#実行形式と対応環境)で確認する。

型付きバンドルと JSON の対応、各入力経路での必須・任意項目、Schema・実装・監査との整合は、実行台帳F724で照合する。

<a name="2-登録-api-とランタイム契約"></a>

## パーサーの登録と呼び出し

本節は、parse plugin 固有の登録 API と、その検証・監査の手順を定める。

登録処理を読む際は、API の手順と、実行を許可する条件を分けて確認する。

| 確認する内容 | 参照先 |
| --- | --- |
| 構造体と登録用 callback | [`ParserPlugin` 構造](#parserplugin-構造) |
| 個別登録・バンドル登録・Capability 要求と処理順 | [ランタイムの登録 API](#ランタイムの登録-api) |
| callback の実行を有効にする条件 | [マニフェストと登録 API の使い分け](#マニフェストと登録-api-の使い分け) |
| 共通の導入判定、監査・失敗分類 | [Extension Plugin Runtime](../extension-plugin-runtime.md) |

<a name="23-api-2層モデルmanifest-only--register-enabled"></a>

### マニフェストと登録 API の使い分け

API 2層モデルの共通監査・失敗分類は、[拡張プラグインの共通ランタイム契約の監査・診断・失敗分類](../extension-plugin-runtime.md#監査診断失敗分類)を正準とする。本章では、`register-enabled` で許可される parse plugin 登録面を補足する。

本章の正式運用は、次の2層モデルとする。

| モード | 位置付け・動作 | 有効化条件 | 監査ログ |
| --- | --- | --- | --- |
| `manifest-only` | 正規経路。manifest と registry metadata に基づく静的登録を行う。 | 既定モードとする。 | `plugin.api_mode=manifest_only` を出力する。 |
| `register-enabled` | 任意拡張。`ParserPlugin.register` の実行を明示条件下で許可する。 | Capability / Stage / 審査条件を満たした場合のみ有効化する。 | `plugin.api_mode=register_enabled` を必須出力する。 |

表のモード名ではハイフン（`manifest-only` / `register-enabled`）、`plugin.api_mode` の値ではアンダースコア（`manifest_only` / `register_enabled`）を用いている。

`wasm_plugin_host` を有効にしたRustランタイムの公開API `parse::plugin::register_bundle_with_approval` は、明示的な審査結果を受け取る。承認はプラグインIDと版、正規化したプロジェクトルート、利用可能なCapabilityと成熟度要件、許可した登録操作と名前を指定する。全コールバックの承認条件を実行前に照合する。発行元署名を確認した `safe` Wasm の `plugin.register` が登録内容を返す。ホストのファイル・通信機能を登録コールバックに提供しない。

コールバックの結果はパーサー・スキーマ・診断定義と、マニフェストで宣言したCapabilityの一覧である。操作と名前を個別に承認範囲と照合する。公開した定義は、対象プロジェクトを指定した `lookup_plugin_definition` で参照する。リテラル構文は `registered_literal_parser` でパーサーとして取得できる。

モードの選択主体、審査条件・許可情報、登録と監査への接続は、実行台帳F727で照合する。

<a name="231-2層共通の監査イベント区分必須"></a>

#### 共通の監査イベント

どちらのモードも[共通の監査イベント](../extension-plugin-runtime.md#51-監査イベント6区分)を使う。登録 API の区分には、モードに応じた結果を記録する。

`register_api` の扱いは、モードごとに次のように定める。

| モード | 必須の扱い |
| --- | --- |
| `register-enabled` | `register_api` を必須イベントとする。 |
| `manifest-only` | `register_api` の `status = "not_applicable"` を必須記録とする。 |

[`ParserPlugin` 構造](#parserplugin-構造)の「推奨する監査イベント名」と、本節で定める共通区分・モード別記録の必須条件を読み分ける。

各記録の発行時点・相関情報、失敗時の記録、`not_applicable` と実際の登録処理との対応は、実行台帳F728で照合する。

<a name="232-2層共通の失敗分類必須"></a>

#### 共通の失敗分類

分類キーは、失敗原因をまとめるための区分である。原因の特定には、個別の `PluginError` や各層の詳細診断を読み合わせる。

プラグイン導入・検証の失敗は、[共通の失敗分類](../extension-plugin-runtime.md#53-失敗分類)の `policy_violation`、`integrity_failure`、`compatibility_failure`、`runtime_failure` へ対応付ける。ハッシュの不一致と発行元署名の不一致は、詳細診断と監査イベントで区別する。

CLI / frontend / runtime は、詳細エラーを返す場合でも、該当する上記分類キーを同時に返さなければならない。

個別の `PluginError`・診断と共通分類への写像、request / response・CLI出力・監査での情報保持は、実行台帳F729で照合する。

<a name="24-cli-責務境界reml-add--reml-plugin-install"></a>

### 依存の追加とプラグインの導入

CLI と runtime の共通責務境界は、[拡張プラグインの共通ランタイム契約の導入・検証・ドライラン](../extension-plugin-runtime.md#導入検証ドライラン)と[拡張プラグインの共通ランタイム契約の処理系の責務](../extension-plugin-runtime.md#処理系の責務)を正準とする。本節では、parse plugin の導入例として次の責務を扱う。

| 正規コマンド | 導線と担当範囲 |
| --- | --- |
| `reml add` | Package 導線の正規コマンド。依存宣言の更新、lock ファイル更新、registry 解決のみを担当する。 |
| `reml plugin install` | Plugin 導線の正規コマンド。canonical digest による integrity 検証、Capability / Sandbox 判定、導入可否決定と導入実行を担当する。対応する暗号署名 envelope がある版では、署名検証も行う。 |

`reml plugin install` の担当範囲は、導入全体の処理を示す。CLI が入力を解釈して request を組み立て、runtime が導入可否を最終判定する。

`--bundle` の許可条件と拒否時の動作は、次のとおりとする。

| 条件 | 扱い |
| --- | --- |
| `dev` 環境で `--dev --bundle PATH` を指定 | 開発用バンドルを検証する。 |
| `--dev` の省略、または `staging`・`prod` 環境 | ランタイムは拒否し、監査イベント `plugin.install.bundle_rejected` を出力する。 |

取得済みのレジストリ情報を使う `--offline` と、開発用バンドルの導入条件は[レジストリと開発用バンドル](../extension-plugin-runtime.md#21-配布導線)に従う。

CLI 入力例。`--dev` で開発モードを明示する。

```bash
reml plugin install --bundle plugins/bundle.json --dev --policy strict
reml plugin install --bundle plugins/bundle.json --dev --policy permissive
reml plugin install --bundle plugins/bundle.json --dev --policy strict --output json
```

これらは引数の組合せを示す未実行の例である。`plugins/bundle.json` は事前に用意する必要があり、導入の可否は runtime の検証結果に従う。

CLI の入力処理と runtime の最終判定、registry / bundle の経路、開発フラグと実行環境の対応は、実行台帳F730で照合する。

<a name="21-parserplugin-構造"></a>

### `ParserPlugin` 構造

`ParserPlugin` は、プラグインの情報と登録用 callback をまとめる。`PluginRegistrar` は、callback から利用する登録操作と監査用の入口をまとめる。

```reml
pub type alias ParserPlugin = {
  metadata: PluginMetadata,
  capabilities: List<ParserPluginCapability>,
  dependencies: List<PluginDependency>,
  register: fn(PluginRegistrar) -> Result<(), PluginError>, // effect {plugin, runtime}
}

pub type alias PluginRegistrar = {
  register_capability: fn(ParserPluginCapability) -> Result<(), PluginError>,
  register_parser: fn(string, Parser) -> Result<(), PluginError>,
  register_schema: fn(string, Schema) -> Result<(), PluginError>,
  register_diagnostic: fn(DiagnosticDescriptor) -> Result<(), PluginError>,
  with_audit: fn(fn(AuditContext) -> Result<(), PluginError>) -> Result<(), PluginError>,
}
```

| 対象 | 契約 |
| --- | --- |
| `register` | 実行は、[マニフェストと登録 API の使い分け](#マニフェストと登録-api-の使い分け)の有効化条件を満たした `register-enabled` で許可される。この条件で、クロージャはプラグイン読み込み時に一度だけ呼び出され、提供するパーサ・スキーマ・診断を `PluginRegistrar` 経由で登録する。 |
| `with_audit` | 監査コンテキストを注入し、`audit.log("plugin.install", …)` のような記録を保証する。 |
| 推奨する監査イベント名 | `plugin.install`、`plugin.register_capability`、`plugin.verify_integrity` を推奨する。 |
| 暗号署名の監査イベント名 | 暗号署名を実際に検証する経路だけが `plugin.verify_signature` を使用できる。 |

公開型・callback の所有権と寿命、登録権限、監査コンテキストと記録の接続は、実行台帳F725で照合する。

<a name="22-ランタイム-api"></a>

### ランタイムの登録 API

次は、個別登録・バンドル登録・Capability 要求の3つの入口である。

```reml
fn register_plugin(plugin: ParserPlugin, registry: CapabilityRegistry) -> Result<CapabilitySet, PluginError>
fn register_bundle(bundle: PluginBundleManifest, registry: CapabilityRegistry) -> Result<List<CapabilitySet>, PluginError>
fn with_capabilities(required: Set<CapabilityId>, parser: Parser) -> Result<Parser, PluginError>
```

`register_plugin` は、次の順序で検証と登録を行う。

| 順序 | 処理 |
| --- | --- |
| 1 | `required_core` / `required_cli` の互換性をチェックする。 |
| 2 | 依存 Capability の存在を確認し、Stage 条件を検証する（`verify_capability_stage`）。 |
| 3 | `register-enabled` の承認条件を満たす場合にだけ `register` コールバックを実行する。コールバックは `PluginRegistrar` を使って定義を登録する。 |
| 4 | `CapabilityRegistry.plugins.register_plugin` で Capability を公開する。 |
| 5 | 監査ログを発行する（`plugin.install`）。 |

戻り値の利用、バンドルの失敗、要求集合の検証は、次のように扱う。

| 対象 | 契約 |
| --- | --- |
| 戻り値の再利用 | `CapabilitySet` は [std.system](../../std/system/reference.md) で定義された Capability ID の集合である。`with_capabilities` や CLI ステータス表示で再利用する。 |
| バンドル登録 | `register_bundle` は各プラグインの登録を仮置きする。名前の照合と全件の公開を同じ書き込みロックで行い、別の処理からは公開済みの登録だけが見える。 |
| バンドル登録の失敗 | 衝突などで失敗すると仮登録を破棄し、既存の登録を保持する。`plugin.registration.rollback` に失敗したプラグイン、操作、原因と、登録が適用されなかったことを記録する。 |
| Capability 要求集合 | 要求集合の検証は `CapabilityRegistry::verify_requirement_set` へ委譲する。不足時は `PluginError::MissingCapability` を返す。 |

各操作の公開型・効果・所有権、検証順序と有効化条件、途中失敗・取り消し・監査の対応は、実行台帳F726で照合する。

<a name="25-plugin-sandbox-の-request--response-契約"></a>

### サンドボックスの要求と応答

plugin action の request / response は、[拡張プラグインの共通ランタイム契約の導入・検証・ドライラン](../extension-plugin-runtime.md#導入検証ドライラン)を正準とする。本節の型断片は、旧版の parse plugin 章内で用いた説明として残す。実装追従時は、[拡張プラグインの共通ランタイム契約](../extension-plugin-runtime.md)を基準にし、[現在の Rust 契約の窓口](../../../runtime/src/runtime/plugin_action_contract.rs)を適合確認の実装参照先として読む。

plugin sandbox を介する `install` / `verify` / `dry-run` は、次の2層契約として扱う。

| 層 | 責務 |
| --- | --- |
| frontend | 入力 envelope を組み立てる。 |
| runtime | 最終判定を行い、正規化済み response を返す。 |

旧断片と現在の request / response の対応、入力から最終判定までの情報保持は、実行台帳F731で照合する。

<a name="251-共通-request-envelope"></a>

#### 共通の要求形式

以下は、§2.5で位置付けた旧版の説明用断片である。現在の完全な入力形式は、[拡張プラグインの共通ランタイム契約の共通の要求形式](../extension-plugin-runtime.md#共通の要求形式)を参照する。

```reml
pub type PluginActionRequest = {
  request_id: string,
  stage: string,                 // "dev" | "staging" | "prod"
  plugin_ref: string,            // plugin id / registry ref / bundle ref
  policy_profile: string,        // strict | balanced | permissive
  artifact_digest: Option<Digest>,
  caller_context: Map<string, Json>,
}
```

旧断片の各フィールドは、次のように読む。

| 旧断片のフィールド | 読み方 |
| --- | --- |
| `request_id` | リクエストの識別子。 |
| `stage` | plugin action の実行環境。旧断片では `string` で `dev` / `staging` / `prod` を表す。 |
| `plugin_ref` | plugin ID、registry 参照、または bundle 参照。 |
| `policy_profile` | 検証 policy。旧断片では `string` で `strict` / `balanced` / `permissive` を表す。 |
| `artifact_digest` | アーティファクトの digest。旧断片の型は `Option<Digest>`。 |
| `caller_context` | 呼び出し元の情報を持つ `Map<string, Json>`。 |

現在の正準契約で使う型とフィールドは、次のとおりである。

| 情報 | 現在の型・フィールド |
| --- | --- |
| 実行環境 | `deployment_stage: PluginDeploymentStage` |
| 検証 policy | `policy_profile: PluginVerificationPolicy` |
| artifact の digest | `artifact_digest: Option<string>` |

`action`、`dev_mode`、`offline_mode`、`extensions` なども持つため、旧断片だけから現在の request を組み立てない。

| 対象 | 本章での扱い |
| --- | --- |
| 受理する操作 | `install` / `verify` / `dry-run` の3操作は、必ず `PluginActionRequest` を受理する。 |
| frontend の検証範囲 | 構文、必須フィールド、明白な型不整合の検証に限る。integrity / 暗号署名 / Capability / Sandbox / Stage の最終判定を行ってはならない。 |
| `caller_context` | `approval_token`、`actor_id`、`invocation_mode`、`source=registry\|bundle` など、runtime が監査へ転記する値を格納してよい。 |

現在のフィールド・wire 名への対応と、`caller_context` / `extensions` を通じた許可情報・経路・監査の受け渡しは、実行台帳F732で照合する。

<a name="252-操作別-response最小必須"></a>

#### 操作ごとの応答

以下の型断片は、§2.5に示した旧版の説明として残す。現在の完全な定義は、[拡張プラグインの共通ランタイム契約の導入・検証・ドライラン](../extension-plugin-runtime.md#導入検証ドライラン)を参照する。

```reml
pub type PluginInstallResponse = {
  decision: string,                     // allow | deny
  source: string,                       // registry | bundle
  resolved_runtime_artifacts: List<Json>,
  legacy_format: bool,
  failure_class: Option<string>,        // policy_violation | integrity_failure | compatibility_failure | runtime_failure
  audit_event_id: string,
}

pub type PluginVerifyResponse = {
  decision: string,                     // allow | deny
  source: string,                       // registry | bundle
  resolved_runtime_artifacts: List<Json>,
  legacy_format: bool,
  failure_class: Option<string>,        // policy_violation | integrity_failure | compatibility_failure | runtime_failure
  integrity_result: string,             // pass | warn | fail | not_applicable
  signature_result: string,             // 暗号署名なしなら not_applicable
  capability_result: string,            // pass | fail
  sandbox_result: string,               // pass | fail
}

pub type PluginDryRunResponse = {
  decision: string,                     // allow | deny
  source: string,                       // registry | bundle
  resolved_runtime_artifacts: List<Json>,
  legacy_format: bool,
  failure_class: Option<string>,        // policy_violation | integrity_failure | compatibility_failure | runtime_failure
  would_install: bool,
  blocking_reasons: List<string>,
  warnings: List<string>,
}
```

旧型断片の共通フィールドと、操作ごとのフィールドは次のように読む。

| 共通フィールド | 読み方 |
| --- | --- |
| `decision` | `allow` または `deny` の判定。 |
| `source` | `registry` または `bundle` の導線。 |
| `resolved_runtime_artifacts` | 最終判定に使った、正規化済みアーティファクトの集合。 |
| `legacy_format` | 保存済み旧結果の読取り互換を表す。 |
| `failure_class` | 該当する共通失敗分類。旧型断片の型は `Option<string>`。 |

| 操作 | 旧型断片に追加されるフィールド |
| --- | --- |
| `install` | 代表する監査イベントの `audit_event_id`。 |
| `verify` | `integrity_result`、`signature_result`、`capability_result`、`sandbox_result`。暗号署名がない場合、`signature_result` は `not_applicable`。 |
| `dry-run` | 導入予定を示す `would_install`、妨げとなる理由の `blocking_reasons`、警告の `warnings`。 |

現在の正準契約では、旧型断片の文字列や `Json` を、用途に応じた型で表す。主な違いは次のとおりである。

| 情報 | 現在の型・配置 |
| --- | --- |
| 判定 `decision` | `PluginDecision`。 |
| 検証結果（`verify` の4項目） | `PluginVerificationResult`。 |
| `resolved_runtime_artifacts` | `List<PluginResolvedRuntimeArtifact>`。 |
| `failure_class` | `Option<PluginFailureClass>`。 |
| 保存済み旧結果の `legacy_format` | `extensions.legacy_format`。旧型断片のトップレベルフィールドと混同しない。 |

`source` の型も、旧型断片の `string` に対して現在は `Option<string>` である。値の語彙に関する規則は下表に示す。値を省略できる条件と、拒否・エラー時の情報保持はF733の照合事項であり、型の比較だけで省略条件を確定しない。

response と操作に対する規則は、次のとおりとする。

| 対象 | 規則 |
| --- | --- |
| `dry-run` | 副作用を持たない判定専用操作として実装し、導入実行を行ってはならない。 |
| `source` | `registry` または `bundle` のみを許可する。 |
| `resolved_runtime_artifacts[]` | runtime が最終判定に使用した正規化済みアーティファクト集合を返す。 |
| `legacy_format` | 保存済み旧結果の読取り互換に限る。 |
| `failure_class` | runtime は、各 response に本章 [共通の失敗分類](#232-2層共通の失敗分類必須)のキーをこのフィールドとして返せる形式を維持しなければならない。 |

診断コードは層別に分離する。

| 診断コードの対象 | 由来する層 |
| --- | --- |
| 入力系 | frontend。 |
| 最終判定系 | runtime policy。 |
| 実行系 | runtime 実行時。 |

旧型と現在の response、拒否・エラー時の情報保持、`dry-run` の副作用の範囲と必須監査との関係は、実行台帳F733で照合する。

<a name="253-permissive-利用時の強制監査"></a>

#### Permissive の要求を処理するときの監査

runtime が `permissive` の request を扱う場合は、次の要件に従う。

| 条件 | 必須の扱い |
| --- | --- |
| `policy_profile = "permissive"` の request を runtime が受理する場合 | response に対応する監査イベントに、[本章のPermissive 例外の監査](#permissive-例外の監査)の必須フィールドをすべて含めなければならない。 |
| `prod` で `permissive` を要求した request | `deny` とし、`failure_class = Some("policy_violation")` を返す。 |

上の2行は、受理時に残す監査情報と、本番で要求された場合の拒否をそれぞれ定める。監査フィールドが揃っていることは、`prod` での `permissive` を許可する条件にはならない。

監査8項目の検証と実際のイベントへの受け渡し、policy の解決結果、拒否時の失敗分類は、実行台帳F734で照合する。

<a name="3-監査セキュリティ統合"></a>

## 署名・権限判定と監査

共通のセキュリティ契約と、parse plugin 固有の接続は、次のように分ける。

| 対象 | 本章の位置付け |
| --- | --- |
| integrity / 署名 policy、Capability class、Sandbox profile、Permissive 監査8項目、`prod + permissive` の fail-closed | [拡張プラグインの共通ランタイム契約の導入を許可する条件](../extension-plugin-runtime.md#導入を許可する条件)を正準とする。 |
| parse plugin の監査コンテキスト | `PluginRegistrar` と `std.parse` の診断へ接続する観点を、本章で補足する。 |

parser 固有の登録・capability・hookと、診断・監査の参照先は、[std.parse §13 `std.parse.plugin`](../../std/parse/reference.md#13-stdparseplugin)から辿れる。

監査コンテキスト、登録操作、parser 診断の型・効果・所有権と相関情報の対応は、実行台帳F735で照合する。

<a name="31-integrity署名ステージ検証の連携"></a>

### 整合性と署名の検証結果

以下は、本章で用いる integrity envelope の宣言断片である。

```reml
pub type alias PluginIntegrityEnvelope = {
  algorithm: IntegrityAlgorithm,    // current: "digest-only-v1"
  bundle_hash: Digest,
}

fn verify_plugin_integrity(envelope: PluginIntegrityEnvelope, policy: VerificationPolicy) -> Result<IntegrityStatus, PluginError>
```

整合性の検証と暗号署名は、次のように区別する。

| 対象 | 契約 |
| --- | --- |
| 正準ハッシュの照合 | `reml.plugin.bundle-digest.v1` の再計算結果と `bundle_hash` を照合する。成功を `integrity_checked` として記録する。 |
| bundle JSON の `signature` キー | 互換維持のため残す。ただし、`digest-only-v1` envelope を暗号署名として扱ってはならない。 |
| publisher の暗号署名 | `version=reml.plugin.signature/1`、`algorithm=ed25519`、署名 bytes、`key_id`、`bundle_hash`、任意の `expires_at` を持つ。 |
| local trust store | runtime は、key の期限と失効時刻も検証する。 |

公開 CLI は導入環境を問わず `strict` を既定とする。開発で `permissive` を使う場合は例外を明示し、期限と監査の共通要件を適用する。本番での `permissive` は拒否する。検証の優先順位、署名を求める経路、鍵の期限は共通契約に従う。 [整合性と署名の方針](../extension-plugin-runtime.md#41-integrity署名-policy) [例外の条件](../extension-plugin-runtime.md#44-permissive-監査8項目)

監査イベントも、整合性と暗号署名で分ける。

| 検証の対象 | 監査イベント |
| --- | --- |
| integrity | 検証結果は `plugin.verify_integrity`、失敗は `plugin.integrity.failure` に記録する。 |
| 実際の暗号署名検証 | この経路だけが `plugin.verify_signature` / `plugin.signature.failure` を使用する。 |

install cache は、整合性と暗号署名の検証結果を、別のフィールドで管理する。

| フィールド | 表す結果 |
| --- | --- |
| `integrity_status` | 整合性の検証結果。 |
| `signature_status` | 暗号署名の検証結果。 |

旧 cache の `signature_status=verified` は、G2 migration で `integrity_status=integrity_checked` に移し、署名済みとはみなさない。

envelope の型・検証順序、鍵の期限と失効、監査・cache の状態、旧例との対応は、実行台帳F736で照合する。

<a name="32-セキュリティポリシー"></a>

### 登録時に適用する方針

追加の制約、登録時の検査、CLI の policy は、次のように扱う。

| 対象・条件 | 扱い |
| --- | --- |
| プラグインが追加する制約 | `SecurityCapability.apply_plugin_policy` を通じて適用できる。`policy_digest` を監査ログに埋め込み、ポリシー変更を追跡できるようにする。 |
| 依存関係に `effect {unsafe}` を含む Capability がある場合 | `PluginRegistrar.register_capability` は `EffectScope::contains("unsafe")` を確認し、未定義の効果タグ登録を禁止する。 |
| 方針の緩和に関する警告案 | `--policy permissive` で導入方針を緩和した場合、DSL 固有の警告 `PluginWarning::PolicyDowngrade` に対応付ける。公開 CLI の既定値と判定は共通契約に従う。 |

policy 適用・効果タグ検査の公開型、バンドル配布時のCLI既定値と環境別policy・警告の対応は、実行台帳F737で照合する。

<a name="33-permissive-利用時の監査要件必須"></a>

### Permissive 例外の監査

`VerificationPolicy::Permissive` を適用する場合は、[共通の監査項目と例外の期限](../extension-plugin-runtime.md#44-permissive-監査8項目)を適用する。その `expires_at` は導入方針の例外の期限を表す。署名やトラストストアの鍵にも、それぞれの検証期限がある。

本番で `permissive` を要求した場合は、`policy_violation` で拒否し、`plugin.signature.policy_violation` を記録する。

監査8項目の生成・検証・保存、期限の境界と再評価、本番拒否と解決policyの対応は、実行台帳F738で照合する。

<a name="4-エラーモデルと診断"></a>

## エラーと診断

以下は、本章のエラー型の宣言断片である。

```reml
pub enum PluginError =
  | MissingCapability { id: CapabilityId, required_stage: StageRequirement }
  | StageViolation { id: CapabilityId, required_stage: StageRequirement, actual_stage: CapabilityStage }
  | IncompatibleCore { required: SemVerRange, actual: SemVer }
  | BundleInstallFailed { failed_at: PluginId, cause: Box<PluginError> }
  | SignatureMismatch { plugin: PluginId }
  | VerificationFailed { policy: VerificationPolicy, reason: string }
  | RegistrarError { operation: string, cause: Diagnostic }
  | IO { path: Path, cause: IOError }
```

個別エラーと共通の `failure_class` は、用途が異なる。個別エラーは失敗ごとの情報を表し、[共通の `failure_class`](#232-2層共通の失敗分類必須)は導入判定を集計するための共通分類を表す。共通分類は、個別エラーの型名や診断コードを置き換えるものではない。

各エラーと診断・監査の対応は、次のとおりとする。

| 対象 | 診断・監査での扱い |
| --- | --- |
| `StageViolation` | `Diag.EffectDiagnostic.stage_violation` を生成し、段階的採用シナリオのガードとして機能する。シナリオの旧参照先 `../notes/dsl/dsl-plugin-roadmap.md` は現在未配置であり、原資料と適用範囲の照合を要する。 |
| `RegistrarError` | `register_capability` などの呼び出しから得られた診断をカプセル化する。プラグイン開発者は、`Diagnostic::with_plugin_context(plugin_id)` を用いて発生箇所を明示する。 |
| canonical digest / path 正規化の失敗 | `IntegrityInvalid` と `plugin.integrity.failure` に対応付ける。 |
| 暗号署名 envelope の失敗 | `SignatureInvalid` と `plugin.signature.failure` に対応付け、整合性の失敗と分離する。 |

宣言型・payload、Stage 診断と旧ロードマップ、個別エラーと共通失敗分類の対応は、実行台帳F739で照合する。

以下は、本章の警告型の宣言断片である。

```reml
pub enum PluginWarning =
  | DeprecatedCapability { id: CapabilityId, deprecated_since: PluginSemVer }
  | ExpiringSignature { plugin: PluginId, valid_until: Timestamp }
  | PolicyDowngrade { plugin: PluginId, policy: VerificationPolicy }
```

警告の収集と提示は、次のように行う。

| 提示先 | 扱い |
| --- | --- |
| CLI の表示結果 | `PluginInstallReport` に警告を収集する。この型はCLIが表示する結果構造である。 |
| JSON 出力 | `warnings: [...]` に警告を列挙する。 |
| IDE | ランタイム側で `Diagnostics::emit_warning` を通じて提示する。 |

警告型と収集先、JSON / IDE への提示、診断・監査との情報保持は、実行台帳F740で照合する。

<a name="5-cli-プロトコル付録"></a>

## 開発用バンドルの導入と旧 CLI 契約

`reml plugin install --bundle <bundle> --dev` から始まる導入全体の手順を、次に示す。CLI の入力・応答処理と、runtime に委譲する最終判定・登録を含む流れであり、層別の責務は[拡張プラグインの共通ランタイム契約の処理系の責務](../extension-plugin-runtime.md#処理系の責務)に従う。

| 順序 | 導入処理 |
| --- | --- |
| 1 | バンドルマニフェストを取得し、`checksum` を検証する。 |
| 2 | integrity envelope を `verify_plugin_integrity` に渡し、policy に応じて canonical digest を検証する。対応する暗号署名 envelope がある版では、その後に署名を検証する。 |
| 3 | 依存プラグインを解決し、未解決の場合は `PluginError::MissingCapability` を報告する。 |
| 4 | バンドル内の各プラグインを `register_bundle` に渡し、成功時に `audit.log("plugin.install", …)` を記録する。 |

ここでは入力形式と処理順序を示し、導入・検証の実行結果は示さない。bundle の開発モードを `--dev` で明示しており、実行時には `<bundle>` を用意したバンドルのパスへ置き換える。

### 旧バンドル検証の出力

次の表は、発行元署名を導入する前の G2 時点の出力を読むときに使う。

| 項目 | G2時点の扱い |
| --- | --- |
| 処理 | canonical digest 検証までを実行し、登録は行わない。 |
| 出力の最小セット | `bundle_id` / `bundle_version` / `integrity_status` / `bundle_hash` / `manifest_paths`。 |
| 暗号署名を検証していない場合 | `signature_status` は出力しない。 |

現在の `verify` の検証範囲と応答は、[拡張プラグインの共通ランタイム契約の検証結果](../extension-plugin-runtime.md#検証結果)を参照する。

### 管理操作の設計案

`status` と `revoke` の公開段階は計画中である。次の表は設計案を示す。

| planned 管理操作 | 実装Gate後の予定動作 |
| --- | --- |
| `reml plugin status` | 登録済みプラグインを列挙し、Capability Stage・署名有効期限・最終検証時刻を表示する。結果を `status.json` としてエクスポートでき、CI で `StageRequirement` の逸脱を検出する。 |
| `reml plugin revoke <id>` | 対象プラグインを無効化し、`CapabilityRegistry.plugins.revoke_plugin` を起動する。無効化イベントは `plugin.revoke` として監査ログに残す。 |

bundle 直 install（`--bundle`）は、開発・ローカル検証・オフライン用途を主用途とする。本番導線では、registry 解決を正規経路とする。

開発用バンドルは[プラグイン開発ガイド](../../../docs/guides/dsl/plugin-authoring.md)の手順で検証できる。公開 CLI と設定形式は[共通ランタイム契約](../extension-plugin-runtime.md)に従う。

導入手順と層別責務、G2の説明と現在の検証、planned管理操作の提供条件は、実行台帳F741で照合する。

<a name="05-改訂案標準ライブラリとの接続"></a>

## 標準ライブラリとの接続に関する設計案

以下は、標準ライブラリとの接続方針を整理するための改訂案である。

| 改訂案 | 整理・追記する内容 |
| --- | --- |
| DSL キットとの接続 | `std.parse.embedded` / `std.tools.*`（[std.parse](../../std/parse/reference.md)、[std.tools](../../std/tools/reference.md)）から利用する Capability を整理し、プラグイン導入時の互換性チェックを明文化する。 |
| 運用ガイドの更新 | 内蔵 DSL と外部 DSL の境界は[DSLの言語仕様](../../../spec/boundaries/dsl.md)を参照する。 |

各案の具体化、採用・保留の判断とガイドへの反映範囲は、実行台帳F720で扱う。
