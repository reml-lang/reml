# DSL の公開と拡張

DSL の公開宣言、型・効果・権限の条件と、拡張機構との境界を定めます。グラフやパーサーの構築・実行は対応する標準ライブラリ契約に従います。

<a name="b11-dsl-エントリーポイントの宣言"></a>
<a name="dsl-entry-declaration"></a>
<a name="dsl-エントリーポイントの宣言"></a>

## 公開する入口の宣言

属性の対象・引数は[versioned catalog](../compile-time/attributes.md#3-versioned-catalog)、型付き実行グラフの役割は[型付き実行グラフ](../../libraries/std/language-api-context.md#b8-型付き実行グラフ)でも確認してください。

DSL（ドメイン固有言語）を他の処理から利用する入口は、通常のプログラムの起動入口とは区別します。

この節で扱うのは、`reml.toml` の `dsl.<name>.entry` が指すファイルに置き、同じDSLの `exports` で指定する公開シンボルです。

通常の `build.entry` を持つだけのプログラムに、DSL公開を要求するものではありません。

DSLの公開対象には `pub` と `@dsl_export` の両方が必要です。公開する値・関数の形は、次のように区別します。各行は宣言の形を示すものであり、本体や初期化式は省略しています。

| 公開するもの | 宣言の形 |
| --- | --- |
| パーサーの値 | `pub const entry_name: Parser<T>` |
| パーサーを返す関数 | `pub fn entry_name(args) -> Parser<T>`。引数を取ることもできます |
| 型付き実行グラフを返す関数 | `pub fn entry_name(args) -> ExecutionGraph<I, O>` |

属性の正準名・引数・対象は [属性契約](../compile-time/attributes.md)に従います。現在の対象は `Function` と `Const` です。

以前この節にあった `pub let` の公開形は、この対象一覧と一致しないため、現行の一覧には含めません。差と同期先は実行台帳の F22に記録しています。 実行台帳のF22

検査する条件は、公開する値や返値の型、属性の構造、効果・capability、manifestとの一致に分かれます。

`allows_effects` を省略した場合の許可集合は空であり、残余効果が許可集合を超えてはなりません。

許可した効果がある場合を含め、宣言に必要な境界は [DSL エクスポートの効果境界](#dsl_export_effects)で確認します。

単に `@dsl_export` が付いているだけで、すべての関数が無条件に副作用を持たないとはみなしません。

次は属性と公開宣言の関係を示す説明用の断片です。`AppConfig`、`root_object` などの定義や、実行グラフの適切な構築を別に要します。完全なprojectや実行確認済みの例としては扱いません。

```reml
module sample.config

// @dsl_export を使用し、DSLの構成や能力(capability)をコンパイラに伝えます
@dsl_export(category: "config", requires_capabilities: ["std.encode.manifest"], version: "0.1")
pub fn config_dsl() -> Parser<AppConfig> =
  root_object(builder => builder)

@dsl_export(name: "config_orchestrator", requires_capabilities: ["std.encode.manifest"])
pub fn config_orchestrator() -> ExecutionGraph<(), AppConfig> =
  std.concurrency.plan.flow(config_dsl)
```

DSLのentryをmanifestに登録した場合、公開名、カテゴリ、version、許可効果、要求capability、stageなどの情報を、sourceの宣言とmanifestの間で照合します。

manifestのモデルと検証の責務は [std.encode.manifest](../../libraries/std/encode/reference.md)、埋め込みDSLとの接続は [std.parse §14.5](../../libraries/std/parse/reference.md)を参照してください。

公開する値や戻り値が許容された型に合わないときは、`dsl.export.type_mismatch` を報告します。 公開型の検証

<a name="f-dsl機能の公開と互換性検証"></a>
<a name="dsl機能の公開と互換性検証"></a>

## 公開名・型・署名と互換性

公開宣言、署名record、descriptorとmanifestの比較を順に確認します。source recordの正本は[std.tools §3.1](../../libraries/std/tools/reference.md#31-stdtools-共通型)、潜在効果と許可集合の境界は[DSL エクスポートの効果境界](#dsl_export_effects)で確認してください。

DSLの公開では、利用者に見せるsourceの宣言、公開情報を運ぶdescriptor、manifest側の期待条件を照合します。

DSLの公開対象は`pub`と`@dsl_export`を持つFunctionまたはConstであり、値・返値の型条件は[DSL エントリーポイントの宣言](#dsl-entry-declaration)、属性の引数・対象は[属性契約](../compile-time/attributes.md)に従います。

| 検査・投影 | 確認する内容 |
| --- | --- |
| source宣言 | 公開対象・公開性・属性、ParserやExecutionGraphとしての型、潜在効果・要求Capabilityなどの条件を確認します。 |
| 署名・descriptorの構築 | 名前、category、許可効果、要求Capability、Stage境界等を、対応する表現へ正規化します。 |
| manifestとの照合 | 宣言したexportの存在、公開性・属性、category/version/効果/Capability/Stageの期待値との一致を検査します。 |
| graph等の詳細検査 | `input_shape` と `ExecutionGraph<I, O>` の厳密な条件は、typed port と graph validator の結果を用いて検査します。 |

これらは異なる検査です。

メタデータの照合に加え、公開する値の型と潜在効果はそれぞれ検査します。外部プラグインの実行時の動作は、プラグイン側の契約に従います。

外部 DSL を導入する場合の保証は、ここに挙げた個別の検査条件の範囲に限ります。

**sourceで使う署名record。** 次は、公開情報を表す型の宣言です。

`Stage`、`EffectTag`、`CapabilityId`、集合・リスト・map等の定義を前提とします。

型の正本は[std.tools §3.1](../../libraries/std/tools/reference.md#31-stdtools-共通型)を参照してください。

```reml
type DslStageBounds = {
  minimum: Option<Stage>,
  maximum: Option<Stage>,
  current: Option<Stage>,
}

type DslExportSignature<T> = {
  name: string,
  category: Option<string>,
  allows_effects: Set<EffectTag>,
  requires_capabilities: List<CapabilityId>,
  stage_bounds: Option<DslStageBounds>,
  extra: Map<string, T>,
}
```

`DslExportSignature<T>`は、上記 6 つの field を持ち、利用者が構築可能な readonly source record です。

`T`は`extra: Map<string, T>`の値型を表します。

<a name="f2-dsl-エクスポートの効果境界"></a>
<a name="dsl_export_effects"></a>
<a name="dsl-エクスポートの効果境界"></a>

## 公開時の効果と Capability

公開宣言、graphのcallable、Capability要求、manifestの各境界を分けて確認します。

本項は、DSLとして公開する宣言の効果・Capabilityの境界を定めます。公開対象の型と `pub` の条件は [DSL エントリーポイントの宣言](#dsl-entry-declaration)、属性名・引数・対象は [属性契約](../compile-time/attributes.md)を正本として確認してください。

属性やmanifestの情報が一致するだけでは、公開値の型や効果の検査が完了したとはみなしません。

処理系は、次の対象をそれぞれ照合します。`effects(decl)` は公開宣言の潜在効果集合、`allows_effects` はDSL公開時の許可集合です。

graphは `ExecutionGraph` を、callableはグラフへ登録した呼出し可能な処理を指します。

| 対象 | 検査する条件と違反時の扱い |
| --- | --- |
| 宣言の潜在効果 | `effects(decl) ⊆ allows_effects` を要求する。`allows_effects` の省略時は空集合とし、違反は `E1303` とする |
| 高危険タグの許可 | `allows_effects` に `io` / `ffi` などの高危険タグを含める場合、`@requires_capability` の併用を要求する |
| graph内のcallableの潜在効果 | `ExecutionGraph` のnode callableから得た集合と `@dsl_export(allows_effects: ...)` の集合の一致を検査する。不一致は `E1304` とする |
| graphのCapability要求 | `@dsl_export(requires_capabilities: [...])` とgraphの要求集合を照合する。不整合は `dsl.execution_graph.incompatible` とする |
| manifestとCLIポリシー | `reml.toml` の `dsl.<name>.expect_effects` と比較し、ポリシーとの差をJSON差分で報告する。例えば、CIで `io` を禁止する条件を扱う |

宣言では許可集合の一部だけを使うこともできます。型付きのグラフでは、node から得た効果集合を公開属性の許可集合と一致させます。

graphを返す関数の構築時の効果と、登録したcallableを実行する際の潜在効果も別です。

`requires_capabilities` の公開metadataを持つことと、具体的なID・Stage・grantに対する `@requires_capability` の検査は区別し、[属性が要求する効果契約](../control/effects.md#c-属性アトリビュートによる効果契約宣言)と[Stage と Capability の整合](../control/effects.md#e24-stage-と-capability-の整合)に従います。

属性の旧引数名 `capabilities=[...]` は受理しません。

公開型・宣言の効果・ノードの効果の検証

<a name="b84-capability-検証契約"></a>
<a name="capability-検証契約"></a>

### Capability と Stage の照合

sourceの要求属性は[capability identity](../control/effects.md#42-capability-identity)、公開レコードは[std.system §21.2](../../libraries/std/system/reference.md#212-capabilitydescriptor)、Stageの照合は[§22](../../libraries/std/system/reference.md#22-stdsystemruntime-stage-と-capability-検証)で確認できます。

Capability要求は `@dsl_export(requires_capabilities: [...])` とgraph nodeの潜在効果から組み立てます。

次は[std.systemの公開要求レコード](../../libraries/std/system/reference.md)の形を抜粋した宣言断片です。

各型は同章の定義を参照し、stage に自動的な Stable の既定値があるとは解釈しません。

```reml
type CapabilityRequirement = {
  id: CapabilityId,
  stage: StageRequirement,
  declared_effects: Set<EffectTag>,
  source_span: SourceSpan,
}
```

1. 構文・属性の構造検査後に `@cfg` を評価し、偽の枝を除去します。除去された枝の型・効果・Capability要求を、残ったgraphの要求へ混ぜません。
2. 残ったentry/nodeのIDと効果を解決し、Registryや宣言が持つstage条件を含む要求へまとめます。名前の綴りだけからstageやgrantを推測しません。
3. 潜在効果と宣言された公開契約を照合します。`@cfg(capability: "...")` の採否と、実際の権限要求・grant検査は別です。
4. CLI・backend・runtimeの境界を越えて契約を保持し、IDとstageを対応付けて実行を許可します。未知ID、不整合、grant不足を成功扱いにして回復しません。

sourceの `@requires_capability`、graph wire、公開レコードはそれぞれのversioned形を持ちます。

公開レコードのfieldと内部wireを同じ構造だと仮定せず、[属性契約](../compile-time/attributes.md)と[std.system](../../libraries/std/system/reference.md)の契約へ接続してください。

要求・登録・実行時の付与の接続範囲は[効果と Capability](../control/effects.md#42-capability-identity)に従います。

## manifest との照合と診断

manifest の期待値をソースから得た公開記述子と照合します。対象は公開名、カテゴリ、版、許可効果、要求 Capability、Stage です。CLI は効果の不一致を `manifest.dsl.effect_mismatch`、要求 Capability の不一致を `manifest.dsl.capability_mismatch` として JSON で報告します。宣言と静的グラフの効果には[公開時の効果の検査](#dsl_export_effects)を適用します。 [manifest の公開契約](../../libraries/std/encode/reference.md)

<a name="b82-埋め込み-dsl-の公開契約の例"></a>
<a name="埋め込み-dsl-の公開契約の例"></a>

<a name="公開メタデータの照合例"></a>

### 公開宣言の例

公開する型・属性・効果の条件は[DSL エントリーポイントの宣言](#dsl-entry-declaration)と[DSL エクスポートの効果境界](#dsl_export_effects)も参照してください。

埋め込み定義と公開entryは独立した通常値として宣言します。

以下は属性と公開関数の配置を示す宣言断片です。

`MarkdownDsl`と`markdown_parser`の提供定義は省略しており、実際の返値型は[DSL エントリーポイントの宣言](#b11-dsl-エントリーポイントの宣言)と[属性契約](../compile-time/attributes.md)の公開型契約を満たす必要があります。

```reml
@dsl_export(name: "docs_pipeline", requires_capabilities: ["core.parse", "core.lsp"])
pub fn docs_pipeline() -> MarkdownDsl = markdown_parser()
```

`embedded_dsl`は埋め込みと位置対応、`@dsl_export`は公開契約を担います。

属性を付けても、実行グラフへの暗黙の接続や、要求したCapabilityの付与は行いません。

## 埋め込みと拡張

<a name="b81-埋め込み-dsl-の最小契約の例"></a>
<a name="埋め込み-dsl-の最小契約の例"></a>

### 埋め込みの契約と位置変換

埋め込みの利用面は[std.parse §14.4](../../libraries/std/parse/reference.md#144-設計補足)、位置対応のwire形状は[embedding-map.schema.json](../../tools/lsp/schemas/embedding-map.schema.json)で確認できます。

埋め込み定義では、境界の目印、処理するparser/LSP、実行モード、引き継ぐ文脈を指定します。

次は各項目の役割を示す**構成の説明断片**です。

`Reml.Parser.main` と `Reml.Lsp.server` は提供側の定義を省略した名前です。

実際の型・所有権は[std.parse.embedded](../../libraries/std/parse/reference.md#14-stdparseembedded)の契約に従います。

```reml
use std.tools as Tools
use std.collections.list as List

let embedded = embedded_dsl(
  dsl_id: "reml",
  start: "```reml",
  end: "```",
  parser: Reml.Parser.main,
  lsp: Reml.Lsp.server,
  mode: EmbeddedMode.ParallelSafe,
  context: Tools.ContextBridge.inherit(List.singleton("scope"))
)
```

`dsl_id`は追跡用のDSL identity、`start` / `end`は埋め込み範囲を区切る目印です。

`parser` / `lsp`は各処理の提供値、`context`はscopeや型環境を引き継ぐ範囲を表します。

`EmbeddedMode.ParallelSafe` は埋め込み処理側のモードです。実行グラフの並列実行は実行計画側で指定します。

**親文書への位置変換。** LSPで診断や編集を親文書へ投影する場合は、共有wire `reml.embedding-map/1` を使います。

mapは文書URI、単調増加するgeneration、入れ子のsegment identityとparent/depth、親文書側のUTF-8 byte span、埋め込み側の長さ、双方向のtransform segmentを保持します。

LSP座標はUTF-16 code unit、transformの正本はUTF-8 byte境界です。

変換時には文字境界とsurrogate pair境界を検査します。

位置のroutingでは、その位置を含むsegmentのうち最も深いものを選びます。

同じ深さの候補が複数ある、generationが古い、rangeがsegmentをはみ出す、indent除去により対応先がないbyteを指す、といった場合は `embedding.map.ambiguous` / `embedding.map.stale_generation` / `embedding.map.escape` 等で拒否し、親文書側の診断・editを生成しません。

異なる位置単位を同じ数値のまま渡してはいけません（位置単位の横断照合はF11）。 実行台帳のF11

<a name="b61-拡張構文について-schema"></a>
<a name="拡張構文について-schema"></a>

### `schema` のための拡張構文

コア宣言の文法は[トップレベル](../grammar/grammar.md#1-トップレベル)も参照してください。

`schema ... { ... }` のような設定専用の宣言は、コア構文として提供しません。`schema`を通常の関数名などに使うこととは別です。

設定やschemaは、扱う対象に応じた通常のAPIで構築・検証します。

- [std.system.config](../../libraries/std/system/reference.md)は、設定値のmerge、互換プロファイル、実行時への適用を扱います。
- [std.encode.manifest / std.encode.schema](../../libraries/std/encode/reference.md)は、Reml manifestのモデル・読込・検証と、schemaモデル・builder・差分などを扱います。manifest APIを任意の型向けTOML codecへ一般化しません。

埋め込みDSLに必要な糖衣は、マクロやparse pluginなどの拡張機構が所有する契約として扱います。

拡張プラグインがコア文法そのものを変更する、という意味ではありません。

DSL固有の登録と診断の接続は[Parse Plugin](../../libraries/plugins/core-parse/reference.md)を参照してください。

<a name="b7-プラグイン関連構文"></a>

### プラグイン関連構文

パスの起点は[モジュールとインポート](../source/modules.md#b1-モジュールとインポート)、導入名と可視性は[可視性と `use` が導入するシンボル（名前制約）](../source/modules.md#b2-可視性と-use-が導入するシンボル名前制約)で確認してください。

プラグインを導入・有効化する専用の `package` 宣言や `use plugin <...>` 構文は設けません。

導入・検証はmanifest、registry metadata、CLI、Capability Registryの契約で扱い、公開moduleやAPIの参照には通常の `use` とパスを使います。

たとえば `use package(Extension).api` は、解決・lock済みの依存alias `Extension` が公開するmodule `api` を参照する文脈の表記です。

[モジュールとインポート](../source/modules.md#b1-モジュールとインポート)の `package(Alias)` はパスの起点であり、プラグインを宣言・installする構文ではありません。

通常のmodule名としての `plugin` も、専用の導入キーワードと混同しません。

CLIの `reml plugin install` / `verify` などの状態・導線は[パッケージ管理と CLI §3.10](../../tools/reml/reference/package-manager-cli.md#310-reml-plugin)、配布・署名・sandbox・有効化の共通契約は[Extension Plugin Runtime](../../libraries/plugins/extension-plugin-runtime.md)を参照してください。

`use` で名前を導入するだけでは、プラグインの登録や実行権限の付与は行いません。

[この分野の適合例と期待値](cases/README.md)から受理・拒否の条件や試験の実行方法を確認できます。
