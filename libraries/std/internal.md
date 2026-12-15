# `internal`

> 正準名: `internal`, `internal.runtime`, `internal.parse`, `internal.io`, `internal.text`, `internal.async`, `internal.interop`, `internal.resource`
>
> 目的: internal 系列を一冊へ統合し、公開 `std.*` 章を支える実装責務、ABI、bridge、resource 正規化の境界を内部正本として定義する。

まず[§1の概要](#1-概要)で公開仕様と内部実装の役割を確認し、[§2の読み方](#2-本章の読み方)から担当する内部系列へ進む。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式内部仕様 |
| 正準名 | `internal`, `internal.runtime`, `internal.parse`, `internal.io`, `internal.text`, `internal.async`, `internal.interop`, `internal.resource` |
| 契約参照モジュール | 標準ライブラリの全公開ファサード |

「正式内部仕様」は、本章が定める内部責務と境界の成熟度を示す。各実装・engine・target での対応や検証の完了は、個別の実装・検証記録で確認する。「契約参照モジュール」は、仕様を読み合わせる参照先であり、実装の import / link 依存の一覧ではない（[標準ライブラリの概要 §0](stdlib-overview.md#0-仕様メタデータ)）。

## 1. 概要

`internal` は、公開 `std.*` 章と境界系列を支える、差し替え可能な実装層である。実行エンジン、橋渡し、スケジューラ、ネイティブの公開シンボル、内部アダプタを収容する。

本章は標準ライブラリ仕様の補助章であり、internal 系列の内部正本である。公開 stdlib の延長として扱わず、原則としてエンドユーザー向け API とはみなさない。公開章との関係は、後述する[読み分けの原則](#読み分けの原則)に従う。

## 2. 本章の読み方

内部の実装責務を調べる際は、次の表から担当する節へ進む。ここに示すのは内部系列の責務であり、利用者向けの公開 API の一覧ではない。

| 内部系列 | 扱う実装責務 | 参照先 |
| --- | --- | --- |
| `internal.runtime` | capability registry、bridge 実体、platform adapter | [§3](#3-internalruntime) |
| `internal.parse` | parse engine、memo table、streaming 実体 | [§4](#4-internalparse) |
| `internal.io` | buffer、watcher、sandbox adapter | [§5](#5-internalio) |
| `internal.text` | text / unicode / regex 実装 | [§6](#6-internaltext) |
| `internal.async` | scheduler、executor、stream orchestration | [§7](#7-internalasync) |
| `internal.interop` | FFI bridge、native export、ABI adapter | [§8](#8-internalinterop) |
| `internal.resource` | resource limit 正規化、RunConfig / execution graph / Sandbox 間共有表現 | [§9](#9-internalresource) |

native 構文と内部実装の分担を確認する場合は[§8.3〜§8.4](#83-native-escape-hatch-実装境界)、資源制限の正規化から共有先への受け渡しを調べる場合は[§9.3〜§9.4](#93-正規化-api)へ進む。

<a name="方針"></a>

## 公開契約と内部実装の分担

`internal` は、公開 API の実体を整理するための層である。利用者に見せる必要がある契約は公開 facade に残し、本章は実装責務の整理と参照境界だけを扱う。

公開契約は、[`std.system.*`](system/reference.md)、[`std.parse.*`](parse/reference.md)、[`std.io.*`](io/reference.md)、[`std.text.*`](text/reference.md)、[`std.concurrency.*`](concurrency/reference.md)、[`std.interop.*`](interop/reference.md)、[`std.platform.*`](platform/reference.md) の各公開章に残す。

`internal -> std.*` の責務逆流を避け、公開層と実装層の境界を保つ。内部系列の位置付けは、[標準ライブラリの選定・階層化 §3.4](stdlib-selection-and-layering.md#34-内部系列)も参照する。

### 読み分けの原則

本章の各節は、公開章を支える実装責務の置き場として読む。公開仕様の代替にはしない。利用者向けの意味論、エラー語彙、効果契約の正本は、常に対応する `std.*` の公開章である。

内部実装の差分を説明する場合も、外部から観測される意味論は公開章と一致しなければならない。

## 3. `internal.runtime`

`internal.runtime` は capability registry、bridge 実体、platform adapter を支える内部実装層である。

公開側の capability / Stage 契約は [`std.system.runtime`](system/reference.md)、OS 固有契約との境界は [`std.platform`](platform/reference.md)を読み合わせる。本節では、それらを支える内部の保持・検証表現・接続を扱う。

### 3.1 実装責務

管理する対象と内部層の責務を、次のように分ける。

| 対象 | 内部層の責務 |
| --- | --- |
| capability registry | 実体を管理する |
| stage / capability 検証 | 検証の内部表現を扱う |
| iterator 関連メタデータ | 保持と bridge 連携を担う |
| runtime bridge / platform adapter | 両者を接続する |

### 3.2 `Iter.fold` の runtime ABI

`Iter.fold` の公開署名と意味論は [std.collections §5の終端操作](collections/reference.md#5-終端操作)に置く。本節は、backend / runtime 実装が守る ABI 契約だけを扱う。

以下は、内部 ABI の4引数を示す模式表記である。利用者が指定する関数引数とは区別する。型変数 `S` は蓄積値の型、`T` は入力要素の型を表す。

```text
fold(iter_ptr, init_raw, acc_tag, closure)
```

| 引数 | 意味 |
| --- | --- |
| `iter_ptr` | iterator 実体への backend 管理ポインタ |
| `init_raw` | 初期畳み込み値の raw 表現 |
| `acc_tag` | 蓄積値の型タグ。`init` の型から算出する |
| `closure` | `(S, T) -> S` の畳み込み関数を backend の呼出し規約へ変換したハンドル |

型タグと値表現、runtime bridge の所有権・寿命の責務は、続く[§3.3](#33-型タグと値表現)を参照する。

### 3.3 型タグと値表現

ここでは、[§3.2](#32-iterfold-の-runtime-abi)で渡す値の内部表現と、型タグの選択を分けて示す。box / unbox は、値を箱に格納した表現と元の値との間の変換を指す。

| 型 | 内部表現と責務 |
| --- | --- |
| `Bool`, `Int`, `Float`, `Char` | box / unbox 可能な即値として扱ってよい |
| それ以外の型 | ポインタ値として扱う。所有権と寿命管理は runtime bridge 側で担保する |

`acc_tag` は蓄積値の型 `S` に対して決定する。入力要素の型 `T` と蓄積値の型が異なる `S != T` の畳み込みも許容するためである。

### 3.4 iterator metadata との接続

`effect.stage.iterator.*` の内部保持と `IteratorDictInfo` の受け渡しは、この層で実体化する。保持する情報と伝播の公開契約は [std.system §23](system/reference.md#23-stdsystemruntime-iterator-stage-監査と辞書メタデータ)、診断・監査への出力契約は[同§23.1](system/reference.md#231-診断監査への出力)を参照する。

diagnostics や audit へ出す前の backend 内部表現は、ここで管理してよい。外部へ出力する際は利用者向け語彙へ正規化し、正規化前の内部表現を外部へ露出してはならない。

### 3.5 collections 境界整形

内部の返却型が公開の返却型と異なる場合は、次の境界で整形する。公開側の型と操作は [`std.collections`](collections/reference.md)、コンテナと `IntoIter` の関係は[同§11](collections/reference.md#11-コンテナ系列-overview)で読み合わせる。

| 操作 | 公開の返却型 | 内部型を使う場合の整形 |
| --- | --- | --- |
| `List.to_iter` | `Iter<T>` | 専用 iterator 型を返してよい。backend は `IntoIter` 境界で `Iter` へ正規化する |
| `Map.keys` | `Iter<K>` | 中間的に `Vec<K>` や同等のバッファを返す場合も、公開境界では `Iter` へ昇格してから返す |
| `Table.freeze` | `Map<K, V>` | 読み取り借用中に `Immutable` を満たすキーと値の組を取得し、永続 `Map<K, V>` へ整形する |

`PersistentMap` は、上の表では内部表現の名前として読む。公開の `Map` は不透明な永続型であり、内部名から別の公開型や型別名を導かない（[std.collections §14](collections/reference.md#14-stdcollectionsmap)）。

## 4. `internal.parse`

`internal.parse` は parse engine、memo table、streaming 実体を支える内部実装層である。

パーサーの公開契約は [`std.parse`](parse/reference.md) に残す。本節は、これらを実現する backend 側の責務の切り分けだけを扱う。

実行設定や memo に関する公開条件は[同§7](parse/reference.md#7-実行設定)、stream の公開契約は[同§12](parse/reference.md#12-stdparsestream)を読み合わせる。

## 5. `internal.io`

`internal.io` は [`std.io`](io/reference.md) / [`std.path`](path/reference.md) / [`std.platform.*`](platform/reference.md) を支える内部 I/O 実装層である。

本節は buffer、watcher、sandbox adapter の実装責務を整理する。これらの内部実装は、公開面へ直接出さない。

利用者向けの契約は、移植的な I/O は `std.io`、パスの検証は `std.path`、OS 固有の契約は `std.platform.*` の各正本で確認する。

## 6. `internal.text`

`internal.text` は text / unicode / regex 実装の内部層である。

本節は index cache、unicode dictionary、regex engine の実体を整理する。利用者向けの公開契約は [`std.text`](text/reference.md) に残す。

Unicode の公開契約は[同§8](text/reference.md#8-stdtextunicode)、regex の公開契約は[同§10](text/reference.md#10-stdtextregex)を参照する。

## 7. `internal.async`

`internal.async` は scheduler、executor、stream orchestration を支える内部実装層である。

公開 facade は [`std.concurrency`](concurrency/reference.md) に残す。本節では、それらを支える実装ポリシーと backend の差し替え点を扱う。

利用者が扱う型・操作と実行基盤の実体との分担は、[同§1](concurrency/reference.md#1-位置付け)を読み合わせる。

## 8. `internal.interop`

`internal.interop` は FFI bridge、native export、ABI adapter の内部実装層である。

本節は、所有権変換、layout bridge、dynamic loader の実体を整理する。利用者向けの境界契約は [`std.interop`](interop/reference.md) に残す。

公開側のデータ配置は[同§3](interop/reference.md#3-stdinteropctypes)、メモリと所有権は[同§4](interop/reference.md#4-stdinteropcmemory)、動的ライブラリとシンボル解決は[同§8](interop/reference.md#8-stdinteropcdylib)を参照する。

### 8.1 generator / iterator bridge 実装

`Iter.from_generator` の公開契約は [`std.collections`](collections/reference.md) に置き、本節では generator から iterator への backend bridge を扱う。

接続ロジックの正準実装と、互換用の fallback を次のように分ける。

| 実装 | 位置付け・使用条件 |
| --- | --- |
| Rust runtime の bridge | 正準実装とし、generator から iterator への接続で優先する |
| C runtime の bridge | Rustをリンクしない構成でweak symbolを使う。C単独で取り出し順、終端、所有権の同一試験を通す |

ネイティブのビルドでは `REML_RUNTIME_RUST_EMBEDDED` でCのfallbackを除外する。試験では `REML_RUNTIME_RUST_TEST_ARCHIVE` にRustのstaticlibを指定すると、同じ試験をその正準実装に対して実行する。アーカイブを指定しない試験はC単独構成を使う。正準の提供元がRustにだけある時間とSetの契約試験は、アーカイブを指定した構成でのみ登録する。

generator の公開状態・操作は [std.collections §10.1](collections/reference.md#101-stdcollectionsitergenerator)、内部での yield / resume・所有権・layout の橋渡しは続く[§8.2](#82-abi-adapter-の責務)を参照する。

### 8.2 ABI adapter の責務

| 対象 | adapter の責務 |
| --- | --- |
| generator の yield / resume 契約 | iterator pull モデルへ変換する |
| 所有権、layout、lifetime の境界 | `std.interop` の公開契約と矛盾しない形で橋渡しする |
| backend ごとの実装差 | `std.collections.iter.from_generator` の意味論を一致させる |

generator の状態・操作は [std.collections §10.1](collections/reference.md#101-stdcollectionsitergenerator)、外部言語との所有権・配置の境界は [`std.interop`](interop/reference.md)を読み合わせる。

### 8.3 native escape hatch 実装境界

`native.embed` / `native.inline_asm` / `native.llvm_ir` のような危険機能は、公開 Capability ID 自体は [std.system §22.2](system/reference.md#222-native-escape-hatch-capability) に残し、本節では実装実体だけを扱う。

| 機能 | 本節で扱う実装責務 | 公開面との境界 |
| --- | --- | --- |
| `native.embed` | 埋め込み ABI、context lifecycle、host function table、version handshake | `reml_create_context` / `reml_load_module` / `reml_run` / `reml_dispose_context` 相当の bridge は internal interop の実装詳細である |
| `native.inline_asm` | target ごとの命令・制約・clobberの検証、LLVMへの受け渡し | 公開の制約に従い、Capabilityを検査した入力を対象環境の機械語に変換する |
| `native.llvm_ir` | IR verifier、target data layout の照合、最適化、symbol visibility の制御 | 公開の型と命令の範囲に従い、IR断片を検査・変換する |

利用者が記述する構文、型、効果、制約の正本は言語仕様とする。 [構文と対応環境](../../spec/boundaries/native-interop.md#c71-ネイティブエスケープハッチinline-asm--llvm-ir) [型・効果・命令の検査](../../spec/boundaries/native-interop.md#effect_native_semantics_boundary) 実行台帳F515

### 8.4 実装責務の分離原則

| 担当する系列 | 責務 |
| --- | --- |
| `std.system.runtime` / `std.system.inspect` | Capability ID、Stage、effect_scope、diagnostics / audit で使う公開 metadata |
| `internal.interop` | 実際の埋め込み ABI、asm / IR verifier、target / linker / codegen との接続、backend 差分の吸収 |

## 9. `internal.resource`

`internal.resource` は resource limit 正規化、RunConfig / execution graph / Sandbox 間の共有表現、監査用 digest を扱う内部実装層である。

利用者向け facade の公開契約は `std.*` 側に置く。現在の資源制限 API は [std.concurrency §11の `std.concurrency.resource`](concurrency/reference.md#11-stdconcurrencytask-executionplan--dsl-orchestration)で確認し、本節は正規化と共有表現の内部正本として読む。

### 9.1 方針

本節は `MemoryLimit` / `CpuQuota` の型付きの値と正規化ロジックを扱う。facade や DSL builder が必要になった場合も、正規化結果は本節の契約を共有する。

この契約は `std.io` の一部として扱わず、runtime / execution graph / CLI が共有する backend 契約として分離する。

### 9.2 基本型

宣言する制限、正規化した結果、失敗を表す型を、次のように読み分ける。

| 型 | 役割 |
| --- | --- |
| `MemoryLimit` | メモリ上限の宣言。`Unlimited` / `Absolute` / `Relative` / `Soft` の4形を持つ |
| `CpuQuota` | CPU 割当ての宣言。`Unlimited` / `Fraction` / `MilliCores` / `FixedCores` の4形を持つ |
| `MemoryLimitResolved` | 元の宣言と、byte 単位の hard 上限・任意の soft 上限を保持する解決結果 |
| `CpuQuotaNormalized` | 元の宣言と、scheduler の slot 数・割合を保持する正規化結果 |
| `ResourceLimitError` | 資源制限の処理で返す失敗分類 |

以下は内部契約の型宣言である。利用者向けの型の公開表現とは分けて読む。たとえば、公開の `MemoryLimit` は内部表現を公開しない不透明型である（[std.concurrency §11](concurrency/reference.md#11-stdconcurrencytask-executionplan--dsl-orchestration)）。数値 field の型は下の宣言、有効範囲や基準値の条件は続く[§9.3](#93-正規化-api)を参照する。

```reml
module internal.resource

pub enum MemoryLimit =
  | Unlimited
  | Absolute { bytes: NonZeroU64 }
  | Relative { share: Float, basis: MemoryBasis }
  | Soft { soft_bytes: NonZeroU64, hard_bytes: Option<NonZeroU64> }

pub enum CpuQuota =
  | Unlimited
  | Fraction { share: Float }
  | MilliCores(NonZeroU32)
  | FixedCores(NonZeroU16)

pub type MemoryLimitResolved = {
  declaration: MemoryLimit,
  hard_bytes: NonZeroU64,
  soft_bytes: Option<NonZeroU64>,
}

pub type CpuQuotaNormalized = {
  declaration: CpuQuota,
  scheduler_slots: NonZeroU16,
  share: Float,
}

pub enum ResourceLimitError =
  | ZeroOrNegative
  | PercentageOutOfRange { min: Float, max: Float }
  | MissingBaseline
  | ExceedsPhysicalMemory { requested: UInt64, available: UInt64 }
  | SchedulingOverflow { requested: UInt16, available: UInt16 }
```

### 9.3 正規化 API

以下は、内部の型付きの値を扱う API の宣言断片である。利用者向けの公開署名は [std.concurrency §11](concurrency/reference.md#11-stdconcurrencytask-executionplan--dsl-orchestration)を参照し、引数の型や呼出し形を分けて読む。

```reml
fn MemoryLimit.hard(bytes: NonZeroU64) -> MemoryLimit
fn MemoryLimit.mebibytes(mib: NonZeroU64) -> MemoryLimit
fn MemoryLimit.relative(percent: Float) -> Result<MemoryLimit, ResourceLimitError>
fn MemoryLimit.relative_effective(share: Float) -> Result<MemoryLimit, ResourceLimitError>
fn MemoryLimit.resolve(total_physical: Option<NonZeroU64>) -> Result<MemoryLimitResolved, ResourceLimitError>

fn MemoryLimit.resolve_with_baselines(baselines: MemoryBaselines) -> Result<MemoryLimitResolved, ResourceLimitError>

fn CpuQuota.fraction(share: Float) -> Result<CpuQuota, ResourceLimitError>
fn CpuQuota.milli_cores(mcores: NonZeroU32) -> CpuQuota
fn CpuQuota.cores(cores: NonZeroU16) -> CpuQuota
fn CpuQuota.normalize(logical_cores: NonZeroU16, scheduler_parallelism: NonZeroU16) -> Result<CpuQuotaNormalized, ResourceLimitError>
```

割合の入力条件は次のとおりである。

| 対象 | 条件 |
| --- | --- |
| `Relative.share` | 有限値で、`0.01 <= share <= 1.0` を満たす |
| `CpuQuota::fraction` の `share` | 有限値で、`0.05 <= share <= 1.0` を満たす |

`MemoryBasis.Physical` は物理メモリを使う。`MemoryBasis.Effective` は物理メモリと環境上限の小さい方を使う。環境上限がないことを確認できた場合は物理メモリを使う。必要な基準値を取得できない場合は `MissingBaseline` を返す。CPUの割合はスケジューラの並列幅に掛け、端数を切り上げる。

Remlからは型付きのAPIを使う。CLIの入力形式は[実行時の資源制限](../../compiler/execution/reference/execution-modes.md#22-実行時の資源制限)を参照する。

内部宣言と公開署名・各 provider の対応、MiB 換算の overflow、結果や失敗情報・所有権の変換は実行台帳F411・F423で照合する。

### 9.4 共有境界

| 境界 | 共有・参照する契約 |
| --- | --- |
| CLI / plan / サンドボックス | 実行ホストで基準値を採取し、共通の型と換算処理で解決する。実行開始時に選んだ値を実行側へ渡し、MIRの計画は同じホスト基準を使う |
| 診断と監査 | 元の宣言、基準値と出所、`hard_bytes`、`soft_bytes`、`scheduler_slots`、`share` を保持する。適用先に別の上限がある場合は適用した値も保持する |
| 公開系列・ツール | `std.concurrency`、`std.system.runtime`、CLI / LSP は、本節を resource limit の内部正本として参照する |
