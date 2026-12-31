# `reml.toml` の読み込みと検証

`reml` と言語サーバーが `reml.toml` を読み、ソースの宣言と照合するときの条件をまとめる。

ここに書く型と関数は処理系の内部のもので、Reml のプログラムからは呼べない。公開 API としての `std.encode.manifest` と `std.encode.schema` は2026年12月に外した。プログラムで TOML を読むには [`std.encode.toml`](../../../libraries/std/encode/reference.md#toml-と変換する) を使う。

節の番号は、移す前の文書のものを保つ。

## 2. `std.encode.manifest` 側の基本構造

`reml.toml` 相当の外部表現は、現在は `std.encode.manifest` 名前空間で扱う。言語仕様、DSL metadata、依存関係、ビルド構成を一元管理する manifest モデルは、本章の encode 側責務である。

```reml
type Manifest
type ValidatedConfigManifest

type DslEntry = {
  entry: Path,
  exports: List<DslExportRef>,
  kind: DslCategory,
  expect_effects: Set<EffectTag>,
  allow_prerelease: bool,
  capabilities: List<CapabilityId>,
  summary: Option<string>,
}

pub type DslCategory = string

pub type DslExportRef = {
  name: string,
  signature: Option<DslExportSignature<Json>>,
}
```

| 型 | 役割と公開契約 |
| --- | --- |
| `Manifest` | 読込・更新操作が生成する opaque immutable snapshot |
| `ValidatedConfigManifest` | 構造検証に成功した不変のスナップショット。`prepare_manifest` で作成する |
| `DslEntry` | `@dsl_export` と manifest を接続する中核構造。`std.encode.manifest.dsl` の正本として扱う |
| `DslCategory` | 文字列別名。`language`、`analyzer`、`config`、`runtime_bridge`、`plugin` を正準値とする |
| `DslExportRef` | 利用者が構築できる readonly record。`name` と任意の型付き DSL 署名を保持する |

`DslCategory` は manifest の前方互換性のために拡張値も保持する。未知の値を別のカテゴリへ縮退させない。`capabilities` は、registry 側で検証済みの要求集合を投影した値として扱う。

内部 provider は project / dependencies / dsl / build / registry と runtime metadata を保持する。この Rust/TOML layout は、公開 record ABI ではない。

**実装注記:** 初期の path-backed bridge は narrow adapter であり、path 文字列そのものを `Manifest` の公開表現とはしない。typed immutable snapshot への更新と初期 bridge の違いは、§3の履歴・実装注記を参照する。

実行時 source の優先順位解決は `std.system.config.resolve` 側へ委譲する。manifest の外部表現を読む処理と、実行時の有効値を決める処理を分けて読む。

## 3. `std.encode.manifest` 側の主要 API

次の宣言と表の公開入口は、同じ API を指す。処理の責務を表す区分と、呼び出す API の名前を読み分ける。

```reml
fn load_manifest(path: Path) -> Result<Manifest, Diagnostic>             // `effect {io, config}`
fn validate_manifest(manifest: Manifest) -> Result<(), Diagnostic>      // `@pure`
fn prepare_manifest(manifest: Manifest) -> Result<ValidatedConfigManifest, Diagnostic> // `@pure`
fn as_manifest(validated: ValidatedConfigManifest) -> Manifest            // `@pure`
fn declared_effects(manifest: Manifest, dsl: string) -> Result<Set<EffectTag>, Diagnostic> // `@pure`
fn update_dsl_signature(manifest: Manifest, dsl: string, signature: DslExportSignature<Json>) -> Manifest // `@pure`
fn iter_dsl(manifest: Manifest) -> Iter<(string, DslEntry)>                // `@pure`
```

| 公開入口 | 責務上の区分 | 処理する内容 |
| --- | --- | --- |
| `std.encode.manifest.load_manifest` | `std.encode.manifest.load` | TOML を読み込み、読み込み元のパスを保持する |
| `std.encode.manifest.validate_manifest` | `std.encode.manifest.validate` | 必須フィールド、SemVer、依存バージョン範囲と宣言の形式を検査する |
| `std.encode.manifest.prepare_manifest` | `std.encode.manifest.validate` | 同じ検証を実行し、成功時に検証済みの値を生成する |
| `std.encode.manifest.as_manifest` | `std.encode.manifest.validate` | 検証済みの値を `Manifest` として読み取れるようにする |
| `std.encode.manifest.declared_effects` | `std.encode.manifest.dsl` | manifest 上の DSL metadata にある効果の要求集合を取得する |
| `std.encode.manifest.update_dsl_signature` | `std.encode.manifest.dsl` | manifest 上の DSL 署名 metadata を更新する |
| `std.encode.manifest.iter_dsl` | DSL エントリの走査 | `(string, DslEntry)` を返す iterator。§2のモデルと合わせて読む |

読み込み後の `Manifest` は必須項目の不足や不正なバージョンを含みうる。構造検証はマニフェストのスナップショットだけを使う。参照先ファイルの確認、ソースの公開宣言との照合、その実行で得られた権限の確認は、CLIが後続の段階で行う。パッケージ管理側の `ValidatedManifest` も固有の検証を通過した不変値として扱う。 [CLIでの検証順](../../../tools/reml/reference/package-manager-cli.md#21-ロードシーケンス) [パッケージ管理の検証済み型](../../../runtime/profiles/package/reference.md#マニフェストから依存を解決する)

`reml new` が書き出す `lite` と `minimal` は、`project.stage` のテンプレート識別子として受理する。効果と権限の成熟度には `experimental`、`beta`、`stable` を使う。

**履歴（2026-09-11）:** bridge は、`load_manifest` の成功 payload を generic ARC で所有する typed immutable `Manifest` snapshot へ変更した。`declared_effects` と `iter_dsl` は snapshot と DSL 名を boxed `reml_value` として借用して使い、query 中に filesystem を再読込しない。`declared_effects` は owned `Set<EffectTag>` または型付き `Diagnostic` を返し、`iter_dsl` は安定した DSL 名順で完全な `(Str, DslEntry)` を構築する。当時は、この2つの query だけを canonical direct-native provider へ昇格し、load / validate / update の v3 execution route は後続判断まで unsupported としていた。

### 3.1 `declared_effects` の canonical tag ガイドライン

`declared_effects` に記述する値は、公開面で安定している canonical `EffectTag` に限る。代表例は `runtime.async`, `runtime`, `audit`, `diagnostic`, `ffi`, `syscall.libc`, `abi.gnu`, `abi.gnu.versioned` である。

| 確認すること | 規則 |
| --- | --- |
| タグの名前 | capability descriptor が公開する canonical tag を使う。capability alias に由来する表記ゆれ（`io.async`, `core.async.*` など）は避ける |
| 申告する集合 | capability descriptor の primary / auxiliary effect scope を過少申告してはならない。差分検証はこの集合を基準にする |
| 依存グラフ制約 | `depends_on(...)` は `declared_effects` に書かず、診断や監査 metadata で表現する |

`unicode.casefold.simple` / `unicode.casefold.full` のような exact capability を直接扱う場合も、`declared_effects` では `unicode.casefold`, `unicode.casefold.single_scalar`, `unicode.casefold.multi_scalar` のような canonical tag 群を優先する。内部 helper tag には依存しない。

## 4. manifest / schema version 互換

`project.version` と `Schema.version` の整合確認は、manifest 側の形式契約と schema 側の外部表現契約を接続する規約として扱う。

`Schema.version = None` の場合に限り、この version 整合チェックをスキップする。schema に version がある場合は、次の両方を満たさなければならない。

1. manifest と schema の `major` が一致する。
2. SemVerの優先順位で `project.version >= schema.version` である。3つの数値成分を持つ `SchemaVersion` は正式版として扱う。マニフェストのプレリリース識別子は順序に含め、ビルドメタデータは順序に影響しない。

マニフェストが `1.2.3-rc.1` のとき、スキーマ `1.2.2` は両条件を満たし、`1.2.3` は第2条件で拒否される。マニフェスト `1.2.3+release.2` とスキーマ `1.2.3` は同じ優先順位を持つ。メジャー成分が異なる場合は第1条件で拒否する。

| コード | 条件 | メタデータ |
| --- | --- | --- |
| `config.project.version_invalid` | `project.version` を SemVer として解析できない | `manifest_version`, `schema_name`, `version_mismatch = "parse_error"` |
| `config.schema.version_incompatible` | major 不一致または Schema 側が新しい | `manifest_version`, `schema_version`, `schema_name`, `version_mismatch ∈ {"major","schema_ahead"}` |

共通判定は `std.encode.manifest.validate` と `std.encode.schema.model` の接続規約である。上の診断 metadata と、監査ログのキーを読み分ける。監査ログでは `config.schema_name`, `config.schema_version`, `config.version_reason` を KPI として扱う。

## 5. DSL・manifest 連携

DSL 属性と manifest の記述は、次の条件で照合する。

| 確認する対象 | 契約 |
| --- | --- |
| カテゴリの照合 | `dsl.<name>.kind` を明記した場合に、ソースの `@dsl_export(category: ...)` と照合する |
| 効果の照合 | `dsl.<name>.expect_effects` を明記した場合に、ソースの `@dsl_export(allows_effects: ...)` と照合する |
| 効果の不一致 | `manifest.dsl.effect_mismatch` を返し、マニフェストの項目とソース側の宣言位置を示す。明示した空の `expect_effects` は効果がないことを要求する |
| Stage 昇格・prerelease 許可 | capability 要件と一緒に検証する |

カテゴリと効果の照合条件は省略できる。公開メタデータには、型と効果の検査を通ったソースの宣言値を使う。

CLIとLSPは同じ公開契約の照合を行う。不一致の診断では、`manifest_dsl` を段階とし、DSL名と公開入口名、マニフェストが要求する値、ソースが宣言した値を保持する。LSPは対応するソース宣言を指し、関連情報から `reml.toml` の項目に移動できる。ソースを開くか更新したときにマニフェストを読み込み、実行環境の権限・Stage・資源上限が未確認であることを示す。実行CLIの監査では同じ診断を `execution.dsl.diagnostic` に記録する。

本節は manifest 側の整合を扱う。実行時の source merge や profile 解決は `std.system.config` を参照する。manifest 上の宣言の一致と、実行時の設定解決を読み分ける。

### DSL の公開情報と成果物

compiler内部の正準wireは`reml.dsl-export/1`の`DslExportDescriptor`であり、`schema_version`、`declaration_kind`、`public`、`version`はdescriptor projectionが管理する。

これらをsource recordの必須fieldへ混入しない。

source attribute、manifestの`dsl.*.exports[*].signature`、MIRの`dsl_exports[]`、CLIの`summary.stats.dsl_exports`、LSPのexperimental discovery capabilityは、この共通descriptorのschema identityへ接続する。

すべての表現が同じfield配置を持つという意味ではない。

マニフェストを指定して出力するMIRでは、コンパイルするソースのうち、各DSLの `entry` と `exports` が指す公開入口を `dsl_exports[]` に記録する。`type` には型検査で確定した型を出力する。パーサーを返す関数なら `() -> Parser<int>` のように引数と戻り値の型を出力し、実行グラフを返す関数は `declaration_kind` を `execution_graph` とする。CLIの診断要約では、ソースの公開候補を `summary.stats.dsl_exports` から確認できる。

effects/capabilitiesは辞書順かつ重複なしに正規化する。

**manifest付きcheckの拒否。** 公開性とdescriptorの比較で使う診断を、次に分ける。

| 不一致 | 診断 |
| --- | --- |
| exportがない、属性がない、非公開 | `config.dsl.export_missing`、`config.dsl.export_missing_attribute`、`config.dsl.export_not_public` |
| category | `config.dsl.export.category_mismatch` |
| version | `manifest.dsl.version_mismatch` |
| 許可効果、要求Capability | `manifest.dsl.effect_mismatch`、`manifest.dsl.capability_mismatch` |
| Stage境界 | `manifest.dsl.stage_mismatch` |

これらの不一致は拒否し、成功した実行用artifactとして扱わない。

旧説明の`E1301` / `E1302`は将来導入候補であり、上表の現行の比較診断を置き換える案内にしない。

潜在効果と`allows_effects`の包含・graph境界は[DSL エクスポートの効果境界](../../../spec/boundaries/dsl.md#dsl_export_effects)で定める。

metadata比較による`manifest.dsl.effect_mismatch`と、実際の効果の違反を同じ検査とみなさない。

**実装との照合。** 現行frontendには、Parser/ExecutionGraphという型条件を満たさないIntの関数・constもdescriptorを生成して受理するF22が残る。

潜在効果と許可集合・診断の対応はF79、旧capabilities引数の扱いは[効果と Capability](../../../spec/control/effects.md)と[属性契約](../../../spec/compile-time/attributes.md)の説明差も含めて照合中である。

metadata一致だけでこれらの残件を解決済みにしない。
