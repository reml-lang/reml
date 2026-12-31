# ハードウェア情報と CPU カウンターの Capability

<a name="hardware-capability-プラグイン--cpu--platform-introspection"></a>

CPU の識別、機能フラグ、NUMA 情報、カウンター読取りを扱うドラフトである。署名済み `core.hardware` 成果物で呼べる操作は[CPU カウンターの提供と検証](#cpu-カウンターの提供と検証)を参照する。一般の経過時間の計測には `std.time` の単調時計を使う。 [単調時計と期間](../../std/time/reference.md#5-時刻期間型) [導入と実行の共通契約](../extension-plugin-runtime.md)

<a name="0-仕様メタデータ"></a>

## 対象とメタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | ドラフト（再検討中） |
| プラグインID | `core.hardware` |
| 効果タグ | `effect {hardware}`, `effect {unsafe}`, `effect {security}`, `effect {thread}`, `effect {audit}` |
| 依存モジュール | `std.platform`, `std.system`, `std.math`, `std.time`, [System Capability プラグイン](../system/reference.md) |
| 相互参照 | [std.platform](../../std/platform/reference.md), [std.system](../../std/system/reference.md), [std.math](../../std/math/reference.md), [std.time](../../std/time/reference.md) |

「ドラフト（再検討中）」は文書の状態を示す。各 API や target の実装状況は別に確認する。

`core.hardware` と登録 ID、個別操作と効果・権限・Stage、依存モジュールと import の対応は、実行台帳の F705で追跡する。

<a name="1-hardwarecapability-api"></a>

## `HardwareCapability` の操作

次の宣言は、本ドラフトが扱う7つの低レベル操作を示す。公開層との分担は [公式プラグイン仕様 概要](../official-plugins-overview.md)、公開された不透明な capability 型は [std.system §21.1](../../../runtime/reference/diagnostics-audit-capabilities.md#211-capabilityhandle)を参照する。

```reml
pub type HardwareCapability = {
  read_cpu_id: fn() -> CpuId,                                 // effect {hardware}
  cpu_features: fn() -> CpuFeatures,                          // effect {hardware}
  rdtsc: fn() -> Result<u64, HardwareError>,                // effect {hardware, time}
  rdtscp: fn() -> Result<(u64, u32), HardwareError>,     // effect {hardware, time}
  prefetch: fn<T>(Ptr<T>, PrefetchLocality) -> (),            // effect {hardware}
  numa_nodes: fn() -> List<NumaNode>,                         // effect {hardware}
  bind_numa: fn(NumaNode) -> Result<(), HardwareError>,       // effect {hardware, thread}
}
```

| 操作 | 役割・利用条件 |
| --- | --- |
| `rdtsc` / `rdtscp` | CPUのタイムスタンプカウンターを読み、TSCティックを返す。`rdtscp` は読み取りに付随する `TSC_AUX` の値も返す |
| `prefetch` | CPU キャッシュへのプリフェッチヒントを与える |
| NUMA 関連 | [std.platform §3.4](../../std/platform/reference.md#34-process) の `std.platform.system.process` と連携する |

戻り値の固定幅整数は、[型と推論 A.1.1](../../../spec/values/values-and-types.md#a11-数値型identityとlayout型)の正準名で表記する。幅と符号は従来の `u64` / `u32` と同じである。

通常の経過時間には `std.time.instant_now()` で取得した単調時計の時刻点と `Duration` を使う。TSCティックのナノ秒換算とCPUをまたぐ比較は、提供元がその条件を保証する場合に限る。`TSC_AUX` の値の意味と、命令の前後で保証する読み取り順序は提供元が公開する。 [単調時計](../../std/time/reference.md#5-時刻期間型) [採用仕様](decisions/rationale.md#n183-cpuカウンターの単位と精密タイマーの終了復元)

提供元は対応するCPU・OS・仮想環境を示す。CPUや仮想環境で命令を利用できない場合は `Unsupported`、利用できる環境で権限が不足する場合は `PermissionDenied` を返す。提供元ごとの確認は実行台帳で追跡する。 F707

F707では、`prefetch` の入力条件と `PrefetchLocality` の定義、NUMA 操作の対象・効果・失敗・所有権も扱う。

<a name="2-型定義"></a>

### CPU と NUMA の型

本節は、§1で参照する CPU 識別情報、機能フラグ、NUMA ノードの3型を示す。

```reml
pub type CpuId = {
  vendor: string,
  model: string,
  family: u32,
  stepping: u32,
}

pub type CpuFeatures = {
  sse: bool,
  sse2: bool,
  sse3: bool,
  sse4_1: bool,
  sse4_2: bool,
  avx: bool,
  avx2: bool,
  avx512: bool,
  aes: bool,
  sha: bool,
  neon: bool,
  custom: Set<string>,
}

pub type NumaNode = {
  id: u32,
  cpus: Set<u32>,
  memory_bytes: int,
}
```

`CpuFeatures.custom` は、ベンダ独自機能を列挙する。`sysfs` / `cpuid` から得た情報を保持する。

各フィールドの意味・値域、機能フラグの取得不能時、文字列・集合の表現と所有、NUMA ノードの有効範囲、および公開 capability 型・内部メタデータとの対応は、実行台帳の F708で追跡する。

## CPU カウンターの提供と検証

### 署名済みネイティブ提供元

`x86_64-unknown-linux-gnu` の `core.hardware` 成果物を `reml_runtime` の `official_native_plugin_export` 機能で作る。導入と起動で `reml.native.v1` の署名と成果物の同一性を照合し、起動元は `hardware` の付与を指定する。ランタイムは検証済みELFから版付きの `reml_hardware_counter_api_v1` を読み、関数表と各呼び出し先の所在を確認する。 [提供元マニフェスト](../../../runtime/plugins/core-hardware/reml.toml) [ネイティブABI](../extension-plugin-runtime.md#233-ネイティブの公開バイトabi)

Reml から直接呼ぶ公開 API はない。内部の呼び出しでは、プラグインIDを `core.hardware` とし、`rdtsc` または `rdtscp` を空の入力で呼び出す。`rdtsc` の応答は8バイトの符号なしTSCティック、`rdtscp` の応答は同じティックに4バイトの `TSC_AUX` を続けた12バイトである。各値はリトルエンディアンで表現する。仮想CPUを含めて命令が利用できない場合は `native_unsupported`、OSスレッドの読取り拒否は `native_capability_denied`、読取りポリシーの取得失敗は `native_call_failed` を返す。OSの拒否は監査に記録する。 [版付き関数表](../../../compiler/contracts/src/resource_plugin.rs)

<a name="tsc提供元の検証範囲"></a>

### TSC の読取り条件

GNU Linux x86-64の提供元は、CPUIDの命令ビットと呼び出しスレッドの `PR_GET_TSC` を検査する。`rdtsc`・`rdtscp` の前後に `LFENCE` を使い、`TSC_AUX` はOSが設定した符号なし32ビットの生値として返す。経過時間の計測やCPUをまたぐ時刻の比較には [単調時計](../../std/time/reference.md#5-時刻期間型) を用いる。読取りポリシーの取得に失敗した場合は `OperationFailed` を返す。 [LinuxのTSC読取りポリシー](https://www.kernel.org/pub/linux/docs/man-pages/book/man-pages-6.17.pdf#page=1384) N183の進捗

#### 確認した実行環境

検証では、QEMUのTCGで動作するUbuntu x86-64で両命令とスレッドの読取り拒否を確認した。RDTSCPを隠した仮想CPUでは、提供元がRDTSCPを対象外とし、RDTSCを引き続き利用できることを確認した。 Linux x86-64の検証記録

<a name="3-エラーと監査"></a>

## エラーと監査

`HardwareError` は `kind` と `message` を持つ。`HardwareErrorKind` は、次の4種類である。

```reml
pub type HardwareError = {
  kind: HardwareErrorKind,
  message: string,
}

pub enum HardwareErrorKind = Unsupported | PermissionDenied | InvalidNode | OperationFailed
```

必要な権限が付与されていない場合は `PermissionDenied` を返し、その事象を監査ログに記録する。

**拒否条件の確認事項:** 上の記述が対象とする操作、権限の不足・拒否との関係、各エラー種別への写像、操作と監査がともに失敗した場合の結果は、実行台帳の F709で追跡する。

監査の公開入力・送出結果・policy の共通契約は [std.system §8](../../../runtime/reference/diagnostics-audit-capabilities.md#8-stdsystemaudit-auditerror-と-auditpolicy)を参照する。

<a name="4-使用例ドラフト"></a>

## 利用例の設計案

本節は、使用例を作る際の方針と、追加を予定する例を示す。

| 用途 | 内容・例の状態 |
| --- | --- |
| SIMD 最適化の利用方針 | `cpu_features()` を参照し、runtime capability token `"simd"` と整合させる |
| NUMA アフィニティの例（追加予定） | `bind_numa` を [std.platform.system.process](../../std/platform/reference.md#34-process) と組み合わせ、スレッドをノードに固定する例を追加する予定である |

`"simd"` token と機能フラグの対応、NUMA 固定の対象・期間・復元、利用条件・失敗・監査を含む例の具体化は、実行台帳の F710で追跡する。

<a name="05-改訂案標準ライブラリとの境界"></a>

## 標準ライブラリへの追加案

標準ライブラリとの境界について、本章では次の改訂案を扱う。

| 方針・案 | 対象と条件 |
| --- | --- |
| プラグイン維持 | 特権・依存度の高い API は Capability 側に残す |
| 読み取り専用 API の切り出し | 標準ライブラリへ昇格する場合は、特権不要な情報取得に限定する |

公開層の境界は [std.platform §2.2](../../std/platform/reference.md#22-依存方向と公開範囲)を参照する。

維持する操作と切り出す候補の範囲、公開型・効果・所有・失敗と OS ごとの提供経路、採用か保留の判断は、実行台帳の F706で追跡する。

<a name="5-今後の拡張"></a>

## 今後の拡張案

今後検討する拡張候補を示す。

| 候補 | 内容 |
| --- | --- |
| GPU・FPGA | 情報の取得 API |
| 温度・電力 | テレメトリ |
| ハードウェア乱数 | `RDSEED` / `RDRAND` のラッパ |

各候補の採用か保留、公開型・操作・効果・所有権・失敗と CPU・OS ごとの提供条件は、実行台帳の F711で追跡する。

配布と審査の経路は、[レジストリと配布](../../../tools/reml/reference/registry-distribution.md#プラグインの配布)を参照する。
