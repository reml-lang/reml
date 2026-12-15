# Standard Library Overview

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 正準名 | `std.*` / `internal.*` |
| 契約参照モジュール | [Standard Library Selection & Layering](stdlib-selection-and-layering.md) |

**仕様を読むための参照**

各モジュール章の「契約参照モジュール」は、仕様を読むための参照先を示す。参照先には、型の意味を定義するモジュール、診断への変換先、adapter、運用上の連携先が含まれる。このため、モジュール章同士の相互参照を許可する。

**実装の依存方向**

この参照関係は、実装の import / link 依存を表さない。

実装の依存方向は `主系列・制度高度・境界 -> internal` を基本とし、公開 family 間の循環 import を禁止する。

共有型が必要な場合は、その意味を定義する低位のモジュール、または `internal.*` の橋渡し層に置く。表示・監査など上位の機能との連携は adapter を介して行う。

## 概要

標準ライブラリの機能と、契約を定める文書を案内する。個別 API の署名、入力条件、失敗、効果、所有権は各モジュール章で確認する。名前から探す場合は[API の索引](../../docs/reference/stdlib-api/README.md)、文字・パーサー・DSL・ポインタと処理系の接続を調べる場合は[言語機能から参照する API と実行契約](language-api-context.md)を参照する。

依存として導入する API は[ランタイムプロファイル](../../docs/reference/execution/README.ja.md#ランタイムプロファイル)と[公式パッケージの一覧](../plugins/official-plugins-overview.md#独立配布の公式パッケージ)から探せる。この概要のモジュール一覧にも、標準の型や互換 API と併せて参照する契約がある。

## 1. 標準ライブラリの読み方

| 目的 | 読む順序 |
| --- | --- |
| 値を作り、失敗を扱う | [失敗値と伝播](errors/reference.md)、[コレクションと遅延列](collections/reference.md)。演算と時刻は[数値計算](math/reference.md)、[時刻・期間](time/reference.md)を参照する。 |
| 文字列や入力を解析する | [文字列と Unicode](text/reference.md)で位置の単位を確認し、[パーサー](parse/reference.md)で入力、成功値、失敗と消費を確認する。 |
| ファイルや通信を扱う | [パス](path/reference.md)で構築・検証の条件を確認し、[入出力](io/reference.md)や[ネットワーク](net/reference.md)の資源の寿命・終了条件へ進む。 |
| 実行を構成し、状態を記録する | [システム](system/reference.md)で設定、型付き CLI、診断、監査、実行時権限を探す。設定の外部表現は[エンコード](encode/reference.md)、利用者向け構造化ログは[観測](observability/reference.md)を参照する。 |
| 非同期処理や開発支援を使う | [並行処理](concurrency/reference.md)でタスクの寿命と同期を、[テスト](testing/reference.md)で検査・フィクスチャを、[開発ツール](tools/reference.md)で構文処理と LSP を確認する。 |
| C ABI や OS 固有機能を使う | [外部言語連携](interop/reference.md)で型・ABI・所有権を、[OS API](platform/reference.md)で対象環境・権限・監査を確認する。 |

この案内は利用目的の順で並べている。[モジュール一覧](#2-章ガイド)は公開範囲や実装責務に基づく系列で分類する。配置を決める場合は[層ごとの収容基準](#3-層ごとの収容基準)と[選定・層構造の設計方針](stdlib-selection-and-layering.md)を参照する。

## 2. 章ガイド

**主系列入口**

- [`std.errors`](errors/reference.md): `option` / `result` / `guard` / `convert` を含む失敗制御の入口。
- [`std.collections`](collections/reference.md): `std.collections.iter` を含む collections 入口。
- [`std.text`](text/reference.md): `std.text` と `std.text.unicode` を統合した入口。
- [`std.math`](math/reference.md): `std.math` overview と `std.math.stats` への入口。
- [`std.time`](time/reference.md): `std.time` overview と `format` / `zone` への入口。
- [`std.parse`](parse/reference.md): `std.parse` 基礎面と `std.parse.*` / `std.tools.*` 境界の入口。
- [`std.io`](io/reference.md): `std.io` overview と `print` / `buffered` / `watcher` を含む導線。
- [`std.path`](path/reference.md): `std.path` overview と `sandbox` / `native` への入口。
- [`std.net`](net/reference.md): `std.net` overview と `http` / `socket` への入口。

**制度・高度系列入口**

- [`std.system`](system/reference.md): `std.system.diagnostics`、`std.system.audit`、`std.system.config`、`std.system.runtime`、`std.system.inspect`、`std.system.cli` の正本章。
- [`std.concurrency`](concurrency/reference.md): `std.concurrency` の正本章。
- [`std.encode`](encode/reference.md): `std.encode.manifest` と `std.encode.schema` の正本章。
- [`std.db`](db/reference.md): 移行用の `std.db.migration` と、DB 接続・クエリを提供する [`official.db`](db/reference.md#13-reml-official-db-package-基盤) の契約。
- [`std.tools`](tools/reference.md): `std.tools.syntax`、`std.tools.test`、`std.tools.lsp` の正本章。
- [`std.observability`](observability/reference.md): structured loggingの正本章。
- [`std.crypto` / `std.identity` / `std.random`](crypto-identity/reference.md) — ダイジェスト、UUID、決定的疑似乱数、OS のエントロピーを使う乱数。
- [`std.testing`](testing/reference.md): assertion、matcher、fixture と決定的なテスト環境の正本章。

**境界系列入口**

- [`std.interop`](interop/reference.md): ABI / FFI / raw 境界を統合した正本章。
- [`std.platform`](platform/reference.md): OS 固有 API 境界を統合した正本章。

**内部系列入口**

- [`internal`](internal.md): 公開 stdlib の延長ではなく internal 系列として読む統合章。

## 3. 層ごとの収容基準

| 層 | 収容する機能・契約 | 選定原則 |
| --- | --- | --- |
| 主系列 | 利用者が最初に触れる高水準・安全・移植的 API | [標準ライブラリの選定・階層化 §4.1](stdlib-selection-and-layering.md#41-主系列に置くべきもの) |
| 制度・高度系列 | diagnostics、runtime、audit、concurrency、tooling、encoding、database のような制度 API や高度 API | [標準ライブラリの選定・階層化 §4.2](stdlib-selection-and-layering.md#42-制度高度系列に置くべきもの) |
| 境界系列 | ABI / FFI / raw / unsafe / OS 固有契約のように、明示的 opt-in が必要な境界 | [標準ライブラリの選定・階層化 §4.3](stdlib-selection-and-layering.md#43-境界系列に置かなければならないもの) |
| 内部系列 | 公開面を支える実装層。正準公開 API としては扱わない | [標準ライブラリの選定・階層化 §4.4](stdlib-selection-and-layering.md#44-内部系列に置くべきもの) |

## 4. 選定原則

API の採否と配置を検討する際は、[設計時の判断手順](stdlib-selection-and-layering.md#10-設計時の判断手順)と[層ごとの選定原則](stdlib-selection-and-layering.md#4-層ごとの選定原則)を参照する。

## 5. 命名原則

公開名と定義元の名前の選び方は[命名原則](stdlib-selection-and-layering.md#6-命名原則)、旧名の受理・段階的廃止は[互換名の共通規約](stdlib-selection-and-layering.md#94-互換aliasの共通lifecycle)を参照する。旧 `Backend.*` に属していた実装契約は[内部実装の契約](internal.md)にある。

## 6. 再エクスポート原則

公開入口から再公開できる範囲は[再エクスポート原則](stdlib-selection-and-layering.md#7-再エクスポート原則)、内部の型や実装の利用条件は[境界 API と内部 API の扱い](stdlib-selection-and-layering.md#8-境界-api-と内部-api-の扱い)を参照する。個別 API の契約は[正準モジュール](#2-章ガイド)で確認する。

### 6.1 代表例

移行元の名前と正準名の対応を、次の例で示す。旧名や互換 alias の扱いは[§7.4](#74-compat-alias-と-runtime-export)も読み合わせる。

| 移行元の名前 | 移行先の正準名 |
| --- | --- |
| `Core.Ffi` | `std.interop.c` |
| `Core.Unsafe` | `std.interop.c.raw` |
| `Core.System.Process` | `std.platform.system.process` |
| `Core.System.Signal` | `std.platform.system.signal` |
| `Core.System.Env` | `std.platform.system.env` |
| `Platform.System.*` | `std.platform.system.*` |
| `Interop.C.DynamicLibrary` | `std.interop.c.dylib` |

## 7. 移行方針

移行の原則は[§7.1](#71-移行原則)、再編の記録は[§7.2](#72-現在の-rewrite-段階)、旧章の扱いは[§7.3](#73-旧章の扱い)、互換 alias と runtime export は[§7.4](#74-compat-alias-と-runtime-export)を参照する。

### 7.1 移行原則

- 新しい正準章を先に作成し、責務の中心を `std.*` 名へ移す。
- 旧章名は直ちに削除せず、移行注記または互換 alias として一定期間残す。
- 旧章との比較材料は git 履歴と再編計画メモで追跡する。
- 新規参照は常に `std.*` 正準章を優先する。

<a name="72-現在の-rewrite-段階"></a>

### 7.2 標準ライブラリ再編の記録

以下は、2026-04-02 時点の Chapter 2 再編の記録である。

1. `std.interop`、`std.platform`、`internal` は統合章として再配置済み
2. `Diagnostics / Audit` / `Runtime`、`Concurrency`、`Collections`、`Text`、`Parse`、`Config / Manifest`、`Schema / Migration`、`embedded parse / tools` は、それぞれ `std.*` の正本章へ吸収済み
3. 当時の入口文書は `2-0-stdlib-overview.md` と `README.md` を中心に再同期済み

この時点では、再編後の `std.*` の地図と統合章を整備することを主眼としていた。

その後の標準ライブラリ API 統合は P80 まで完了している。

最終状態と再開条件は[P80 最終 handoff](maintenance.md)、経緯は[実装追従の handoff](maintenance.md)を参照する。

過去の記録にある次段の作業を、現在の未完了作業として再開しない。

### 7.3 旧章の扱い

- 旧 `Core.*` / `Core.Advanced.*` / `Interop.*` / `Platform.*` は、移行元章名としてのみ扱う。
- 旧 overview 章や bridge 章は順次統合済みであり、今後は本文責務・見出し・相互参照とも `std.*` 正準名を優先する。
- 物理ファイル配置よりも、統合後の責務境界と正本章を優先して読む。
- 旧地図や比較用テキストは移行計画メモと git 履歴で追跡できるようにする。

### 7.4 compat alias と runtime export

- compat alias は「既存利用者の移行導線」であり、「新しい責務の置き場」ではない。
- alias を残す場合も、利用者向けの契約には正準名を示し、移行注記から旧名との対応を確認できるようにする。
- repo 内依存が解消され、representative pipeline と alias test が揃っていても、repo 外互換方針が未確定なら alias を直ちに削除しない。
- runtime export 上の historical alias は、[implementation follow-up 計画](maintenance.md)で定めた運用 gate に従って段階的に再評価する。

<a name="21-主系列の読み方"></a>

### 旧主系列の概要文書

旧 `Core Overview` の案内は本章の[モジュール一覧](#2-章ガイド)に統合された。

<a name="22-制度高度系列の読み方"></a>

### 旧制度・高度系列の再配置

`Core.Advanced.*` の責務は、`std.errors.*`、`std.system.*`、`std.concurrency.*`、`std.parse.*`、`std.tools.*`、`std.encode.*`、`std.db.*` へ再配置された。

再編初期に bridge として扱っていた責務のうち、diagnostics、audit、runtime / inspect、concurrency、config / manifest、schema / migration、embedded parse / tools は、現状では再配置先が概ね固定している。

<a name="23-現時点の主要再配置マップ"></a>

### 旧名前空間の移行先

次の表は、旧名でまとめられていた責務と再配置先の対応を示す。旧名の互換性は[§7「移行方針」](#7-移行方針)で確認する。

| 移行元（旧名） | 再配置先 |
| --- | --- |
| `Core.Collections.*` | `std.collections.*` |
| `Core.Advanced.Diagnostics` | `std.errors.diagnostic` + `std.system.diagnostics` |
| `Core.Advanced.Audit` | `std.system.audit` |
| `Core.Advanced.Config` | `std.system.config.*` + `std.encode.manifest.*` |
| `Core.Advanced.Data` | `std.encode.schema.*` + `std.db.migration.*` |
| `Core.Advanced.Runtime` | `std.system.runtime` + `std.system.inspect` |
| `Core.Advanced.Async` | `std.concurrency.*` |
| `Core.Advanced.Text.*` | `std.text.*` |
| `Core.Advanced.Parse.*` | `std.parse.*` |
| `Core.Advanced.Cli` | `std.system.cli` + `std.io.print` + `std.system.diagnostics` |
| `Core.Advanced.Dsl` | `std.parse.embedded` + `std.tools.syntax` + `std.tools.test` + `std.tools.lsp` |

## 8. 相互参照

- [標準ライブラリの選定・層構造](stdlib-selection-and-layering.md)
- 標準ライブラリ仕様再編の実行計画
