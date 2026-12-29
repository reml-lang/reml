# `std.interop`

> 正準名: `std.interop`, `std.interop.ffi`, `std.interop.resource`, `std.interop.c`, `std.interop.c.types`, `std.interop.c.memory`, `std.interop.c.string`, `std.interop.c.function`, `std.interop.c.struct`, `std.interop.c.pointer`, `std.interop.c.dylib`, `std.interop.c.raw`
>
> 目的: ABI / FFI / raw 境界の正本として、`std.interop` の位置付けと、C ABI・型・メモリ・文字列・関数・構造体・動的ライブラリ・raw 操作の契約を本章にまとめる。

外部言語との接続を調べる場合は、まず[§1の責務分担](#1-stdinterop-の位置付け)を確認する。型付きの高水準 API と resource の借用は[§1.4](#14-高水準-stdinteropffi--stdinteropresource)、C ABI 共通の前提は[§2](#2-stdinteropc)、raw pointer の操作は[§9](#9-stdinteropcraw)を入口に読む。

dynamic FFIのsafe DSLを使う場合は、[型付き動的 FFI の公開範囲](#85-型付き動的-ffi-の公開範囲)で、宣言・所有権・nativeとMIRの境界を確認する。

## 0. 仕様メタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | 正式仕様 |
| 正準名 | `std.interop`, `std.interop.ffi`, `std.interop.resource`, `std.interop.c`, `std.interop.c.types`, `std.interop.c.memory`, `std.interop.c.string`, `std.interop.c.function`, `std.interop.c.struct`, `std.interop.c.pointer`, `std.interop.c.dylib`, `std.interop.c.raw` |
| 効果タグ | `effect {ffi}`, `effect {unsafe}`, `effect {security}`, `effect {audit}`, `effect {unicode}`, `effect {io}` |
| 契約参照モジュール | `std.errors.diagnostic`, `std.system.runtime`, `std.system.audit`, `std.system.diagnostics`, `std.text`, `std.path` |
| 相互参照 | [`std.system`](../system/reference.md), [`std.text`](../text/reference.md), [`std.path`](../path/reference.md), [`std.platform`](../platform/reference.md), [`std.collections`](../collections/reference.md) |

「正式仕様」は本章の契約の成熟度を示す。target・engine ごとの実装・検証状況は、[§1.4](#14-高水準-stdinteropffi--stdinteropresource)などの各節の注記と分けて読む。効果タグの行は本章で扱う効果の一覧であり、個々の API の効果は、その署名と契約に従う。

## 1. `std.interop` の位置付け

`std.interop` は、外部言語との接続を扱う専門の境界系列である。C ABI は呼出規約やデータ配置などのバイナリ境界の規約、FFI は外部言語の関数などを利用する仕組みを指す。本章では、これらと raw pointer・unsafe の境界を明示する。

本章は、`std.text`、`std.io`、`std.net` などの基本章とは別に、外部言語との接続を選んで利用する opt-in 領域として読む。本章内にも§1.4の高水準 API があるが、標準ライブラリ全体の基本 API と、本章の境界系列という区分は保つ。必要な効果、capability、target 条件は、利用する API の各節で確認する。

関連する契約と実装詳細は、次のように読み分ける。

| 確認する内容 | 正本・参照先 |
| --- | --- |
| ABI / FFI / raw の公開境界 | 本章。C ABI 共通の契約から、型・メモリなどの個別契約へ進む |
| OS 固有の契約 | [`std.platform`](../platform/reference.md)の `std.platform.*` |
| 実行環境・監視・監査 | [`std.system`](../system/reference.md)の `std.system.*` |
| 診断の基本モデル | [`std.errors`](../errors/reference.md)の `std.errors.diagnostic` |
| backend bridge・adapter などの実装詳細 | [`internal`](../internal.md)。利用者向けの契約は本章に残す |

`std.system.*` の制度 API と接続する場合も、[標準ライブラリの概要の系列と層の区分](../stdlib-overview.md#1-標準ライブラリの読み方)に従い、本章は境界系列の独立した章として扱う。

### 1.1 本章の読み方

型付きの高水準 API または resource の借用から調べる場合は§1.4、C ABI 相互運用の共通前提から調べる場合は§2へ進む。§2では capability、監査、ABI 境界を扱う。個別の契約は、次の表から参照する。

| 名前空間 | 扱う内容 | 参照先 |
| --- | --- | --- |
| `std.interop.ffi` | 型付きの高水準 API（facade） | [§1.4](#14-高水準-stdinteropffi--stdinteropresource) |
| `std.interop.resource` | resource の借用 | [§1.4](#14-高水準-stdinteropffi--stdinteropresource) |
| `std.interop.c` | C ABI 相互運用の入口と共通前提 | [§2](#2-stdinteropc) |
| `std.interop.c.types` | 外部言語の型、データ配置（layout）、アラインメント（alignment） | [§3](#3-stdinteropctypes) |
| `std.interop.c.memory` | 外部メモリと所有権の境界 | [§4](#4-stdinteropcmemory) |
| `std.interop.c.string` | nul 終端文字列と文字エンコーディングの境界 | [§5](#5-stdinteropcstring) |
| `std.interop.c.function` | 呼出規約、コールバック、関数ポインタ | [§6](#6-stdinteropcfunction) |
| `std.interop.c.struct` | struct / union のデータ配置 | [§7](#7-stdinteropcstruct) |
| `std.interop.c.pointer` | C のオブジェクトポインタと読み書き | [§7.5](#75-stdinteropcpointer) |
| `std.interop.c.dylib` | 動的ライブラリとシンボル解決 | [§8](#8-stdinteropcdylib) |
| `std.interop.c.raw` | raw pointer と unchecked operation を扱う最深境界 | [§9](#9-stdinteropcraw) |
| `std.interop.c.dsl` | dynamic FFIのsafe DSLと初期公開範囲 | [§10](#10-dynamic-ffi初期公開slice) |

### 1.2 章立て方針

高水準 facade は `std.interop.ffi` / `std.interop.resource` へ分離し、低水準の `std.interop.c` と混在させない。危険度の高い操作ほど深い責務へ置く。たとえば、外部メモリの所有権は§4で扱い、C のオブジェクトポインタを使う読み書きは§7.5、管理対象の raw ポインタ操作は§9で扱う。

制度 API と接続する場合も、ABI / FFI / raw の契約は独立した境界系列に保つ。診断・監査に関する責務は、次の正本へ分けて参照する。

| 責務 | 参照する正本 |
| --- | --- |
| 診断 code の正規化 | [`std.errors`](../errors/reference.md)の `std.errors.diagnostic` |
| report / transport | [`std.system`](../system/reference.md)の `std.system.diagnostics` |
| 監査相関 | [`std.system`](../system/reference.md)の `std.system.audit` |

backend bridge や adapter の実装詳細は[`internal`](../internal.md)へ置く。利用者向けの ABI / FFI / raw 契約は本章に残し、公開契約と、それを実現する内部実装を読み分ける。

### 1.3 互換注記

旧 interop 系の章名は移行元を示す注記としてのみ扱い、現行の契約は本章の正準名から参照する。旧 dynamic library 節の参照先は、[§8 `std.interop.c.dylib`](#8-stdinteropcdylib)である。

ここで扱う旧章名と、個々の API が持つ互換名の契約は区別する。API の互換名は該当する節で確認する。この互換注記は各節への導線と責務境界を説明するものであり、危険な最深境界の詳細は[§9 `std.interop.c.raw`](#9-stdinteropcraw)を参照する。

### 1.4 高水準 `std.interop.ffi` / `std.interop.resource`

以下は2つの名前空間の公開契約をまとめた宣言片である。library・function・arena・valueの操作は `std.interop.ffi`、resourceの借用・終了・移転は `std.interop.resource` に属する。同名の `close` は、libraryを閉じる操作とresourceを閉じる操作として読み分ける。

```reml
type DynamicLibrary
type ForeignArena
type ForeignFunction<Args, Ret>
type VerifiedForeignFunction<Args, Ret>
trait ForeignLayout
type ForeignValue<T>
enum LibraryOptions = Local

type OwnedHandle<T>
type BorrowedHandle<T>
type ResourceLimit = {
  max_active_borrows: USize,
  allow_transfer: bool,
}
enum OwnershipTarget = NativeHost
type TransferredHandle<T>

fn arena(limit: USize) -> Result<ForeignArena, FfiError> !{ffi, unsafe}
fn load(path: Path, options: LibraryOptions) -> Result<DynamicLibrary, FfiError> !{ffi, unsafe}
fn close(library: DynamicLibrary) -> Result<(), FfiError> !{ffi, unsafe}
fn symbol<Args, Ret>(library: DynamicLibrary, name: Text) -> Result<ForeignFunction<Args, Ret>, FfiError> !{ffi, unsafe}
fn call<Args, Ret>(function: ForeignFunction<Args, Ret>, arguments: Args) -> Result<Ret, FfiError> !{ffi, unsafe}
fn bind_verified(name: string) -> Result<VerifiedForeignFunction<float, float>, FfiError> !{ffi}
fn call_verified(function: VerifiedForeignFunction<float, float>, arguments: float) -> Result<float, FfiError> !{ffi}
fn marshal<T: ForeignLayout>(value: T, arena: ForeignArena) -> Result<ForeignValue<T>, FfiError> !{ffi, unsafe}
fn unmarshal<T: ForeignLayout>(value: ForeignValue<T>) -> Result<T, FfiError> !{ffi, unsafe}
fn borrow<T, U>(handle: OwnedHandle<T>, use: (BorrowedHandle<T>) -> Result<U, FfiError>) -> Result<U, FfiError> !{ffi}
fn close<T>(handle: OwnedHandle<T>) -> Result<(), FfiError> !{ffi}
fn is_closed<T>(handle: OwnedHandle<T>) -> bool
fn limit<T>(handle: OwnedHandle<T>, policy: ResourceLimit) -> OwnedHandle<T>
fn owned<T>(raw: std.interop.c.memory.ForeignPtr<T>, release: &unsafe (std.interop.c.memory.ForeignPtr<T>) -> ()) -> Result<OwnedHandle<T>, (std.interop.c.memory.ForeignPtr<T>, FfiError)> !{unsafe}
fn transfer<T>(handle: OwnedHandle<T>, target: OwnershipTarget) -> Result<TransferredHandle<T>, (OwnedHandle<T>, FfiError)> !{ffi}
```

**論理署名と所有権。** 引数の借用・消費は、上の論理署名と ownership contract を合わせて読む。署名に参照記号がない引数も含め、借用する引数と消費する引数を次のように区別する。

| 操作 | 引数 | ownership contract |
| --- | --- | --- |
| `ffi.symbol` | `library` | borrowed（借用） |
| `ffi.call` | `function` / `arguments` | borrowed（借用） |
| `ffi.call_verified` | `function` / `arguments` | borrowed（借用） |
| `ffi.marshal` | `value` | borrowed（借用） |
| `ffi.unmarshal` | `value` | borrowed（借用） |
| `resource.borrow` | `handle` / `use`（callback） | borrowed（借用） |
| `ffi.marshal` | `arena` | borrowed-mut（可変借用） |
| `ffi.close` | `library` | consumed owned（所有値を消費） |

**設定とlibrary・arenaの寿命。** `LibraryOptions` の初期の closed constructor は `LibraryOptions::Local` であり、`LibraryOptions.local` を互換 alias とする。default argument 機構が正式化されるまでは、`load` の `options` を省略できない。

`std.interop.ffi` は通常の型付きFFI呼び出しの入口になる。`load`、`symbol`、`call` では、利用者が指定するライブラリと外部署名に対する責任を `unsafe` で表す。`bind_verified` は提供元・対象ABI・署名を確認済みのシンボルだけを `VerifiedForeignFunction` として発行する。macOSの提供範囲は、システムの `libsystem_m.dylib` が提供する非可変長のC関数 `double cos(double)`。DSLから作成する場合は[§10](#10-dynamic-ffi初期公開slice)の `bind_verified` を使い、呼び出しは同じ `call_verified` に渡す。シンボル名や記述子だけからは外部関数の署名を確定できない。 [N121の採用仕様](decisions/rationale.md#n121-型付きffiの正準入口とunsafe実行権限) [外部シンボルと署名](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/foreign/Linker.html)

ライブラリのロード・シンボル解決・呼び出しでは、操作に入る前に起動時の `c-ffi` 付与を照合する。確認済みバインディングも、呼び出す実行の付与を照合する。バインディングは値として受け渡せる。権限を照合する各APIは直接呼ぶ。権限不足は `PermissionDenied`、未対応署名は `InvalidSignature`、提供環境の未対応は `UnsupportedPlatform` または対象エンジンの未対応診断で報告する。

Windowsのライブラリローダーへ渡すパスは、RemlのUTF-8文字列からUTF-16へ変換する。型付きFFIと動的FFIのDSLはこの変換を共有する。

`close` は `DynamicLibrary` の所有値を消費し、そのハンドルからの新規シンボル解決を終了する。取得済みの `ForeignFunction` はライブラリへの参照を共有するため、`close` の後も呼び出せる。実行中の呼び出しは、終了までライブラリへの参照を保持する。

ライブラリハンドル、取得した関数、実行中の呼び出しを含め、Remlが保持する最後の参照がなくなった時点で、対応するOSローダー参照を一度だけ解放する。ライブラリ本体がアンロードされる時点は、OSが管理する他の参照や依存関係にも従う。 [N122の採用仕様](decisions/rationale.md#n122-動的ライブラリと取得済み関数の寿命)

ネイティブ ABI では `DynamicLibrary`、`ForeignFunction`、`ForeignArena`、`ForeignValue` の参照を個別に数える。`close` に渡す値を `Result` のパターンから借用した場合は、呼び出し元が消費される引数用の参照を保持する。外側の `Result` は自分が保持する参照を後で解放できる。

`ForeignArena` は上限をcommit前に検証する。`ForeignValue<T>` はarena leaseを保持する。`unmarshal` は型・layout・range・initialized状態を検証してから値を生成し、bitwise cloneへ暗黙にfallbackしてはならない。

**resourceの借用・終了・移転。** 各操作の条件と結果は次のとおりである。

| 操作 | 条件・扱う状態 | 結果・終了時の責任 |
| --- | --- | --- |
| `borrow` | callbackごとに世代tokenを発行する。read-only reentrant borrowは許可する | `Ok`・`Err`・回復可能な `panic` のいずれでも、呼び出し元に制御を戻す前に借用を失効させる。callbackのスコープを抜けた `BorrowedHandle<T>` は使用時に拒否する |
| `limit` | `max_active_borrows = 0` は新規borrowを禁止する有効policyである | 同じ唯一ownerへpolicyを設定して返す。既に開始済みのborrowは遡及失効させない |
| `close` | 成功・失敗の両方でhandleを消費する | 借用中はclosingへ遷移して新しい借用を拒否する。最後の借用を失効させてから、release callbackを一度だけ実行する |
| `is_closed` | handleを借用する | closing / closed / transferredの状態を観測する |
| `owned` | 既存の `std.interop.c.memory.ForeignPtr<T>` を別型へ複製せず、raw descriptorとunsafe release callbackを同じowner graphへ登録する | 失敗時は `(raw, FfiError)` を返して呼出し側へ責任を戻す |
| `transfer` | active borrow 0、`allow_transfer = true`、target provider受理の全条件を満たしてからcommitする | 成功時だけ元handleを失効させる。失敗時は `(handle, FfiError)` を返す |

初期の `OwnershipTarget` はexplicit tag 0の `NativeHost` だけとする。成功値の `TransferredHandle<T>` は、一意の所有権を表すopaque tokenであり、暗黙に元ownerへ戻すことはできない。`owned` の成功後は、close、transfer先のlast-dropなどで必要となるrelease callbackを、共通のexactly-once gateを介して一度だけ実行する。

借用のコールバックと解放の両方で失敗した場合は、[後始末の失敗規則](../../../spec/control/failure-and-cleanup.md#d3-リソース安全defer)に従う。借用のコールバックが `Err` を返した後に解放が `panic` した場合、構造化診断の `body_error` に元のエラー、`cleanup_failures` に解放時の失敗を保持する。借用のコールバックが `panic` した場合も、元の `panic` を主診断にしてから解放時の失敗を付記する。

**targetとprovider。** 公開名は全targetで名前解決する。dynamic loader providerの提供と検証はtargetごとに確認する。

- Darwin / Linux / Windowsのnative providerには、個別の証拠を要求する。
- Wasm / WASIはstable unsupported、JITは証拠ができるまでnot-auditedとする。
- provider不在時に成功stubや静的link代替を用いてはならない。

> **照合注記（2026-11-03）。** 上限の2つの `USize` 表記は、既決の[FFI facade決定](decisions/p50-interop-platform-portable-std-multi-layer-gap-003-architecture-decision.md)と[resource決定](decisions/p50-interop-platform-portable-std-multi-layer-gap-002-architecture-decision.md)へ同期した。数値幅と失敗時のcarrier、互換alias、callbackの効果情報、全終端の後始末、engine・target別の証拠範囲は実行台帳のF454〜F458で追跡する。上の規則と、各経路で実証済みの範囲を区別する。

## 2. `std.interop.c`

本節はC ABI相互運用の共通前提を定める。[§2.1](#21-位置付け)で他モジュールとの責務分担、[§2.2](#22-初期-api-範囲)で扱う範囲を確認し、[§2.3](#23-バインディング生成と-capability-連携)のバインディングとcapability連携へ進む。

### 2.1 位置付け

`std.interop.c` は、C ABIとの相互運用の入口である。C境界固有の契約と、その利用を支える実行許可・診断・監査の契約を、次のように分担する。

| 契約・責務 | 担当する正本 |
| --- | --- |
| C境界固有の契約 | 本節の `std.interop.c` |
| capability gate、Stage、security条件の検証 | [`std.system`](../system/reference.md)の `std.system.runtime` |
| 診断codeの正規化 | [`std.errors`](../errors/reference.md)の `std.errors.diagnostic` |
| report / transport | [`std.system`](../system/reference.md)の `std.system.diagnostics` |
| 監査相関 | [`std.system`](../system/reference.md)の `std.system.audit` |

この表は契約の分担を示す。各API・engine・targetで検証を実施済みかどうかは、個別の実装・検証記録と分けて確認する。

### 2.2 初期 API 範囲

初期の範囲は、次の4領域である。宣言・呼出し・メモリ管理の詳細は、それぞれの定義先を読み合わせる。

| 領域 | 主な参照先 |
| --- | --- |
| `extern "C"` による外部関数宣言 | [1.1のextern宣言](../../../spec/boundaries/native-interop.md#外部関数の宣言extern) |
| ABI契約と呼出規約 | [§2.7 ABIとデータレイアウト](#27-abi-とデータレイアウト境界)、[§6.3 呼出規約](#63-呼出規約) |
| 所有権移転とライフタイムの境界 | [§4.3 所有権境界](#43-所有権境界) |
| 監査対象となるunsafe境界 | [§2.5 効果タグ](#25-効果タグと-unsafe-境界)、[§2.6 監査テンプレート](#26-監査テンプレート境界)、[§9.4 安全性要件](#94-安全性要件) |

各APIの効果・所有権・利用条件は、各宣言と該当する契約で確認する。

### 2.3 バインディング生成と Capability 連携

以下は、バインディングと呼出しに使う型・関数の宣言片である。library・function・署名の所有関係と、capabilityを検証して呼び出す経路を読み合わせる。

```reml
type LibraryHandle
type ForeignFunction
type FfiArgs = Span<u8>
type FfiValue = Span<u8>

type FfiFnSig

type FfiBinding = {
  name: string,
  signature: FfiFnSig,
  conventions: CallingConvention,
}

type SymbolHandle = {
  library: LibraryHandle,
  function: ForeignFunction,
}

type TypedForeignFn = {
  call: fn(FfiArgs) -> Result<FfiValue, FfiError>,
  symbol: ForeignFunction,
  metadata: FfiBinding,
}

type FfiCapability

type LibraryMetadata = {
  path: Path,
  preferred_convention: Option<CallingConvention>,
  required_capabilities: Set<RuntimeCapability>,
}

fn bind_library(name: string) -> Result<LibraryHandle, FfiError> !{ffi, unsafe}
fn get_function(library: LibraryHandle, name: string, signature: FfiFnSig) -> Result<ForeignFunction, FfiError> !{ffi, unsafe}
fn call_ffi(function: ForeignFunction, args: FfiArgs) -> Result<FfiValue, FfiError> !{ffi, unsafe}
fn auto_bind(library: LibraryHandle, name: string, signature: FfiFnSig) -> Result<TypedForeignFn, FfiError> // `effect {ffi}`
fn auto_bind_all(library: LibraryHandle, spec: List<FfiBinding>) -> Result<BoundLibrary, FfiError>           // `effect {ffi}`
fn call_with_capability(cap: FfiCapability, function: ForeignFunction, args: FfiArgs) -> Result<FfiValue, FfiError> !{ffi, unsafe, security, audit}
```

**利用条件と公開範囲。** 低水準の4 APIは、`bind_library`、`get_function`、`call_ffi`、`call_with_capability`。呼出し側は未確認の外部関数を扱うため `unsafe` を要求される。実行時には起動元から付与された `c-ffi` を照合する。これらはadvanced public面で、明示して取り込む。

`call_with_capability` は、[`std.system`](../system/reference.md)のcapability registryを経由する。sandboxと監査フックを適用したうえで、FFI呼出しを行う。

**型と情報の役割。** 公開するdescriptor・tokenと、実行serviceの責務を次のように分ける。

| 型・表現 | 保持する情報と契約 |
| --- | --- |
| `FfiCapability` | registryが発行するopaque token。利用者がfield literalで偽造することはできない。`id` / `stage` は内部identity metadataであり、call / sandbox / auditは検証・実行serviceが担う |
| `FfiFnSig` | 操作によって生成するopaque descriptor。`params: List<FfiType>`、`returns: FfiType`、`variadic: bool` を情報保存する |
| `FfiValue` | serialized ABI blobを表す `Span<u8>` の意味alias。scalar・pointer・aggregateを区別する `std.interop.c.dsl` 内部のtyped call carrierとは、同一の公開型として扱わない |

旧称 `FfiSignature` は同じ概念を指す移行名である。新規仕様では `FfiFnSig` を用いる。

**所有権とlibraryの寿命。** 名前・function・引数は借用し、各 `Result` の成功・失敗payloadは呼出し側へ所有権を移す。

| 操作 | 検証・保持する情報 | 解放との関係 |
| --- | --- | --- |
| `bind_library` | 成功値がOS loader handleを所有する | 最後のownerのdropで、`dlclose` または `FreeLibrary` を一度だけ実行する |
| `get_function` | `FfiFnSig` でABI shapeを検証し、成功値の `ForeignFunction` がlibrary ownerとsignatureを保持する | `LibraryHandle` を先にdropしても、関数が保持するOSローダー参照は存続する |

**初期native providerの範囲。** canonical native providerが提供するのは、上のsafe core 4 APIである。

- `get_function` は `string` を公開C ABIの `{data,len}` で受ける。検証済みのsymbol lookup後、library recordとsignatureを保持するowned function closureを返す。
- `call_ffi` / `call_with_capability` の初期native ABIは、8 byte little-endian IEEE 754 binary64のblobをserializedな `FfiArgs` / `FfiValue` として扱う。呼び出すのは、検証済みの `F64 -> F64` の `ForeignFunction` に限る。
- それ以外のblob・署名・targetはfail-closedとし、typed DSL carrierへ暗黙に変換してはならない。

**生成するバインディング。** bindgen系ツールが生成した宣言も、本系列の型・所有権・監査契約に従う。`auto_bind` / `auto_bind_all` は署名情報からシリアライズ・デシリアライズの契約を固定し、返却した `TypedForeignFn` を型安全wrapperの入口とする。

> **照合注記（2026-11-03）。** capabilityの発行identity・Stage・grant・sandboxへの接続はF459、`auto_bind` 系と `BoundLibrary` などの型閉包はF460、serialized spanと実ABI・consumerの対応はF461、safe facadeと一般FFIのunsafe条件の適用先はF462で照合する。監査metadata・送出の接続は既存F381も読み合わせる。実行台帳に静的な観察と追補範囲を記録しており、選定helper・fixtureの存在を、全API・全targetの実行適合の証明にはしない。

### 2.4 `FfiError`

`FfiError` は、FFI 操作の失敗を呼出し側へ返す公開immutable recordである。失敗の種別、メッセージ、関連するlibraryとsymbolの情報を分けて保持する。

```reml
type FfiError = {
  kind: FfiErrorKind,
  message: string,
  library_path: Option<Path>,
  symbol_name: Option<string>,
}

enum FfiErrorKind =
  | LibraryNotFound
  | SymbolNotFound
  | InvalidSignature
  | InvalidArgument
  | NullReturn
  | OwnershipViolation
  | UnsupportedPlatform
  | CallFailed
  | PermissionDenied

enum FfiErrorKindPlanned =
  | SecurityViolation
```

**公開する情報。** 各fieldの役割は次のとおりである。`library_path` と `symbol_name` は任意の関連情報を表し、診断コードそのものはこの4 fieldに含めない。

| field | 型と役割 |
| --- | --- |
| `kind` | `FfiErrorKind`。失敗の種別 |
| `message` | `string`。失敗を説明するメッセージ |
| `library_path` | `Option<Path>`。関連付けられたlibraryのパス |
| `symbol_name` | `Option<string>`。関連付けられたsymbol名 |

**現行の種別。** `FfiErrorKind` の公開集合は次の9種。構築式とパターンでは `FfiErrorKind.PermissionDenied` のように書く。既決のタグ0〜7を保持し、実行権限の不足にはタグ8を割り当てる。 [既決constructor契約](../api/post-freeze-api-decisions.json)

| constructor | 明示タグ |
| --- | ---: |
| `LibraryNotFound` | 0 |
| `SymbolNotFound` | 1 |
| `InvalidSignature` | 2 |
| `InvalidArgument` | 3 |
| `NullReturn` | 4 |
| `OwnershipViolation` | 5 |
| `UnsupportedPlatform` | 6 |
| `CallFailed` | 7 |
| `PermissionDenied` | 8 |

ネイティブランタイムでは、種別を符号付き32ビットのタグを持つペイロードなしのADTとして渡す。付随情報は `FfiError` のレコードに置き、フィールド位置は `kind` が0、`message` が1、`library_path` が2、`symbol_name` が3である。

**将来の拡張。** `SecurityViolation` は `FfiErrorKindPlanned` に記録する。

**診断への変換。** diagnostics側では `FfiError` を `ffi.call.*` または `ffi.bindgen.*` の語彙へ正規化する。公開recordの受渡しと、診断コード・重大度・拡張情報・監査metadataを持つ診断への変換は、別の段階として読み分ける。

> **照合注記（2026-11-03）。** Rustの診断carrierには公開4 field以外の情報もある。選定した `into_guard_diagnostic` は設定済みcode、または既定の `ffi.error` を使い、`kind` / `library_path` / `symbol_name` を明示的には転写しない。他にも `ffi.wrap.*`、`ffi.signature.*`、target/provider固有codeがあるため、上の正規化規則との対応と情報保存をF463で追補する。nativeの4-field payloadとOption/Pathの実表現、公開consumerでの参照・分岐・所有権の確認はF464へ残す。実行台帳の静的照合であり、全変換経路や全targetの実行適合を示すものではない。

### 2.5 効果タグと unsafe 境界

FFI 境界で生じる効果と、その効果を制限する属性を分けて確認する。効果・unsafe の共通規則は [効果と安全性](../../../spec/control/effects.md)、属性の適用対象・検査段階は [属性契約](../../../spec/compile-time/attributes.md)を参照する。

| 効果タグ | 本節での役割・要求条件 |
| --- | --- |
| `effect {ffi}` | 外部境界との通信を示す |
| `effect {unsafe}` | 未検証ポインタ操作や ABI 破壊の危険を伴う場合に要求する |
| `effect {security}` / `effect {audit}` | 読み込み対象や呼出内容の追跡可能性を補う |

シナリオごとの必須効果と推奨属性を次に示す。属性は、付与する関数が呼出し先から受け継ぐ効果も含めて検査する。

| シナリオ | 必須効果タグ | 推奨アトリビュート | 備考 |
| --- | --- | --- | --- |
| 確認済みの同期 FFI 呼び出し | `ffi` | `@no_blocking` | [§1.4](#14-高水準-stdinteropffi--stdinteropresource)の確認済みバインディング |
| 未確認の同期 FFI 呼び出し | `ffi`, `unsafe` | `@no_blocking` | 呼び出し側が指定した外部署名・生ポインタ等を使う |
| ブロッキング I/O ラッパ | `ffi`, `unsafe`, `io.blocking` | `@no_timer` | DB / ファイル待機系 |
| 非同期ハンドオフ | `ffi`, `unsafe`, `io.async` | — | `libuv` / `io_uring` 等。`io.async` を持つ関数には `@async_free` を適用できない |
| タイマ・イベント登録 | `ffi`, `unsafe`, `io.timer` | `@async_free`, `@no_blocking` | 外部イベントループ連携 |

登録関数を分けて `@async_free` を付ける場合は、登録関数とその呼出し先が `io.async` を持たないことを確認する。登録・引渡し・非同期処理の構成ごとの推奨属性はF465で追跡する。§2.3のsafe core 4 APIと、本表および[FFI と unsafe ブロック](../../../spec/boundaries/native-interop.md#d1-ffi-と-unsafe-ブロック)の規則との適用関係はF462を参照する。 実行台帳

**Capability と実行時の検証。** `CapabilitySecurity.effect_scope` は、少なくとも `{ffi, audit, security}` を含まなければならない。この集合は、runtime 側のstage / security検証とも一致しなければならない。公開するsecurity情報と検証入口は [`std.system` §24](../system/reference.md)を参照する。効果行への記載、registryの発行・grant、stage / security検証の接続はF459・F389で追跡する。

**実験的な経路。** `ForeignCall` のような効果ハンドラ経路は実験的機能として扱い、明示的なstage opt-inを要求する。

### 2.6 監査テンプレート境界

FFI 監査の共通テンプレートと命名規則は [`std.system` §14](../system/reference.md)を正本とする。本節はC境界から渡す情報を整理し、ABI・所有権・ラッパ固有metadataの詳細は後続節とruntime実装計画へ委ねる。

| 監査の対象 | 格納先 | 必須キー |
| --- | --- | --- |
| FFI 呼び出し | `metadata["ffi"]` | `event`, `library`, `symbol`, `effect_flags`, `status` |
| build / bindgen | `metadata["ffi.bindgen"]` または `metadata["ffi.build"]` | `event`, `status`, `input_hash` |

**条件に応じて追加する情報。** 共通テンプレートに従い、capability検証やラッパ呼出しを伴う場合は `capability`, `capability_stage`, `wrapper` を追加する。build / bindgenの `tool_version`, `manifest_path`, `duration_ms` などは任意の補足情報である。必須・条件付き追加・任意の区別を、格納先の違いと合わせて確認する。

> **実装との照合（2026-11-03）。** Rustの `insert_call_audit_metadata` は呼出し情報から5つの必須キーを組み立て、任意項目は `Some` のときに追加する。nativeの選定callsiteはevent名とcapability / statusのJSONを出力helperへ渡し、bindgenは進行ログとmanifest内の `input_hash` を別々に生成する。これらを共通envelopeへの正規化や全経路の送出完了と同一視せず、条件付きキー・status・hashの対応はF381で追補する。共通native出力helperの長さ境界と送出失敗の扱いはF466へ残す。今回の確認は静的照合であり、監査の実送信は行っていない。

### 2.7 ABI とデータレイアウト境界

本節は、C境界へエクスポートする値について、対象ターゲット、データ配置、例外・panicの扱いを定める。

**対象ターゲット。** 既定の対象は System V AMD64 と Windows x64 とする。ARM64 / WASM の追加は、guide / backend計画で追跡する。

この対象記述と、個々のproviderの実装・検証状況は分けて読む。[P13-024の判断](decisions/p13-024-interop-reopen-judgment.md)には、feature有効なmacOS aarch64での限定AOT実証と、Wasmのnative FFI unsupported、JIT / Linux / Windowsの未監査という境界がある。既定対象、呼出規約、API・engine・targetごとの対応表示の関係はF467で照合する。

**複合型の配置。** `struct` の C 境界では、対象 ABI の自然アラインメントとフィールドの宣言順を使う。パディングの内容は未規定で、比較・ハッシュ・永続化の入力にはフィールド値を使う。 [§7.3](#73-レイアウト契約)

型カテゴリごとのC境界の表現と条件を次に示す。

| 型カテゴリ | ABI 表現 | 備考 |
| --- | --- | --- |
| C 互換の `struct` | 宣言順の自然配置 | フィールドとパディングは対象 ABI に従う |
| 構造レコード / 列挙型 | C 用の変換を定義したアダプターの表現 | フィールド・タグ・payload の対応、対象 ABI、所有権を境界ごとに指定する |
| `Text` / `string` | `{ data: Ptr<U8>, len: I64 }` | UTF-8 前提 |
| `Span<T>` / `ForeignBuffer` | `{ ptr: NonNullPtr<T>, len: MemorySize }` | `ptr` は null 非許容 |
| 例外 / panic | 境界越え禁止 | `FfiErrorKind.CallFailed` へ変換 |

**型と所有権の対応。** `MemorySize` の幅と型identityは [1.2 型と推論](../../../spec/README.ja.md#値式型)のphysical target / layout契約を参照する。`ForeignBuffer` が持つspan、release handler、所有権モードは [§4.3](#43-所有権境界)で定める。上表のポインタ・長さの表現と、これらの情報を含む公開型全体との関係をF468で照合する。`Text` / `string` の名前、長さの幅、内部record・enumと外部表現、`Span<T>` の型identityとnull条件も同じ照合に含める。

**例外・panicの境界。** 上表の境界越え禁止と `CallFailed` への変換は、FFI境界の要件である。§2.8のrecoverable checked ABIが返す `runtime.abi.panic` や、`panic=abort` profileの扱いとの対応はF469で追跡する。異なる失敗表現を、名前だけで同一視しない。

> **静的照合の範囲（2026-11-03）。** runtime headerの文字列はpointerと `int64_t` 長を持つ一方、backendのlayout補助処理はtarget pointer幅から長さの幅を計算する。内部recordはfield countと値pointer配列を持ち、Spanの一部操作は型identityの閉鎖までunsupportedを維持する。選定Rust callとnative function-pointer callにも、checked ABIのpanic捕捉helperとは別の経路がある。これらの資料の存在を、全型・全targetのC ABI互換や全例外の回収の証拠にはしない。候補、同期先、検証条件は実行台帳のF467〜F469に記録する。

**ターゲット別照合（2026-12-02）。** Darwin arm64、Linux x64、Windows x64、Wasm32 Preview 2向けのCコンパイルで、`reml_string_t` の `length` が64 bit、offsetが8 byteであることを確認した。生成LLVM IRのReml関数では、先の3対象で `{ptr, i64}`、Wasm32で `{ptr, i32}` を使う。Wasm32で両表現をまたぐ公開呼出しの適合はF468で追跡する。 対照の範囲

### 2.8 runtime ABI adapter契約

runtimeのC ABI adapterは、入力の検証、成功・失敗の表現、handleの所有権を次の順で確認する。ここでいうchecked ABIは、検証結果をversion付きの結果へ包んで返す境界を指す。

**pointer / length入力。** raw pointerと長さの組は共通decoderを通し、検証してからsafe Rustへ渡す。

| 入力・条件 | 検証または扱い |
| --- | --- |
| raw pointer / length pair | null、負length、length変換、UTF-8 policyを検証する |
| `null + length 0` | 空の借用値として許可できる |
| `null + length > 0` | `runtime.abi.null_with_nonzero_length` で拒否する |
| 型付きpointer / length slice | 負長、null + nonzero、`usize`およびbyte長overflow、要素alignmentを検証してから借用する |

strict UTF-8とlegacy lossy UTF-8を、同じentry内で暗黙に切り替えてはならない。checked APIはpolicyを固定する。decoderが検査する条件と、呼出し側のpointer有効性・allocationの寿命という前提は分けて読む。[効果と Capabilityのraw pointer契約](../../../spec/control/effects.md)とも照合する。

legacy parse APIがerror envelopeを持たない場合に限り、既存のempty fallbackを互換動作として維持できる。この許可は、新規checked APIへ継承してはならない。

**panicとfeature不足。** recoverable C ABI entryではpanicを境界の外へ出さず、`runtime.abi.panic` へ変換する。返す情報にpanic payloadやpointer addressを含めてはならない。`panic=abort` profileはcatch可能性を保証しないため、配布profileのABI metadataへ明記する。共通panic方針の決定はDEC-03も参照する。

feature不足は `runtime.feature.unavailable` として扱い、checked APIでidentity / nullを計算成功に見せてはならない。`std.math` のchecked scalar ABIも、feature無効時には同じcodeを返す。binary互換用のlegacy symbolがidentity / nullを返す場合でも、その挙動をchecked APIの成功契約へ引き継いではならない。

**checked ABI v1の共通結果。** pointer結果と `F64` 結果を次の形で返す。

| 結果の種類 | 表現 |
| --- | --- |
| pointer | `{ abi_version: U32, status: U32, value: Ptr<Void>, error_code: StrRef }` |
| `F64` | `{ abi_version: U32, status: U32, value: F64, error_code: StrRef }` |

`status=0` だけが成功を表す。error時の `value` は利用してはならない。`error_code` はruntimeのstatic storageへの借用であり、foreign callerは解放してはならない。

**opaque handleと診断handle。** opaque handleはtype tagとABI versionを検証する。個別の契約には、`borrowed/owned`、`clone/retain`、`release/destroy`、`take` のいずれかを明記する。

diagnostics checked v1での所有権は、操作ごとに次のように定める。

| 操作 | 所有権の扱い |
| --- | --- |
| builder生成 | owned builderを返す |
| 属性更新 | builderをborrowする |
| emit | diagnosticをborrowする |
| finish | builderをtakeし、owned diagnosticを返す |

builderをfinishしない場合と、完成済みdiagnosticを使い終えた場合は、それぞれ対応するreleaseをちょうど1回呼ぶ。magic、ABI version、type kindの不一致は、handleを消費せずstable errorを返す。release成功後のpointer再利用は未定義である。

**iteratorの世代と所有権。** legacy iteratorのplain pointerでは、release / double release検出に必要な世代を表現できない。generation検出が必要なchecked iteratorは `{ pointer: Ptr<Void>, generation: U64 }` を返し、borrow / release時に同じgenerationを検証する。

- release済みは `runtime.abi.handle_released` とする。
- stale generationは `runtime.abi.handle_generation_mismatch` とする。
- 同一checked handleのborrowとreleaseを直列化し、release後のpointerを再参照してはならない。

checked iteratorのsnapshotは、格納する各Reml値も所有する。

| snapshotに値を格納する経路 | 所有権の扱い |
| --- | --- |
| borrowed iteratorから生成する | 各値をretainする |
| 新規計算値から生成する | 初期ownerをsnapshotへtransferする |
| snapshotをreleaseする | 全格納値をreleaseしてからhandle本体を破棄する |

checked math APIのscalar / 固定record計算は、入力iteratorをborrowする。rolling等が返す新規iteratorだけを、owned resultとしてcallerへ渡す。

**mathの固定長結果と可変長結果。** checked linear regressionは、次の固定C ABI recordを返す。

`{ abi_version: U32, status: U32, slope: F64, intercept: F64, r_squared: F64, error_code: StrRef }`

成功時にpointer ownerを含めず、error時の数値fieldは利用してはならない。可変長record / collection結果にこの型を流用せず、対応するowned handleとrelease契約を別途定義する。

checked histogramとquantilesの可変長結果は、generation付きowned iteratorで返す。

| 操作 | 結果iteratorの要素 |
| --- | --- |
| histogram | bucket / count / sum record |
| quantiles | point / value tuple |

各子値のownerは、親record / tupleを経てiteratorへtransferする。callerは結果iteratorを `reml_runtime_collections_iter_release_v1` でちょうど1回releaseする。入力iteratorはborrowであり、success / errorのどちらでもcalleeは消費しない。

**競合とpanic後の回復。** 同じchecked iteratorへのborrowとreleaseが競合した場合、borrow期間全体とreleaseを直列化する。releaseは進行中borrowの終了を待ち、その後でgenerationを再検証してownerを登録簿から外す。要素の解放は登録簿のロックを解除してから行うため、要素の解放処理は別のイテレータを解放できる。borrow中にsnapshotまたは要素refを解放してはならない。

borrow callbackのpanicでregistry mutexがpoisonされた場合、その呼出しは `runtime.abi.panic` として失敗する。callbackがowner mapを変更しない実装では、保持mapを回収しpoison状態をclearして、後続のcollect / releaseを継続してよい。map変更中にもunwind可能な処理を追加する場合は、この回復の許可を再評価する。

**native-only runtimeのfallback。** checked handle semanticsを実装しないnative-only runtimeでは、headerに公開するchecked symbolをweak fallbackとし、`runtime.feature.unavailable` を返す。legacy pointerを、version / type / generation検証済みのchecked successに見せてはならない。checked fallbackはlegacy実装objectから分離し、checked APIの利用だけで未公開legacy hookへのlink依存を生じさせてはならない。

> **実装との照合（2026-11-03）。** 共通decoder・panic sanitizer、診断handle、checked iterator、numeric結果、C header / fallbackは別々の実装箇所を持つ。入力長と有効性の前提はF470、take / releaseとpanic・競合・poisonの全終端はF471、feature / profileごとの実symbol解決とABI表現はF472で追補する。選定test定義や旧close記録を、今回の全entry・全targetの実行適合とは扱わない。実行台帳に根拠と残範囲を記録し、§2.7の例外境界との接続はF469も保持する。

## 3. `std.interop.c.types`

C ABIとRemlの型を対応付けるための語彙と問い合わせをまとめる。まず本節の責務と初期API範囲を確認し、[§3.3の基本契約](#33-基本契約)へ進む。DSL wrapperの型は[§3.4](#34-dsl-wrapper型)、enum / flagの公開表現は[§3.5](#35-enum--flag-の方針)で扱う。

### 3.1 位置付け

整数、浮動小数、opaque handle、nullable pointerなどの型対応を本節へ置く。型対応はABI安定性の基礎となるため、独立した責務として固定する。

外部境界の対象ターゲットや、型をメモリへ配置するときの条件は[§2.7](#27-abi-とデータレイアウト境界)と読み合わせる。ここでは型をどう対応付け、何を問い合わせるかを確認する。

### 3.2 初期 API 範囲

型を表す語彙、レイアウト情報、問い合わせ操作を示す。具体的な型と署名は§3.3以降で確認する。

| 役割 | 名前 |
| --- | --- |
| 型・分類の語彙 | `FfiType`, `Signedness`, `IntegerWidth`, `FloatWidth` |
| レイアウト情報 | `LayoutInfo` |
| 型を調べる操作 | `abi_size_of`, `abi_align_of`, `is_ffi_safe` |
| C の固定幅型名 | `int8_t`、`int16_t`、`int32_t`、`int64_t`、`uint8_t`、`uint16_t`、`uint32_t`、`uint64_t`、`c_float`、`c_double` |
| C の基本整数型 | `c_char`、`c_schar`、`c_uchar`、`c_short`、`c_ushort`、`c_int`、`c_uint`、`c_long`、`c_ulong`、`c_longlong`、`c_ulonglong` |
| C ABI のサイズとポインタ差分 | `size_t`、`ptrdiff_t` |

C の固定幅型名は `std.interop.c.types` から使う。`intN_t` と `uintN_t` は対応する `iN` と `uN` の透過エイリアス。`c_float` は `f32`、`c_double` は `f64` と同じ型である。外部署名の引数と戻り値には解決後の幅・符号・浮動小数点表現を使う。 [外部関数の ABI](../../../spec/boundaries/native-interop.md#45-ffi)

C の基本整数型は同じモジュールから導入する。たとえば `c_int` は C の `int`、`c_long` は C の `long`、`c_char` は C の plain `char` に対応する。型の同一性は C での型に対応し、物理表現が一致する場合も保つ。整数の幅、符号、整列は選んだ対象の既定の C ABI に従う。macOS arm64 と Linux x86-64 の `c_long` は64ビット、Windows x64 の MSVC ABI では32ビット。整数値との変換には `std.math.convert.try_into` を用い、対象の値域を検査する。初期の静的 C 呼び出しは、この3対象の LLVM AOT で基本整数型の引数と戻り値を扱う。 [対象の整数表現](../../../compiler/mir/src/c_scalar.rs) · 実装・実行記録

`size_t` と `ptrdiff_t` も同じモジュールから使う。どちらも用途別の型として同一性を持ち、一般整数との変換は値域を検査する。ソースの旧名 `CSize` と `CPtrDiff` は組み込み名として解決しない。同名の利用者定義はその宣言に従う。MIR は標準型に完全修飾名を使い、外部宣言の引数と戻り値を照合してから対象 C ABI の物理表現へ変換する。 [数値型とレイアウト型](../../../spec/values/values-and-types.md#a11-数値型identityとlayout型)

> **実装との照合（2026-11-03）。** `FfiType` は既決のoperation-generated opaque descriptorであり、Rust enumはその意味を扱う実装である。選定したinterop宣言・valueカタログ、frontend登録、FFI runtimeと生成referenceでは、残る補助型と問い合わせ3操作の対応を特定できていない。章の `std.interop.c.types` という区分と、現在の `FfiType` の登録先 `std.interop.c` も照合対象とする。一覧の削除や計画APIへの格下げを行わず、型の定義と参照先、公開名・登録・効果・実行経路を実行台帳のF473へ引き継ぐ。検索した範囲の観察を、全処理系での不存在や実行拒否の証明にはしない。

### 3.3 基本契約

```reml
type FfiType

type LayoutInfo = {
  size: int,
  align: MemorySize,
}

fn abi_size_of(ty: FfiType) -> Result<MemorySize, FfiTypeError>
fn abi_align_of(ty: FfiType) -> Result<MemorySize, FfiTypeError>
fn is_ffi_safe(ty: FfiType) -> bool
```

**宣言の読み方。** 上のコードは型と問い合わせ操作を示す宣言片である。3操作はいずれも `FfiType` を受け取り、結果は次のように分かれる。

| 操作 | 返す型 |
| --- | --- |
| `abi_size_of` | `Result<MemorySize, FfiTypeError>` |
| `abi_align_of` | `Result<MemorySize, FfiTypeError>` |
| `is_ffi_safe` | `bool` |

`LayoutInfo` の宣言は `size: int` と `align: MemorySize` を持つ。問い合わせの戻り型、size / alignmentの単位、`FfiTypeError` の定義と参照先はF473で照合する。型名や幅が似ていることを、暗黙の型変換や型同一性の根拠にはしない。`MemorySize` と型identityの共通契約は [1.2 型と推論](../../../spec/README.ja.md#値式型)を参照する。

**型対応の条件。** C境界での対応を、次のように定める。

| 対象 | 条件 |
| --- | --- |
| 固定幅整数とC基本型 | 両者の対応を定義する |
| nullable pointer | `Option` と機械的に同一視せず、境界で明示変換する |
| opaque handle | `Opaque<T>` などの不透明型で表し、内部構造を前提にしない |

**`FfiType` が保持する情報。** `FfiType` は、`auto_bind`、signature validator、diagnosticsの共通語彙である。操作によって生成するopaque descriptorとして、Void / Bool / fixed-width integer / float / pointer / const pointer / struct / enum / functionからなる再帰的なABI型グラフを情報保存する。

Rust enumやnative carrierの文字列・record layoutは、この公開型のidentityではない。descriptorの構築と情報保存の既決契約は[P13-024の判断](decisions/p13-024-interop-reopen-judgment.md)も参照する。

> **静的照合（2026-11-03）。** 型・問い合わせの登録と参照閉包はF473を継続する。MIR型ラベルからdescriptorへの変換、C型とReml型の幅、nullable / opaque値と型グラフの対応はF474で追跡する。Rustのpointer値が内部で `Option<usize>` を用いることや、選定した値照合helperがpointerの種類を確認することを、公開 `Option` のABI同一性やpointee型・寿命の検証完了にはしない。実行台帳に観察範囲と同期先を残し、新しい型shape・暗黙変換・安全性保証は選ばない。

### 3.4 DSL wrapper型

```reml
type FfiWrapSpec = {
  name: string,
  null_check: bool,
  ownership_mode: Option<Ownership>,
  error_map: Option<string>,
}

type FfiWrappedFn
```

上のコードは公開型の宣言片である。`FfiWrapSpec` は、利用者が構築できる読み取り専用のレコードであり、次の4フィールドを持つ。

| フィールド | 型 | 役割 |
| --- | --- | --- |
| `name` | `string` | ラッパー名 |
| `null_check` | `bool` | nullチェックを行うかの指定 |
| `ownership_mode` | `Option<Ownership>` | 公開する所有権モードの指定 |
| `error_map` | `Option<string>` | エラーマップ名の指定 |

`ownership_mode` が表すのは、[§4.3 所有権境界](#43-所有権境界)の公開3ケースだけである。allocator / destructor、null許容、失敗時の扱い、callbackを含む完全なMIR所有権契約は、runtime内部で正規化・補強する。公開レコードに完全契約のフィールドを追加するものではない。

`ownership` はRemlの予約語なので、公開フィールド名には用いない。この名前は、公開レコードからRust内部フィールドへ対応付けるadapterの側に限定する。

`FfiWrappedFn` は、`wrap` だけが生成する、内部表現を公開しない共有の呼び出し可能ハンドルである。保持する情報と解放規約を次に示す。

| 項目 | 契約 |
| --- | --- |
| 保持する情報 | raw function、正規化済みspec、MIR所有権契約グラフ |
| clone | 内包するownerをretainする |
| last drop | 内包するownerを一度だけreleaseする |

公開レコードと内部の強化契約、共有ハンドルの既決方針は、[P13-025の判断](decisions/p13-025-interop-reopen-judgment.md)も参照する。

> **静的照合（2026-11-03）。** Rustの公開spec adapterと所有権検査、nativeの初期non-pointer provider、過去のrecord copy / raw callのAOT証拠は、対象経路が異なる。いずれか一つを、完全契約の接続や全失敗経路のowner収支の証明にはしない。F475に経路ごとの検証・情報保存・解放規約の照合を残す。観察範囲と追補は実行台帳を参照する。

### 3.5 enum / flag の方針

enumとflagは、ABI上の表現とReml側の表現を区別して読む。

| 対象 | 表現の方針 |
| --- | --- |
| C enum | ABI上は整数型として扱う。Reml側では安全なwrapperを被せてよい |
| bitflag | 整数型と論理値セットの二重表現を許す。ただし、公開境界ではどちらを採るかを固定する |

不正な `repr` や幅の不一致（width mismatch）は、診断で `ffi.type.*` 系のコードへ正規化する。wrapperの利用許可や二重表現の許可を、公開境界での表現の未固定へ読み替えない。

> **静的照合（2026-11-03）。** 選定Rust実装には整数 `repr` とバリアントを保持する内部型がある。一方、選定した値照合helperはenum名を照合しており、それだけでは幅・値域やflagの公開表現、診断の正規化を確認できない。F476にこれらの接続を残し、`ffi.type.*` の規範を別のコードへ置き換えない。実行台帳に照合範囲と再訪条件を記録する。

## 4. `std.interop.c.memory`

本節は、外部メモリをFFI境界で扱うための公開契約を定める。まず対象と初期APIを確認し、[§4.3 所有権境界](#43-所有権境界)、[§4.4 安全性要件](#44-安全性要件)、[§4.5 診断・監査境界](#45-診断監査境界)の順に、操作に伴う責務を読む。

### 4.1 位置付け

`std.interop.c.memory` が扱うのは、外部メモリ（foreign memory）、所有権の移転（ownership transfer）、バッファのビュー（buffer view）、寿命の境界（lifetime boundary）の公開契約である。

検査を伴わないポインタ算術（unchecked pointer arithmetic）や逆参照（dereference）は、[`std.interop.c.raw`](#9-stdinteropcraw) に委譲する。所有権や寿命の契約を読む箇所と、raw操作の条件を確認する箇所を区別する。

### 4.2 初期 API 範囲

初期の対象は、次のAPIとバッファ方針である。API名の一覧と、個々の操作に適用する所有権・寿命の条件を分けて読む。

| 項目 | 対象 |
| --- | --- |
| メモリの確保・解放 | `alloc`, `free` |
| 借用・所有権の移転 | `borrow_ptr`, `take_ownership`, `release_ownership` |
| バッファのpin方針 | pinned / unpinned buffer |

借用境界を越えて所有権を移さないこと、解放責務の移転、C側への所有権の返却は、[§4.3](#43-所有権境界)で確認する。pin方針を、公開`Ownership`のケースを増やす規則としては扱わない。

> **静的照合（2026-11-03）。** 選定したcatalog・FE登録・生成リファレンスでは、上の5操作の公開名と提供経路の対応を特定できていない。`ForeignPtr`、resource側の所有権操作、raw tokenの寿命管理、内部bridgeの`Pinned`は、それぞれ境界が異なるため、同名APIや公開pin契約の実装と自動的に同一視しない。F477に完全署名・効果・所有権・pin方針と提供範囲の照合を残す。実行台帳に追補先を記録し、APIの削除・別名化や未検証経路の対応昇格は行わない。

### 4.3 所有権境界

次のコードは、所有権境界で用いる型と操作の契約を示す宣言片である。公開型と効果の共通規則は、[1.2 型と推論](../../../spec/README.ja.md#値式型)と[効果と安全性](../../../spec/control/effects.md)を参照する。

```reml
opaque type ForeignPtr<T>

type ForeignBuffer = {
  span: Span<u8>,
  release: Option<FnPtr<(VoidPtr,), ()>>,
  ownership: Ownership,
}

enum Ownership = Borrowed | Owned | Transferred

fn wrap_foreign_ptr<T>(raw: Ptr<T>, layout: Option<Layout>) -> Result<ForeignPtr<T>, FfiError>      // `effect {unsafe}`
fn borrow_span<T>(raw: Ptr<T>, len: MemorySize) -> Result<Span<T>, FfiError>                               // `effect {unsafe}`
fn acquire_mut_span<T>(raw: MutPtr<T>, len: MemorySize) -> Result<Span<T>, FfiError>                       // `effect {unsafe}`
fn release_foreign_ptr<T>(ptr: ForeignPtr<T>) -> Result<(), FfiError>                                 // `effect {unsafe, memory}`
fn transfer_buffer(buffer: ForeignBuffer, release: FnPtr<(VoidPtr,), ()>) -> Result<(), FfiError>    // `effect {unsafe, memory}`
```

**操作の結果と効果。** 上の5操作の結果型と効果を、次のように対応付ける。表の効果は宣言片のコメントに記したものを再掲している。

| 操作 | 結果型 | 効果 |
| --- | --- | --- |
| `wrap_foreign_ptr` | `Result<ForeignPtr<T>, FfiError>` | `unsafe` |
| `borrow_span` | `Result<Span<T>, FfiError>` | `unsafe` |
| `acquire_mut_span` | `Result<Span<T>, FfiError>` | `unsafe` |
| `release_foreign_ptr` | `Result<(), FfiError>` | `unsafe`, `memory` |
| `transfer_buffer` | `Result<(), FfiError>` | `unsafe`, `memory` |

**借用と所有権移転の責務。** [§4.2の初期API](#42-初期-api-範囲)は、所有権について次の境界を持つ。

| 操作 | 責務 |
| --- | --- |
| `borrow_ptr` | 借用境界を越えて所有権を移さない |
| `take_ownership` | 解放責務の移転を明示する |
| `release_ownership` | C側へ所有権を返す |

**外部メモリを保持する型。** `ForeignPtr<T>` は、内部表現を公開しない型記述子（opaque descriptor）である。raw address、allocator / layout情報、release trampolineを、runtimeのowner内に一体で保持する。公開フィールドから未検証のaddressや解放規約を作り上げてはならない。生成・移譲は、監査済みproviderを経由する。

`ForeignBuffer` は、`Span<U8>`、release handler、所有権モードを束ねた標準表現である。

**公開`Ownership`。** 公開型は、次の明示的なタグを持つclosed sumである。

| ケース | タグ |
| --- | --- |
| `Borrowed` | `0` |
| `Owned` | `1` |
| `Transferred` | `2` |

bridge監査用の内部型が持つ `Pinned` は、この公開型に含めない。

> **静的照合（2026-11-03）。** 選定catalog・FE登録・生成リファレンスでは、`ForeignPtr` のopaque登録を確認した。一方、本節の5操作と `ForeignBuffer` の完全な型・提供経路の対応はF478で追跡する。`Span` の型identity、`MemorySize` の単位、`Layout` / `FnPtr` / `VoidPtr`、フィールドの綴りと解放規約も同じ課題で照合する。内部bridgeの返却監査名やresource / DSL / nativeのowner管理があることだけを、本節の全操作・全終端の実証にはしない。実行台帳に根拠と同期先を残し、未決の型・別名・安全性保証は選ばない。

### 4.4 安全性要件

二重解放（double free）、解放後の使用（use-after-free）、無効な参照先を指すポインタ（dangling pointer）を避ける責務を明記する。allocatorの不一致が起きる経路は、監査対象とする。

外部との値の受け渡しでは、[§4.3の所有権境界](#43-所有権境界)に加え、移譲方向ごとに次の条件を適用する。

| 方向 | 受け渡し時の条件 | 保持・解放の条件 |
| --- | --- | --- |
| Reml → C | 参照カウント型なら、`inc_ref` 相当の保持規約を満たしたうえで外部へ渡す | ホストが保有を終えたら、`release` handlerか専用の `reml_release_*` wrapperを呼ぶ |
| C / C++ → Reml | ポインタは既定で `Ownership.Borrowed` とみなす | 呼び出し中のみ有効な借用として扱う。恒常保持する場合だけ `Ownership.Transferred` を明示する |

leakが `UnsafeErrorKind.MemoryLeak` に由来していても、公開面では [`FfiErrorKind.CallFailed`](#24-ffierror) に昇格して返してよい。これは昇格を許す規則であり、すべての `MemoryLeak` を一律に変換する義務へは読み替えない。

> **静的照合（2026-11-03）。** 内部bridgeの参照カウント管理、raw registryの寿命管理、DSL / nativeのowner管理は、それぞれ対象が異なる。`MemoryLeak` の内部使用にはhandle枯渇やowner確保失敗も含まれ、実際の未解放メモリを観測したという意味にはしない。F479に移譲方向・保持/解放・診断への射影を経路別に照合する課題を残す。実行台帳の範囲を超えて、公開操作の全終端を検証済みにはしない。

### 4.5 診断・監査境界

**診断。** 所有権違反、allocator不一致、未解放bufferは、診断側で `ffi.call.failed` またはwrapper固有コードへ正規化する。

**監査情報。** 監査ログでは、最低限次の5キーを残せるようにする。「残せるようにする」という要件を、すべてのイベントで各キーの出力が実証済みであるという説明と混同しない。

| キー | 対応する情報 |
| --- | --- |
| `ffi.call.status` | 呼び出しの状態 |
| `ffi.ownership.mode` | 所有権モード |
| `ffi.release.handler` | 解放ハンドラ |
| `ffi.layout` | メモリレイアウト |
| `ffi.buffer.len` | バッファ長 |

**所有権移転の追跡。** `transfer_buffer` はcapability registryのmemory監査フックと接続する。境界を越える所有権移転を `audit_id` と紐づけて追跡できるようにする。

> **静的照合（2026-11-03）。** 選定DSLは `ffi` と `ffi.wrapper` のメタデータを、内部bridgeは `bridge.*` の情報を生成する。これらから上の5キーへの射影と利用側までの情報保存、memory監査フックと `transfer_buffer` / `audit_id` の接続はF480で追跡する。memoryのdescriptor・metadataや監査IDを保持する型が存在することだけを、接続・送出・追跡の実証にはしない。実行台帳に同期先と再訪条件を残す。

## 5. `std.interop.c.string`

本節は、C文字列を扱うFFI境界の契約を定める。初期APIの範囲を確認してから、[§5.3 文字列境界の契約](#53-文字列境界の契約)で型・変換・検証の条件を、[§5.4 診断・監査境界](#54-診断監査境界)で失敗の報告と監査を読む。

### 5.1 位置付け

`std.interop.c.string` は、UTF-8 の `string` と NUL 終端の C 文字列の境界を扱う。Unicode の正規化、書式設定、その他の文字コードからの変換は [`std.text.*`](../text/reference.md) を参照する。

### 5.2 初期 API 範囲

| 操作 | 入力 | 結果 |
| --- | --- | --- |
| `to_c_string` | `string` | `Result<CString, CStringError>` |
| `append` | `CString` と `string` | `Result<CString, CStringError>` |
| `with_view<T>` | `CString` と `(CStrView) -> T` | `Result<T, CStringError>` |
| `with_c_string<T>` | `string` と `(CStrView) -> T` | `Result<T, CStringError>` |
| `with_chars<T>` | `[c_char]`、初期化済み要素数 `size_t`、`(CStrView) -> T` | `Result<T, CStringError>` |
| `with_raw_view<T>` | `Ptr<u8>`、初期化済みバイト数 `size_t`、`(CStrView) -> T` | `Result<T, CStringError>`。呼び出しには `unsafe` が必要 |
| `from_c_string` | `CStrView` | `Result<string, CStringError>` |
| `validate_nul_terminated` | `CStrView` | `Result<(), CStringError>` |
| `with_output` | 容量 `size_t` と `(COutputBuffer, size_t) -> Result<size_t, COutputError>` | `Result<CString, COutputError>`。呼び出しには `unsafe` が必要 |
| `with_edit` | `CString`、容量 `size_t`、`(COutputBuffer, size_t) -> Result<size_t, COutputError>` | `Result<CString, COutputError>`。呼び出しには `unsafe` が必要 |

`CString` と `CStrView` は不透明型で、このモジュールから明示的に取り込む。`size_t` と `c_char` は [`std.interop.c.types`](#3-stdinteropctypes)、バッファ型と出力エラー型は `std.interop.c.memory` から取り込む。実行経路は LLVM AOT を選定し、macOS arm64 で実行対照を行う。 実行記録

### 5.3 文字列境界の契約

`CString` は終端を含むバイト列を所有する。`to_c_string` は UTF-8 のバイト列をコピーして末尾に NUL を加える。空の `string` は NUL １バイトを所有する。埋め込み NUL を拒否する。`append` は所有文字列の末尾へ UTF-8 の接尾辞を加えた新しい `CString` を返す。貸し出し中の領域は読み取り専用のまま保持する。所有値は最後の所有参照の解放時に破棄される。

`with_view` は所有値をコールバックの復帰まで保持し、`with_c_string` は UTF-8 文字列を変換して同じスコープ付きの借用を行う。ビューの長さは終端を除くバイト数で、範囲は終端までを含む。`with_chars` は固定長の文字配列を渡せる。`with_raw_view` は、指定した範囲全体が同一の生存中の割り当ての初期化済み区間に含まれるか検査する。両操作は指定範囲内の最初の NUL までをコピーして貸し出す。利用できる区間の長さがゼロ、または区間内に NUL が見つからないときは `MissingTerminator` を返す。

ビューは貸し出しを行ったスレッドのコールバック内で有効である。`from_c_string` は厳密な UTF-8 検証を行い、復帰後も利用できる `string` へコピーする。別スレッドまたはスコープ外でビューを検査・コピーすると `ExpiredView` を返す。`extern "C"` の `CStrView` 引数は `const char *` で、非 NULL・読み取り専用・呼び出し中の借用を導く。実行時の `ffi` 権限とビューの有効性を C に入る前に確認する。C 側は呼び出しが復帰した後にアドレスを保持することを契約で禁止する。 [C の外部借用](../../../spec/boundaries/native-interop.md#45-ffi) · [C 文字列の対照](../../../spec/boundaries/cases/ffi/c-string.reml)

`CStringError` は `InteriorNul`、`InvalidUtf8`、`MissingTerminator`、`ExpiredView`、`Capacity`、`InvalidRange` を持つ。変換、追記、ビュー生成は、検査を通過した値を `Ok` に入れて返す。

`c"label"` は `CStrView` 型のリテラルで、通常の文字列エスケープを使える。埋め込み NUL はコンパイル時に診断する。補間は行わず、波括弧をそのまま格納する。C の外部呼び出しに直接渡せる。リテラルは `with_view` の貸し出しスコープに依存せず、Reml の値が文字列を保持する。

#### C の出力先

`std.interop.c.memory.with_output` は、要求容量の作業領域とその容量をコールバックへ渡す。`extern "C"` の `COutputBuffer` 引数に `@ownership(parameter: "…", mode: "borrowed", length: "…", unit: "bytes")` を付けると、対応する `size_t` を容量として照合し、その呼び出し中だけ書き込み用アドレスに変換する。貸し出しは一つの作業領域につき一回で、スコープ終了後に失効する。コールバックは C 側の成功条件と初期化の契約を満たしたとき、初期化した長さを `Ok` に入れて返す。実長が C に渡した容量を超えていないとき、先頭の実長バイトを `bytes` として返す。`Err` を返した場合、作業領域の内容は公開しない。

文字列用の `with_output` と `with_edit` では、コールバックの実長は NUL を除くバイト数とする。実長が容量未満であり、実長位置の NUL と手前の UTF-8 を確認して新しい `CString` を返す。`with_edit` は元の所有文字列を作業領域にコピーする。`COutputError` は容量不足、実長の違反、外部呼び出しの失敗、終端の違反、UTF-8 の違反を表す。 [出力の Reml 対照](../../../spec/boundaries/cases/ffi/c-output.reml) · [zlib の出力契約](https://www.zlib.net/manual.html#Utility)

### 5.4 診断・監査境界

文字列境界の失敗を表す診断コードと、監査に記録するイベント名を分けて読む。

| 用途 | 名前 | 契約 |
| --- | --- | --- |
| 診断 | `ffi.string.*` 系のコード | 変換失敗と検証失敗（validation failure）を正規化する |
| 監査 | `ffi.string.convert`、`ffi.string.validate` | 安定イベントとして扱う |

監査の詳細キーは [`std.system.audit`](../system/reference.md#62-監査キー命名方針)を参照する。[同章§14](../system/reference.md#14-stdsystemaudit-差分ffi-監査テンプレート)のFFI監査テンプレートも読み合わせる。診断コードと監査イベントの名前が似ていても、同じ格納先や値を持つとはみなさない。

**実装との照合事項**: §5.3の`CStringError`から診断コード・重大度・付随情報への変換、2つの安定イベントの生成から正準metadataへの写像・送出・収集先までの接続は、実行台帳F483で追跡する。一般のFFI呼出監査や任意ラベルを保持する内部イベント型の存在だけを、文字列固有の経路の実証とはしない。

## 6. `std.interop.c.function`

本節は、C関数境界の宣言とABI呼出契約をまとめる。初期範囲は[§6.2](#62-初期-api-範囲)、呼出規約は[§6.3](#63-呼出規約)、コールバックと結果の正規化は[§6.4](#64-callback-と-trampoline)・[§6.5](#65-wrapper-と戻り値正規化)、監査対象は[§6.6](#66-監査対象)を参照する。

### 6.1 位置付け

本節とruntimeは、次のように責務を分ける。

| 担当 | 定めること |
| --- | --- |
| `std.interop.c.function` | `extern`宣言、呼出規約、コールバック、エラー変換。ABI呼出そのものの契約を保持する |
| `std.system.runtime` | 実行可否を判断するgate |

利用可否とStageの検証は、[`std.system` §25](../system/reference.md#25-stdsystemruntime-platform--interop-との接続)を読み合わせる。gateの通過と、対象環境でのABI適合・実行結果の確認は別々に照合する。公開APIから許可経路までの接続はF459、targetとABIの対応はF467、例外・panicの境界はF469で追跡する（実行台帳）。

### 6.2 初期 API 範囲

初期範囲は次の4項目である。宣言・橋渡し・結果変換・監査情報を分けて確認する。

| 項目 | 確認先 |
| --- | --- |
| `extern "C" fn` | [§6.3の呼出規約](#63-呼出規約) |
| callback trampoline | [§6.4のコールバック境界](#64-callback-と-trampoline) |
| `errno` / return codeの`Result`変換 | [§6.5の戻り値正規化](#65-wrapper-と戻り値正規化) |
| 呼出境界を監査するmetadata | [§6.6の監査対象](#66-監査対象) |

### 6.3 呼出規約

次は、呼出規約の解決とライブラリの接続・ABI調整に関する宣言断片である。

```reml
type PlatformInfo
type LibraryMetadata
type LibraryHandle
type ForeignFunction

enum CallingConvention = C | StdCall | FastCall | SysV | WasmSystemV | Custom(string)

fn resolve_calling_convention(target: PlatformInfo, foreign: LibraryMetadata) -> Result<CallingConvention, FfiError> // `effect {runtime}`
fn link_foreign_library(path: Path, target: PlatformInfo) -> Result<LibraryHandle, FfiError>                           // `effect {ffi}`
fn with_abi_adaptation(fn_ptr: ForeignFunction, conv: CallingConvention) -> Result<ForeignFunction, FfiError>         // `effect {ffi, unsafe}`
```

`extern "C"` は既定のC呼出規約を示す。callback trampolineはRemlクロージャとC関数ポインタを橋渡しし、`errno`やreturn codeは`Result`へ正規化する標準パターンを持つ。各境界の詳細は§6.4・§6.5を参照する。

1つの C 関数を違う型で使うときは、宣言ごとに Reml 側の名前を変え、`@link_name` に同じ名前を書く。型ごとに正しいレジスタで値を受け渡す。型の食い違いは警告しないため、C 側が受け付ける型かは呼び出し側が確かめる。 [規則](../../../spec/boundaries/native-interop.md#外部関数の宣言extern)

```reml
extern "C" {
  @link_name("labs") fn abs_signed(value: i64) -> i64;
  @link_name("labs") fn abs_unsigned(value: i64) -> u64;
}
```

OS のライブラリにある関数を使うときは、`extern` の前に `@link` を書く。macOS のフレームワークは `framework`、それ以外は `library` で指定する。使う側のプロジェクトに設定は要らない。 [規則](../../../spec/boundaries/native-interop.md#外部関数の宣言extern)

```reml
@link(framework: "AudioToolbox")
extern "C" {
  fn AudioComponentCount(description: Option<CPtr<u8>>) -> u32;
}
```

Reml の固定長配列 `[T; N]` と、読み取り借用・書き込み借用のスライス `&[T]`・`&write [T]` は、現行の C 外部宣言で引数・戻り値に直接指定できない。型検査は `ffi.contract.sequence_layout_required` を返す。C 側がポインタと長さを取る場合は、C 宣言と一致する明示的なポインタ型・整数幅を使い、所有者と呼び出し中の借用を FFI 契約で指定する。

`FnPtr<Args, Ret>` を使い、Reml から C のコードアドレスを間接呼び出しできる。署名には固定幅スカラーと C ポインタを使える。コードアドレスは、条件を満たす extern 宣言の参照、C の戻り値、または Reml の関数の名前から取得する。対応する C 関数へ引数として渡すこともできる。Reml の関数を C の比較関数などとして渡す例を次に示す。

```reml
extern "C" {
  fn qsort(base: CMutPtr<i64>, count: u64, size: u64, compare: FnPtr<(CPtr<i64>, CPtr<i64>), i32>);
}
fn ascending(a: CPtr<i64>, b: CPtr<i64>) -> i32 = unsafe {
  let x = C.load_unchecked(a)
  let y = C.load_unchecked(b)
  if x < y { -1 as i32 } else if x > y { 1 as i32 } else { 0 as i32 }
}
fn sort(values: CMutPtr<i64>, count: u64) -> () = unsafe qsort(values, count, 8, ascending)
```

関数ポインタは、C ポインタと同じように `struct` のフィールド、C のメモリ、レコードやリスト、クロージャの捕捉に置ける。`Option<FnPtr<Args, Ret>>` は NULL を許す関数ポインタで、`None` が NULL を表す。

```reml
struct Hooks { call: FnPtr<(i64,), i64>, finish: Option<FnPtr<(i64,), i64>> }
fn twice(value: i64) -> i64 = value * 2
fn finish(hooks: Hooks, value: i64) -> i64 = match hooks.finish with
  | Some(call) -> unsafe call(value)
  | .None -> value
let hooks = Hooks { call: twice, finish: None }
```

選定済みの署名、`unsafe` と `ffi` の要件、NULL の扱いは [1.9 §4.5](../../../spec/boundaries/native-interop.md#45-ffi) を参照する。

| 操作 | 宣言上の役割・結果 | 効果 |
| --- | --- | --- |
| `resolve_calling_convention` | 利用可能なABIを決定し、`Result<CallingConvention, FfiError>`を返す | `runtime` |
| `link_foreign_library` | `Path`と対象情報を受け、`Result<LibraryHandle, FfiError>`を返す | `ffi` |
| `with_abi_adaptation` | 関数と呼出規約を受け、`Result<ForeignFunction, FfiError>`を返す | `ffi`, `unsafe` |

`resolve_calling_convention`は、`RunConfig.extensions["target"]`とruntimeの`platform_info()`を突き合わせる。その際、`preferred_convention`を尊重しつつ利用可能なABIを決定する。既定候補は次のとおりであり、未対応なら`FfiErrorKind.UnsupportedPlatform`を返す。

| 対象 | 既定候補 |
| --- | --- |
| Windows x64 | `StdCall` |
| Unix系 | `SysV` |
| WASMターゲット | `WasmSystemV` |

`with_abi_adaptation`は、必要に応じてshimを挿入し、レジスタ配置やスタック整列を調整する。

**実装との照合事項**: 3操作の公開名・完全署名、`PlatformInfo`などの型、target設定とruntime情報の照合からshim・実呼出へ至る経路はF484で追跡する。既定候補の列挙と、各engine・targetで実行できることは区別する。対象とABIの対応はF467、診断への変換はF463も読み合わせる（実行台帳）。

### 6.4 callback と trampoline

次は、コールバックの登録と解放に関する宣言断片である。

```reml
type CallbackHandle<Args, Ret>

fn bind_fn_ptr<Args, Ret>(f: fn(Args) -> Ret, sig: FfiFnSig, on_failure: Ret) -> Result<CallbackHandle<Args, Ret>, FfiError> // `effect {ffi, unsafe}`
fn free_callback<Args, Ret>(handle: CallbackHandle<Args, Ret>) -> Result<(), FfiError>                            // `effect {ffi, unsafe}`
```

| 操作 | 入力と結果 | 効果 |
| --- | --- | --- |
| `bind_fn_ptr` | 関数、`FfiFnSig`、失敗時にCへ返す `on_failure` を受け、`Result<CallbackHandle<Args, Ret>, FfiError>` を返す | `ffi`, `unsafe` |
| `free_callback` | `CallbackHandle<Args, Ret>`を受け、`Result<(), FfiError>`を返す | `ffi`, `unsafe` |

callback trampolineは、RemlクロージャをABI検証済みの関数ポインタへ変換する。コールバックからpanicや未処理例外を外側へ伝播させてはならない。これらは`CallFailed`へ変換し、監査ログに残す。

macOS と GNU 系 Linux の x86-64・arm64 の LLVM、QBE、Cranelift AOT は、libffi のクロージャ API を使って固定引数の C コールバックを登録できる。macOS のランタイムは SDK の libffi ヘッダーと OS の `/usr/lib/libffi.dylib` を使う。Linux のランタイムにはビルド時に libffi のヘッダー、実行時に `libffi.so.8` が必要となる。`bind_fn_ptr` は Reml の関数型と `FfiFnSig` の引数、戻り値、可変長指定を照合し、成功時にクロージャを保持する `CallbackHandle<Args, Ret>` を返す。登録と解放は `unsafe { ... }` 内で行い、`ffi` 効果を伴う。

同期的にコールバックを呼び出す C 関数は、`extern "C"` の引数に `CallbackHandle<Args, Ret>` を指定する。その引数はC側では関数ポインタになる。宣言の戻り値 `R` はCの戻り値型を表し、Remlでの呼び出し式は `Result<R, FfiError>` を返す。Cの戻り値が `void` のときは `Result<(), FfiError>` になる。実行中の呼び出しがアドレスを借用し、Cから戻った時点で借用が終了する。C側は登録元のスレッドで、借用中にコールバックを実行する。ハンドルのコピーは同じ登録状態を共有する。`free_callback` は解放自体の成否を返し、借用中の解放と解放済みのハンドルの再解放を拒否する。

コールバックが `panic` した場合、Reml は内部の `defer` を実行し、外側の `panic` 状態を復元する。C側には登録時に指定された `on_failure` を返す。CのAPIが中断値を定める場合はその値を、定めない場合はCが処理を続ける際に使う代替値を指定する。例えば `1` で中断する進捗コールバックには `1` を指定する。`void` のコールバックは `std.interop.c.dsl.void` を戻り値のABI型に使い、`on_failure` には `()` を指定する。通常復帰で返した `0` は通常の結果として扱う。失敗時には監査イベント `ffi.callback.call_failed` を記録する。

Remlはコールバックの失敗を現在の同期C呼び出しに記録する。C関数が成功値を返しても、その呼び出しは `kind` が `FfiErrorKind.CallFailed` の `Err` を返す。入れ子の呼び出しで生じた失敗は、その入れ子の呼び出しで返す。同じ登録を後の呼び出しに使うときは、新しい呼び出しの成否を返す。

**型名の同期**: 旧署名の`sig: FfiSignature`は、[P13-024の既決事項](decisions/p13-024-interop-reopen-judgment.md)に従って`sig: FfiFnSig`へ同期した。`FfiFnSig`は`fn_sig`が生成し、引数・返値・可変長引数の情報を保持するopaqueな署名記述子である。旧名の記載を、別の公開型や利用者によるraw record構築の許可とはみなさない。

macOS arm64 の LLVM AOT では、同じスレッドで動く C のイベントループに引数なし・戻り値なしのコールバックを登録できる。

```reml
extern "C" {
  @ownership(parameter: "callback", mode: "borrowed", lifetime: "registration")
  fn register_timer(callback: CallbackHandle<(), ()>, index: i32) -> i32;
}
```

Reml での呼び出し式の型は `Result<i32, FfiError>`。C アダプターの対応する引数は `void *` の不透明なトークンで、C アダプターが登録に成功して `reml_retained_callback_accept_v1` を呼んだ時点で保持が確定する。受理されないトークンは登録関数からの復帰時に失効する。受理済みの登録は元の `CallbackHandle` を `free_callback` で解放した後もクロージャを保持する。

イベントループは登録したスレッドで `reml_retained_callback_invoke_v1` にトークンを渡す。終了要求は新しい通知を止める。実行中の通知が復帰した時点で C 側の登録解除に進み、C が終了を確認したら `reml_retained_callback_closed_v1` を一度呼ぶ。解除に失敗した間はトークンがクロージャを保持する。コールバックの `panic` は C 側へ伝播せず、通知の失敗と終了要求を C アダプターへ伝える。 [C アダプターのヘッダー](../../../runtime/native/include/reml_retained_callback.h) · [libuv の対照](../../../spec/boundaries/cases/ffi/retained-callback.c)

同期呼び出しの他の対象と例外境界は F485・F469 で追跡する。 実行台帳

### 6.5 wrapper と戻り値正規化

次は、foreign関数の取得・呼出し・結果の復号に関する宣言断片である。

```reml
fn foreign_fn(lib: string, name: string, signature: string) -> ForeignFunction
fn call_foreign(fn_ptr: ForeignFunction, args: FfiArgs) -> Result<FfiValue, FfiError>
fn decode_result<T>(raw: FfiValue) -> Result<T, FfiError>
```

| 操作 | 宣言上の入力 | 結果 |
| --- | --- | --- |
| `foreign_fn` | `lib`、`name`、`signature`（いずれも`string`） | `ForeignFunction` |
| `call_foreign` | `ForeignFunction`と`FfiArgs` | `Result<FfiValue, FfiError>` |
| `decode_result<T>` | `FfiValue` | `Result<T, FfiError>` |

`errno`、return code、null returnは、高水準wrapperで`Result`へ正規化する。`NullReturn`、`InvalidArgument`、`OwnershipViolation`は、wrapper層で検出して返してよい。この列挙は、wrapperによる検出と返却を許可するものである。

**実装との照合事項**: 3操作の公開名・完全署名、`FfiArgs` / `FfiValue`と結果型の接続、`errno`や返却値をどの条件で成功・失敗へ写すかはF486で追跡する（実行台帳）。`foreign_fn`の宣言は直接`ForeignFunction`を返すため、取得時の失敗の扱いもここから推測しない。既存の型付きDSL wrapperの検証と、上記3操作の公開契約への接続は分けて確認する。

### 6.6 監査対象

監査で扱う情報と、条件付きで併記する情報を分けて読む。

| 対象・条件 | 情報 | 契約 |
| --- | --- | --- |
| 呼出しの内容 | ライブラリ名、シンボル名、引数型、戻り値型、所有権移転 | 監査metadataへ残せるようにする |
| `ffi.call`監査 | `library`, `symbol`, `effect_flags`, `status`, `latency_ns` | 少なくともこれらを収集対象とする |
| `status = "stubbed"`の場合 | 効果ハンドラまたはsandboxを経由した呼出しであることとstage情報 | その呼出経路を示し、stage情報も併記する |

最後の行は、`status`が`"stubbed"`である場合の意味と併記情報を定める。ハンドラを使ったことから`status`をどう選ぶかは、この条件だけでは定まらない。

共通テンプレート・metadataの格納先と命名は[§2.6](#26-監査テンプレート境界)および[`std.system` §14](../system/reference.md#14-stdsystemaudit-差分ffi-監査テンプレート)を読み合わせる。

**実装との照合事項**: 収集対象から各producerの記録項目への対応、`latency_ns`の計測、`stubbed`とstageの意味・格納先、所有権情報の転写から送出・収集先までの接続はF487で追跡する（実行台帳）。監査metadataを構築することと、必要な情報を保持して送出・収集できることを分けて確認する。

## 7. `std.interop.c.struct`

本節は、C境界で使う構造体の表現とレイアウトを扱う。型と配置の契約は[§7.3](#73-レイアウト契約)、unionやpacked structの扱いは[§7.4](#74-設計補足)を参照する。

### 7.1 位置付け

C 構造体の宣言には言語の `struct` を使う。配置記述はフィールドの宣言順、パディング、アラインメントを表す。 [構造体の宣言](../../../spec/boundaries/native-interop.md#c-互換構造体の宣言struct)

### 7.2 初期 API 範囲

初期 API は `std.interop.c.struct.repr_c` と `std.interop.c.struct.validate_layout` の完全修飾呼び出しを提供する。配置記述には §7.3 に示す構造レコードを使う。`UnionLayout` は union の追加仕様で扱う。

### 7.3 レイアウト契約

`struct` のフィールドには固定幅整数 `i8`〜`i64`・`u8`〜`u64`、対象 ABI が対応する `f32`・`f64` と C 基本整数型、別の `struct`、対応する型を要素とする正の固定長配列を使える。C の `_Bool` が１バイトの対象では `bool` を使える。C から読むときは `0` と `1` を受理する。透過エイリアスは展開して検査し、対応するスカラーを基底とする `new` 型はその配置を使う。`DeviceId` と `OpenFlags` のような別々の `new` 型は型検査で区別される。`CPtr<T>` と `CMutPtr<T>` は対象 C ABI のポインタのサイズとアラインメントで配置する。ポインタの参照先はインライン配置に含めない。検査付きの `Ptr<T>` / `MutPtr<T>`、参照、文字列、構造レコード、Reml の列挙、再帰するインライン配置は診断する。 [配置と呼出規約の対照](../../../spec/boundaries/cases/ffi/device-c-types.reml)

bindgen が取り込む C の `enum` は、対象 Clang が選んだ互換整数型を基底とする `new` 型で表現する。列挙定数は生成された関数で作成でき、定数一覧にない整数値も同じ表現で往復する。`union`、ビットフィールド、柔軟配列メンバーの初回範囲は C アクセサーを使う。タグ付き `union` ではタグを検査してからメンバーを読み、ビットフィールドの setter は代入前に値域を検査する。柔軟配列メンバーのコピーでは `offsetof` から先頭を得て、`sizeof` と実割り当て長、初期化済み長を照合する。 [C アクセサーの対照](../../../spec/boundaries/cases/ffi/c-accessors.c)

各フィールドを宣言順に置く。フィールドの位置は、前のフィールドの末尾を自身のアラインメントの倍数に切り上げたバイト位置とする。構造体全体のアラインメントはフィールドの最大値とし、最後の末尾をその倍数に切り上げてサイズを求める。固定長配列は要素の C ABI サイズを間隔として、内容を連続して配置する。

コンパイル時の問い合わせには `type(MemoryLayout<S>).size`、`.alignment`、`.stride`、`.offset_of("field")` を使う。macOS arm64 の LLVM AOT では、`addr_of` で得た `Ptr<S>` を呼び出し中だけ読み取る C 関数に渡せる。Clang の配置検査と C で全フィールドを読む試験入力を参照できる。 [Reml の借用例](../../../spec/boundaries/cases/ffi/borrow.reml) · [C 側の対照](../../../spec/boundaries/cases/ffi/borrow.c)

配置の取得と照合には、対象の型を指定する構造体値を渡す。第1引数の式は一度評価し、その値のフィールドの内容は配置に影響しない。`repr_c` は選択した対象の配置を返す。`validate_layout` は対象の型と観測した配置の名前、サイズ、アラインメント、フィールド名・型・位置・順序を照合する。一致すれば `Ok(())` を返し、一致しなければ `Err` に理由を格納する。MIR と LLVM AOT は `MemoryLayout<S>` の問い合わせと同じ配置計算を使う。

```reml
type alias StructField = {
  name: string,
  ty: string,
  offset: MemoryOffset,
}

type alias StructLayout = {
  name: string,
  size: MemorySize,
  align: MemorySize,
  fields: List<StructField>,
}

type alias StructLayoutError = string
```

上の型エイリアスは署名の説明に使用する。必要に応じて利用側でも宣言できる。`std.interop.c.struct.repr_c(value)` は `StructLayout` を返す。`std.interop.c.struct.validate_layout(value, observed)` は `Result<(), StructLayoutError>` を返す。`name` は宣言を識別する型名、`ty` は透過エイリアス展開後のフィールド型を表す。サイズ・アラインメント・フィールド位置の単位はバイトで、フィールドは宣言順で並ぶ。 [配置記述と照合の実行例](../../../spec/boundaries/cases/layout/layout_api.reml)

配置と互換性には、次の規則を適用する。

| 対象・条件 | 規則 |
| --- | --- |
| C 互換の `struct` | 宣言順と対象 ABI の自然アラインメントを使う |
| padding | 存在を前提とする。未初期化paddingを意味のある値として読んではならない |
| versioned ABIが必要な構造体 | 先頭互換またはサイズ明示のどちらかを採る |
| target差分がある場合 | 公開面は`StructLayout`のvalidatorを通して説明する |

**契約の確認事項**: `size: MemorySize`、`align: MemorySize`、`offset: MemoryOffset`の単位・範囲・変換と、`StructLayoutError`の定義、validatorの検査内容はF489で追跡する。`MemorySize` / `MemoryOffset`は[A.1](../../../spec/values/values-and-types.md#a1-プリミティブ基本型)の用途別のnominal typeであり、同じ整数carrierを使えることだけで型を同一視しない。先頭互換・サイズ明示の具体的な判定方法、[§2.7](#27-abi-とデータレイアウト境界)のpadding規則との関係は、既存F468と併せて照合する（実行台帳）。

### 7.4 設計補足

unionやpacked structを扱う場合は、raw / unsafe参照を必須とする。本節単独で高水準化しない。

公開型とvalidatorへの接続はF488、配置・版の互換判定とraw / unsafe境界の検証はF489で追跡する（実行台帳）。内部descriptorにunionやpackedの表現を追加しただけで、公開の安全性やtargetごとのABI適合が検証されたとはしない。

### 7.5 `std.interop.c.pointer`

`CPtr<T>` は非 null の C の `const T *`、`CMutPtr<T>` は非 null の `T *` に対応する。どちらも参照先を所有しない。null を受け渡すときは `Option<CPtr<T>>` または `Option<CMutPtr<T>>` を使う。C 互換構造体のフィールド、固定長配列の要素、固定個数の `extern "C"` の引数と戻り値では、`Some(address)` を C のアドレス、`None` を C の null としてポインタ一つ分で受け渡す。非 null 型を使う場合、Reml と C の境界で双方が非 null を保証する。

```reml
struct Node { value: i32, next: Option<CMutPtr<Node>> }

unsafe fn read_value(node: CPtr<Node>) -> i32 = unsafe node.value

unsafe fn set_next(node: CMutPtr<Node>, next: Option<CMutPtr<Node>>) -> () = unsafe {
  node.next = next
}
```

C 互換構造体へのポインタは `unsafe` の範囲で `node.value` と読める。書き込みは `CMutPtr<T>` に対して `node.value = value` と書ける。`let` と `var` はポインタ変数そのものの再代入を制御する。`let` に束縛した `CMutPtr<T>` からも、有効な参照先へ書き込める。

値として受け渡す場合は、同じ参照先の `CMutPtr<T>` から `CPtr<T>` に暗黙変換できる。`Option` で一度包んだ組にも適用する。`CMutPtr<CMutPtr<T>>` などの参照先の型はそのまま維持する。登録済み領域を使う `Ptr<T>` / `MutPtr<T>` の操作は §9 に従う。

`==` と `!=` は、アドレスが同じかを比べる。参照先の内容は比べない。大小の比較は使えない。 [比較の適合例](../../../spec/boundaries/cases/ffi/pointer-equality.reml)

| 操作 | 型 | 動作 |
| --- | --- | --- |
| `null()` | `() -> Option<CPtr<T>>` | `None` を返す |
| `null_mut()` | `() -> Option<CMutPtr<T>>` | `None` を返す |
| `as_const(address)` | `CMutPtr<T> -> CPtr<T>` | 同じアドレスを読み取り用として渡す |
| `cast(address)` | `CPtr<T> -> CPtr<U>` | 同じアドレスを、別の参照先の型として渡す |
| `cast_mut(address)` | `CMutPtr<T> -> CMutPtr<U>` | 同じアドレスを、書き込み権限を保ったまま別の参照先の型として渡す |
| `offset(address, count)` | `(CPtr<T>, int) -> CPtr<T>`（`T: CValue`） | `unsafe` で要素 `count` 個分だけ進める。負の値で戻る |
| `offset_mut(address, count)` | `(CMutPtr<T>, int) -> CMutPtr<T>`（`T: CValue`） | `unsafe` で要素 `count` 個分だけ、書き込み権限を保って進める |
| `is_null(address)` | `Option<CPtr<T>> -> bool` | `None` か調べる |
| `load_unchecked(address)` | `CPtr<T> -> T`（`T: CValue`） | `unsafe` で C の領域から値を読み取る |
| `store_unchecked(address, value)` | `(CMutPtr<T>, T) -> ()`（`T: CValue`） | `unsafe` で C の領域へ値を書き込む |
| `load_field_unchecked(address, field)` | `(CPtr<T>, string) -> F` | `unsafe` で C 構造体の指定フィールドを読み取る |
| `store_field_unchecked(address, field, value)` | `(CMutPtr<T>, string, F) -> ()` | `unsafe` で C 構造体の指定フィールドを書き込む |
| `atomic_load(address, order)` | `(CPtr<T>, MemoryOrder) -> T`（`T: AtomicValue`） | `unsafe` でアトミックに読み取る |
| `atomic_store(address, value, order)` | `(CMutPtr<T>, T, MemoryOrder) -> ()`（`T: AtomicValue`） | `unsafe` でアトミックに書き込む |
| `atomic_exchange(address, value, order)` | `(CMutPtr<T>, T, MemoryOrder) -> T`（`T: AtomicValue`） | `unsafe` で書き換え、前の値を返す |
| `atomic_compare_exchange(address, current, new, success, failure)` | `(CMutPtr<T>, T, T, MemoryOrder, MemoryOrder) -> T`（`T: AtomicValue`） | `unsafe` で、値が `current` と等しいときだけ `new` に書き換える。どちらの場合も、読み取った値を返す |
| `atomic_fetch_add(address, value, order)`、`atomic_fetch_sub`、`atomic_fetch_and`、`atomic_fetch_or`、`atomic_fetch_xor` | `(CMutPtr<T>, T, MemoryOrder) -> T`（`T: AtomicInteger`） | `unsafe` で加算、減算、ビットごとの AND、OR、XOR を行い、前の値を返す |
| `hold(value)` | `T -> CMutPtr<Held<T>>` | 値の所有を移し、C に渡せる番地を返す。効果は `mem` |
| `read_held(address)` | `CPtr<Held<T>> -> T`（`T: HeldValue`） | `unsafe` で、預けたまま値を読む |
| `take_held(address)` | `CMutPtr<Held<T>> -> T` | `unsafe` で値を取り戻す。番地は使えなくなる |

`load_unchecked`、`store_unchecked`、`offset`、`offset_mut` は総称関数の中でも使える。型引数には `T: CValue` を付ける。[満たす型と制限](../../../spec/boundaries/native-interop.md#c-ポインタの先の値cvalue)

```reml
unsafe fn at<T: CValue>(items: CPtr<T>, index: int) -> T = unsafe {
  std.interop.c.pointer.load_unchecked(std.interop.c.pointer.offset(items, index))
}
```

`offset` と `offset_mut` の1個分の幅は `type(MemoryLayout<T>).stride` と一致する。移動の途中と結果は、元のアドレスと同じ確保領域の中か、その末尾の直後に収める。範囲外への移動は、読み書きしなくても未定義となる。バイト単位で進めるには、`u8` へ変換してから移動する。

`cast` と `cast_mut` の `U` は、受け取る側の型から決める。決まらない場合は `type.c_pointer.cast_target_unresolved` で拒否する。変換はアドレスを変えず、アラインメントや領域の内容も調べない。それらの条件は読み書きのときに満たす。`as_const`、`cast`、`offset` などの操作は直接呼び出す。関数値が必要な場合は `p => C.cast(p)` のように書く。 [移動と型変換の適合例](../../../spec/boundaries/cases/ffi/pointer-offset-cast.reml)

空ポインタの `T` は束縛の型注釈や引数の期待型で指定できる。読み書きは `unsafe` の範囲で行う。読み取りには、正しくアラインされ、対象型で初期化された生存中の領域が必要となる。書き込みは、生存中で正しくアラインされ、書き込み権限のある領域を初期化できる。呼び出し元は領域の有効性と、別名経由のアクセスを含む同期を保証する。無効なアドレスを参照した場合の動作は未定義となる。

アトミック操作は、複数のスレッドが同じ領域を同時に読み書きするときに使う。

```reml
use std.concurrency.atomic.MemoryOrder
use std.interop.c.pointer as C

fn lock(state: CMutPtr<i32>) -> () = unsafe {
  while C.atomic_compare_exchange(state, 0, 1, MemoryOrder.Acquire, MemoryOrder.Relaxed) != 0 {}
}

fn unlock(state: CMutPtr<i32>) -> () = unsafe C.atomic_store(state, 0, MemoryOrder.Release)
```

比較交換は、返った値が `current` と等しければ成功している。加算と減算の桁あふれは折り返す。領域は、値の大きさの倍数の番地に置く。同じ領域をアトミックでない操作と同時に読み書きした場合の動作は未定義となる。[使える型とメモリ順序](../../../spec/boundaries/native-interop.md#c-の領域のアトミック操作) · [適合例](../../../spec/boundaries/cases/ffi/pointer-atomics.reml)

`hold` は、`void *` を1つ渡せる C の関数に、クロージャなどの Reml の値を渡すときに使う。C がコールバックを1回だけ呼ぶなら、コールバックの中で `take_held` を呼ぶ。何度も呼ぶなら `read_held` で読み、使い終えてから `take_held` で取り戻す。

```reml
use std.interop.c.pointer as C

fn once(state: CMutPtr<C.Held<fn() -> ()>>) -> () = {
  let work = unsafe C.take_held(state)
  work()
}
```

取り戻さなかった値は解放されない。[所有と効果](../../../spec/boundaries/native-interop.md#値を-c-に預ける操作) · [適合例](../../../spec/boundaries/cases/ffi/pointer-held.reml)

フィールドの操作は対象 ABI 上の位置を使い、選択したフィールドを読み書きする。API でフィールドを指定する場合は `field` に文字列リテラルを使う。フィールド型には C 互換の基本スカラー、C オブジェクトポインタとその `Option`、C 互換構造体を使える。

実行経路はネイティブ LLVM AOT。`load_unchecked` で構造体全体を値として読んだ場合はスナップショットを作る。直接フィールド操作は、外側の構造体の複製を省いて C の領域で行う。`CPtr<T>`、`CMutPtr<T>`、`FnPtr<Args, Ret>` と、それらを一度 `Option` で包んだ型は、変数、関数の引数と戻り値、`extern "C"` の呼び出し、C の領域の読み書きではアドレスのまま扱い、メモリを確保しない。`None` は null で表す。`Some`、`None`、`match`、`if let`、`while let`、`try`、`is_null` もアドレスのまま処理する。`List`、レコード、タプル、直和型、二重の `Option` に入れるとき、クロージャや関数値で受け渡すとき、`map` などの標準の関数へ渡すときは、アドレスを箱に入れる。 [Reml の連結リスト](../../../docs/examples/interop/c_linked_list/main.reml) · [対応する C コード](../../../docs/examples/interop/c_linked_list/c_linked_list.c)

## 8. `std.interop.c.dylib`

本節は、動的ライブラリのロードとシンボル取得の境界を扱う。型と操作の契約は[§8.3](#83-動的ロード契約)、型名とOS差分の補足は[§8.4](#84-設計補足)を参照する。

### 8.1 位置付け

`dlopen` / `LoadLibrary`相当の動的ロードを本節に置く。本節は、外部ライブラリのシンボル（foreign symbol）の契約に集中する。

OS固有のloaderの詳細は[`std.platform.*`](../platform/reference.md)へ委譲する。公開するライブラリ・シンボルの契約と、OS loaderの実装差分を分けて読む。

### 8.2 初期 API 範囲

初期範囲は、型、ライブラリ操作、シンボル操作と、それらに関わるpolicy・監査である。

| 区分 | 名前・対象 |
| --- | --- |
| 型 | `DynamicLibrary`、`LibraryMetadata` |
| ライブラリ操作 | `open_library`、`close_library` |
| シンボル操作 | `load_symbol`、`prefetch_symbols` |
| 共通境界 | security policyとaudit log |

**実装との照合事項**: 公開名前空間、型と操作の完全署名・所有権、security policyの検証と監査への接続は、実行台帳F490で追跡する。別境界の`std.interop.ffi`にある同名の型や、OS loader helperの存在だけを、本節の公開APIとの同一性・実行適合の証拠とはしない。

### 8.3 動的ロード契約

次は、動的ライブラリと関連情報、およびロード・シンボル取得の操作に関する宣言断片である。

```reml
type DynamicLibrary

type LibraryMetadata = {
  path: Path,
  preferred_convention: Option<CallingConvention>,
  required_capabilities: Set<CapabilityId>,
}

fn open_library(path: Path) -> Result<DynamicLibrary, DylibError>
fn close_library(library: DynamicLibrary) -> Result<(), DylibError>
fn load_symbol(library: DynamicLibrary, name: string) -> Result<SymbolHandle, DylibError>
fn prefetch_symbols(library: DynamicLibrary, names: List<string>) -> Result<List<SymbolHandle>, DylibError>
```

`LibraryMetadata`の宣言は、次の3つの情報を保持する。

| field | 型 | 内容 |
| --- | --- | --- |
| `path` | `Path` | ライブラリのpath |
| `preferred_convention` | `Option<CallingConvention>` | 呼出規約の希望値 |
| `required_capabilities` | `Set<CapabilityId>` | 要求するcapabilityの識別子 |

4つの操作の入力と結果は次のとおりである。

| 操作 | 宣言上の入力 | 結果 |
| --- | --- | --- |
| `open_library` | `Path` | `Result<DynamicLibrary, DylibError>` |
| `close_library` | `DynamicLibrary` | `Result<(), DylibError>` |
| `load_symbol` | `DynamicLibrary`と`string` | `Result<SymbolHandle, DylibError>` |
| `prefetch_symbols` | `DynamicLibrary`と`List<string>` | `Result<List<SymbolHandle>, DylibError>` |

ロードと検証には、次の規則を適用する。

| 対象・条件 | 規則 |
| --- | --- |
| `open_library` | プラットフォーム依存の検索規則を抽象化する |
| `load_symbol` | シンボル名と期待シグネチャの両方を用いて検証する |
| path解決・sandbox条件 | `std.system.runtime` / `std.platform.*`と接続する |
| symbol解決失敗・capability不足 | diagnostics / auditと相関できるstable metadataを要求する |
| 署名済みライブラリや許可リスト照合が必要な環境 | `effect {security}`を強く要求する |

**型と署名の確認事項**: `load_symbol`の宣言には期待シグネチャを渡す引数がなく、`LibraryMetadata`を4操作へ結び付ける経路も上記署名には示されていない。指定・検証の経路、`SymbolHandle` / `DylibError`の定義、closeやprefetchの失敗時を含む所有権・寿命は、実行台帳F491で追跡する。

**公開名の照合（2026-12-02）。** 本節の4操作は公開 `check` で名前解決に失敗した。提供済みの高水準 `std.interop.ffi.symbol` は、戻り値の `ForeignFunction<Args, Ret>` から具体的なレイアウトを生成し、ライブラリが提供するシンボル名で検索する。 公開入口とレイアウトの確認

**security・監査の確認事項**: 「強く要求する」という条件付きの表現を、別の義務の強さへ読み替えない。シンボルの期待シグネチャと、ライブラリの署名検証も区別する。効果検査、署名・許可リスト、capabilityの許可とsandbox、失敗のmetadataからdiagnostics / auditへの相関・送出は、実行台帳F492で照合する。共通のsecurity / sandbox契約は[`std.system` §24](../system/reference.md#24-stdsystemruntime-security--sandbox-契約)を読み合わせる。

### 8.4 設計補足

章名では`dylib`と短く表すが、型名`DynamicLibrary`は当面維持する。章名の短縮を、型名の変更とはみなさない。

OS loaderやsearch pathの実装差分は、ガイドまたは[platform章](../platform/reference.md)へ委譲する。本節の公開契約と、各OSの実装手順を分けて読む。

<a name="10-dynamic-ffi初期公開slice"></a>

### 8.5 型付き動的 FFI の公開範囲

dynamic FFI DSLはCの署名を記述し、[§1.4](#14-高水準-stdinteropffi--stdinteropresource)の型付きAPIに渡すバインディングを作る。

```reml
fn bind_library(name: string) -> Result<FfiLibrary, FfiError> !{ffi, unsafe}
fn const_ptr(inner: FfiType) -> FfiType
let double: FfiType
fn fn_sig(params: List<FfiType>, returns: FfiType, variadic: bool) -> FfiFnSig
fn ptr(inner: FfiType) -> FfiType
fn bind_verified(name: string, signature: FfiFnSig) -> Result<VerifiedForeignFunction<float, float>, FfiError> !{ffi}
fn wrap(raw: ForeignFunction<float, float>, spec: FfiWrapSpec) -> Result<ForeignFunction<float, float>, FfiError> !{ffi, unsafe}
fn ffi_library.bind_fn(
  library: FfiLibrary,
  symbol: string,
  signature: FfiFnSig,
) -> Result<ForeignFunction<float, float>, FfiError> !{ffi, unsafe}
```

**宣言と効果。** 操作ごとの検査は次のとおり。

| 操作 | 役割 | 効果・Capability |
| --- | --- | --- |
| `double`、`ptr`、`const_ptr`、`fn_sig` | FFI ABI descriptorを構築し、native callを開始しない | pure |
| `bind_library`、`wrap`、`ffi_library.bind_fn` | 未確認バインディングの構築 | `ffi, unsafe` と起動時の `c-ffi` |
| `bind_verified` | 記述した署名を提供元が確認済みの署名と照合してバインディングを発行する | `ffi` と起動時の `c-ffi` |

旧`std.interop.c.dsl.FfiLibrary.bind_fn`は、M4 major reviewまで、正準`ffi_library.bind_fn`と同一binding・同一効果の互換aliasとして保持する。

**借用と保持。** 引数のdescriptor、library、symbol、signatureは呼出し中にborrowし、返却値はownedとする。返却値が入力を保持する場合は、次の規則に従う。

| 操作 | 保持する入力 | 返却値と寿命 |
| --- | --- | --- |
| `fn_sig`、`ptr`、`const_ptr` | 入れ子になった入力descriptor | owned descriptorが入力を保持する |
| `bind_fn` | library ownerとsignature | 返却した `ForeignFunction` が保持する。呼び出しは `std.interop.ffi.call` に渡す。 |
| `wrap` | DSLの `ForeignFunction` と `FfiWrapSpec` | 返却した未確認の `ForeignFunction` が両方を保持する。 |
| `bind_verified` | 確認済みのシステムライブラリ | 返却した `VerifiedForeignFunction` が保持する。呼び出しは `std.interop.ffi.call_verified` に渡す。 |

不正なcarrier、空の名前、未対応の署名は、結合時に `FfiError` を返す。たとえば `fn_sig` でポインタを含むC署名を記述できるが、初期のスカラー提供元はその署名を結合時に拒否する。成功したバインディングの呼び出しには[§1.4](#14-高水準-stdinteropffi--stdinteropresource)の効果と実行時権限が適用される。

library handleは共有ownerである。`bind_library`の成功`Result`は、library record内にOS loader handleのforeign-ownerを持つ。recordのcopyはownerをretainし、最後のownerのdropで`dlclose` / `FreeLibrary`を一度だけ行う。

`bind_fn`はlibrary、symbol、signatureを呼出し中だけborrowするが、成功時のraw closure環境はlibrary recordを保持する。このため、open結果を先にdropしても関数pointerの生存期間は閉じない。`fn_sig`も入力型配列と戻り型をborrowし、それらを保持する新しいowned recordを返す。

**native AOTの初期範囲。** `std.interop.c.dsl.bind_library`、`ffi_library.bind_fn`、`fn_sig`の初期公開sliceは、非variadicな`F64 -> F64`だけをsupportする。libraryはOS loaderで実際に開き、symbol lookup後の関数pointerを固定C ABI bridgeで呼ぶ。

空名、NUL、見つからないlibrary・symbol、variadicまたは未選定signatureは、call前に`FfiError`でfail-closeする。明示unload、pointer/length、複合値、owned/borrowed transfer、callback/reentry/cancelは未選定である。これらのshapeを、scalarの成功から推測して許可してはならない。

**raw providerの搬送と状態。** 初期8 custom LLVM面（`addr_of`、`bounds_check`、`check_alignment`、`debug_repr`、`read`、`copy_to`、`copy_nonoverlapping`、`fill`）は、v2 layout dictionaryと世代付きpointer provenance/lifetime tokenをMIRからLLVM/runtimeへlosslessに渡す。

source/destination range、非overlap、alignment、Copy witness、initialized rangeをmemory access前に検証する。`addr_of`のscope ownerのlast-dropでtokenをrevokeする。scalar sizeの推測、生addressだけのalignment判定、検査なし`memcpy`によるprovider化は禁止する。

初期8面の後に残った6操作は、後発判断で次のように分かれた。6操作を一括でstable unsupportedとする説明は、この判断より前の状態である。

| 操作群 | 後発判断による状態 |
| --- | --- |
| require・unaligned・writeの4操作 | `require_non_null`、`read_unaligned`、`write`、`write_unaligned`は、同じregistry / v2 carrierを再利用するcustom LLVM providerへ接続した |
| Spanの2操作 | `span_from_raw_parts`、`span_split_at`は、namespace付きinterop型identityとfield layoutを閉じるまでstable unsupportedを維持する |

元の搬送判断は[P50-005](decisions/p50-interop-portable-std-test-only-005-architecture-decision.md)、4操作とSpan deferの後発判断は[P50-006](decisions/p50-interop-portable-std-test-only-006-architecture-decision.md)を参照する。操作ごとの条件・所有権とWasmでの拒否は、[§9.3.1](#931-p31-raw-guard境界) / [§9.3.2](#932-p31-raw-memory境界)に従う。

**externのMIR契約。** 現在のMIRには、externの引数・戻り値・calling conventionを運ぶ項目がある。「これらを保持しない」という説明は旧いenvelopeの範囲である。backendは記録された契約を検査し、戻り値型を欠くenvelopeでは`backend.mir.extern.signature_contract_missing`で停止する。欠落を推測したLLVM宣言で補わない。契約項目の存在だけで、任意の型・ABI・targetへの対応を保証するものではない。

MIR engineは、externを含む入力を`execution.mir.ffi_unsupported`で拒否し、AOTへ暗黙fallbackしない。externの属性・ABI・所有権は[1.9 §4.5](../../../spec/boundaries/native-interop.md#45-ffi)を読み合わせる。現行carrierとproducer / consumerの対応、旧説明との同期と対象別検証は、実行台帳F500で追跡する。

**公開supportの証拠。** Rust側へ注入するFFI executorはtest doubleであり、production dynamic routeの証拠ではない。公開supportの判定には、repository shared-library sentinel、missing library/symbol、signature mismatch、および対象OS / architecture / ABIごとのpublic AOT evidenceを必要とする。

## 9. `std.interop.c.raw`

本節は、生ポインタ（raw pointer）の操作をまとめる。型と操作の詳細は[§9.3](#93-raw-api)、操作時の前提と失敗の扱いは[§9.4](#94-安全性要件)を参照する。

### 9.1 位置付け

生ポインタの生成、ポインタ演算、逆参照、型変換（cast）は、本節の責務とする。

通常の利用では、高水準wrapperや[`std.interop.c.memory`](#4-stdinteropcmemory)を優先する。本節は、低レベルのポインタ操作（raw operation）を閉じ込めるために使う。

### 9.2 初期 API 範囲

初期範囲の型と操作を、次のように整理する。

| 区分 | 名前 |
| --- | --- |
| ポインタ型 | `Ptr<T>`、`MutPtr<T>` |
| nullに関わる操作 | `null`、`is_null` |
| 演算・読み書き | `offset`、`read`、`write` |
| 型変換・アドレス取得 | `cast`、`addr_of` |

**型名の同期**: 現在の型名は、§9.3、[P13-025](decisions/p13-025-interop-reopen-judgment.md)、[P13-026](decisions/p13-026-interop-reopen-judgment.md)と正準catalogの`Ptr<T>` / `MutPtr<T>`に合わせる。初期案の一覧にあった`RawPtr<T>` / `RawMutPtr<T>`という表記は履歴として残し、旧表記を互換aliasとして認める根拠にはしない。

**公開契約の照合事項**: 初期範囲の一覧と、完全署名・公開する経路・targetごとの実行対応は分けて確認する。`null` / `is_null`の署名と、`offset` / `cast`を含む操作の提供経路は、実行台帳F493で追跡する。既決のguard境界とmemory境界は、[§9.3.1](#931-p31-raw-guard境界)と[§9.3.2](#932-p31-raw-memory境界)を読み合わせる。

### 9.3 Raw API

次は、rawポインタ型と操作の宣言断片である。型の性質と操作対象を先に確認し、個別のguard契約・memory契約は後続の節を読み合わせる。

```reml
type Ptr<T>
type MutPtr<T>
type ConstPtr<T>
type NonNullPtr<T>
type Void
type VoidPtr = Ptr<Void>
type Span<T> = { ptr: NonNullPtr<T>, len: MemorySize }
type TaggedPtr<T> = { raw: Ptr<T>, label: Option<string> }

fn addr_of<T>(value: &T) -> Ptr<T> !{unsafe}
fn addr_of_mut<T>(value: &write T) -> MutPtr<T>
fn as_const<T>(ptr: Ptr<T>) -> ConstPtr<T>                                  // `unsafe`
fn from_option<T>(value: Option<NonNullPtr<T>>) -> Ptr<T>
fn require_non_null<T>(ptr: Ptr<T>) -> Result<NonNullPtr<T>, UnsafeError> !{unsafe}
fn cast<T, U>(ptr: Ptr<T>) -> Ptr<U>                                       // `unsafe`
fn cast_mut<T, U>(ptr: MutPtr<T>) -> MutPtr<U>                             // `unsafe`
fn to_int<T>(ptr: Ptr<T>) -> MemoryAddress                                 // `unsafe`
fn from_int<T>(addr: MemoryAddress) -> Ptr<T>                              // `unsafe`

unsafe fn read<T: Copy>(ptr: Ptr<T>) -> Result<T, UnsafeError> !{unsafe}
unsafe fn read_unaligned<T: Copy>(ptr: Ptr<T>) -> Result<T, UnsafeError> !{unsafe}
unsafe fn write<T: Copy>(ptr: MutPtr<T>, value: T) -> Result<(), UnsafeError> !{unsafe}
unsafe fn write_unaligned<T: Copy>(ptr: MutPtr<T>, value: T) -> Result<(), UnsafeError> !{unsafe}
unsafe fn copy_to<T: Copy>(src: Ptr<T>, dst: MutPtr<T>, count: MemorySize) -> Result<(), UnsafeError> !{unsafe}
unsafe fn copy_nonoverlapping<T: Copy>(src: Ptr<T>, dst: MutPtr<T>, count: MemorySize) -> Result<(), UnsafeError> !{unsafe}
unsafe fn fill<T: Copy>(dst: MutPtr<T>, value: T, count: MemorySize) -> Result<(), UnsafeError> !{unsafe}

fn add<T>(ptr: Ptr<T>, count: MemorySize) -> Ptr<T>                        // `unsafe`
fn add_mut<T>(ptr: MutPtr<T>, count: MemorySize) -> MutPtr<T>              // `unsafe`
fn offset<T>(ptr: Ptr<T>, delta: MemoryOffset) -> Ptr<T>                   // `unsafe`
fn byte_offset<T>(ptr: Ptr<T>, bytes: MemoryOffset) -> Ptr<T>              // `unsafe`

unsafe fn span_from_raw_parts<T>(ptr: Ptr<T>, len: MemorySize) -> Result<Span<T>, UnsafeError> !{unsafe}
fn span_split_at<T>(span: Span<T>, index: MemorySize) -> Result<(Span<T>, Span<T>), UnsafeError> !{unsafe}
fn span_as_ptr<T>(span: Span<T>) -> Ptr<T>
fn span_as_mut_ptr<T>(span: Span<T>) -> MutPtr<T>

fn tag<T>(ptr: Ptr<T>, label: string) -> TaggedPtr<T>
fn debug_repr<T>(ptr: Ptr<T>) -> string !{unsafe}
```

宣言中の26操作は、次の6つに分けて読める。この分類は、各操作の公開経路やtargetでの対応完了を示すものではない。

| 操作の役割 | 名前 |
| --- | --- |
| アドレス取得・ポインタの変換 | `addr_of`、`addr_of_mut`、`as_const`、`from_option`、`require_non_null` |
| 型・整数との変換 | `cast`、`cast_mut`、`to_int`、`from_int` |
| 読み書き・コピー・充填 | `read`、`read_unaligned`、`write`、`write_unaligned`、`copy_to`、`copy_nonoverlapping`、`fill` |
| ポインタ演算 | `add`、`add_mut`、`offset`、`byte_offset` |
| spanの構築・分割・ポインタ取得 | `span_from_raw_parts`、`span_split_at`、`span_as_ptr`、`span_as_mut_ptr` |
| ラベル・表示 | `tag`、`debug_repr` |

`Ptr<T>`、`MutPtr<T>`、`NonNullPtr<T>`は、いずれもopaqueなraw pointer tokenである。性質は次のとおりである。

| 型 | 所有権 | 可変性・nullの扱い |
| --- | --- | --- |
| `Ptr<T>` | 非所有 | 不変・null許容 |
| `MutPtr<T>` | 非所有 | 可変 |
| `NonNullPtr<T>` | 非所有 | null非許容 |

これらのtokenをbitwise copyしても、参照先（pointee）の所有者は増減しない。dropはno-opである。`Ptr<T>`のnullを`Option<NonNullPtr<T>>`と同一視しない。

`Ptr<T>`、`MutPtr<T>`、`NonNullPtr<T>`の構築、cast、offset、read/writeは、`unsafe` operation ownerだけが行う。`Ptr<T>`から`NonNullPtr<T>`への昇格は、`require_non_null`の成功時に限定する。nullは`UnsafeError`としてfail-closedにする。

**型の対象と正本**: 旧文の「両型」は対象が明瞭でなかったため、[P13-025](decisions/p13-025-interop-reopen-judgment.md)・[P13-026](decisions/p13-026-interop-reopen-judgment.md)の既決契約に従って上記3型を明示した。`ConstPtr<T>`の不変tokenと構築・操作の契約は[P13-024](decisions/p13-024-interop-reopen-judgment.md)を参照する。

**宣言と提供経路の照合事項**: `Void` / `VoidPtr` / interop `Span<T>` / `TaggedPtr<T>`の型identity・field layoutと、26操作の完全署名・効果・単位・所有権・providerの接続は、実行台帳F494で追跡する。`Span<T>`の型閉包と2操作の未対応はF13、`addr_of`の借用表示・寿命はF93、初期7操作の提供範囲はF493も読み合わせる。Rustの参照実装や内部helperの存在だけで、宣言上の全操作を公開対応済みとはしない。

現行フロントエンドの raw API では、要素数と範囲の上下限に `uint`、`bounds_check` のオフセットに `int` を使う。`bounds_check` のポインタ引数は `Ptr<uint>` とする。

#### 9.3.1 P31 raw guard境界

`addr_of`、`bounds_check`、`check_alignment`、`debug_repr`、`require_non_null` は、登録・検査・表示を行うので通常どおり呼び出せる。潜在効果の `unsafe` は呼び出し元へ伝わり、効果注釈を省略した関数では推論される。

`span_from_raw_parts` の型は、渡されたポインタから指定長の領域が有効であることを呼び出し側が保証するため、明示的な `unsafe` を要求する。`span_split_at` は渡された span に対して分割位置を検査する。両方とも `unsafe` 効果を持つ。

```reml
use std.interop.c.raw as Raw

fn aligned(ptr: Ptr<i64>) -> bool = Raw.check_alignment(ptr)

unsafe fn read_value(ptr: Ptr<i64>) -> Result<i64, UnsafeError> =
  unsafe Raw.read(ptr)
```

| API | 入力の所有権 | 結果の所有権 | 実行境界 |
| --- | --- | --- | --- |
| `addr_of` | `value`をborrowし、呼出後もownerを呼出側へ残す | `Ptr<T>`はCopy / non-owning | 入力参照より長い利用は禁止 |
| `bounds_check` | pointer、offset、boundsはCopy | `Result<(), UnsafeError>`はowned | 下限を含み、上限を含まない範囲（lower-inclusive / upper-exclusive）を検査 |
| `check_alignment` | pointerはCopy | `bool`はCopy | 型`T`のalignmentを使う |
| `debug_repr` | pointerはCopy | `string`は独立owned値 | pointeeをdereferenceしない |
| `require_non_null` | pointerはCopy | owned `Result`内の`NonNullPtr<T>`はnon-owning | nullは`NullPointer`でfail-closed |
| `span_from_raw_parts` | pointerとlengthはCopy | owned `Result`内の`Span<T>`はnon-owning | pointee owner / lifetimeを延長しない |
| `span_split_at` | spanとindexはCopy | owned `Result`内の2 spanはnon-owning | `index > len`は`OutOfBounds` |

**providerの接続と寿命**: `addr_of`、`bounds_check`、`check_alignment`、`debug_repr`に加え、P50の後発判断で`require_non_null`も、世代付きopaque handle registryを介する生成済みcustom LLVM providerへ接続した。

handle自体はdereferenceしない。scope ownerのlast-drop後は、stale generationとして拒否する。`require_non_null`は同じ非所有handleのidentityを保ち、null・未知handle・生存世代・allocation rangeを検証してから成功結果へ包む。

**Span 2操作の状態**: `span_from_raw_parts`と`span_split_at`は、namespace付きinterop `Span<T>`の型identityとfield layoutを閉じるまでstable unsupportedを維持する。

判断と対象targetの記録は[P50-006](decisions/p50-interop-portable-std-test-only-006-architecture-decision.md)を参照する。providerの接続記録と、個々のtargetで実行検証済みであることは区別する。

#### 9.3.2 P31 raw memory境界

`read`、`read_unaligned`、`write`、`write_unaligned`、`copy_to`、`copy_nonoverlapping`、`fill` は、すべて明示的な `unsafe` の範囲で直接呼び出す。これらの組み込み操作は呼び出し時に型に応じた実行コードに展開される。関数値として渡す場合は、操作を `unsafe` で囲んだ Reml 関数を定義する。呼び出しには `unsafe` 効果を伴う。

全APIは`T: Copy`を必須とする。bitwise read/writeによるunique/ARC ownerの多重化と、失敗時のconsumed value消失を防ぐためである。

| API | 入力の所有権 | 結果の所有権 | 追加前提 |
| --- | --- | --- | --- |
| `read` | pointerはCopy / non-owning | owned `Result`内の成功`T`は独立Copy値 | 読取範囲が初期化済みかつ整列済みであること |
| `read_unaligned` | pointerはCopy / non-owning | owned `Result`内の成功`T`は独立Copy値 | 読取範囲が初期化済みであること |
| `write` | pointerと`value`はCopy | `Result<(), UnsafeError>`はowned | 書込範囲が有効かつ自然alignmentを満たすこと |
| `write_unaligned` | pointerと`value`はCopy | `Result<(), UnsafeError>`はowned | alignment以外のwrite検証を満たすこと |
| `copy_to` | pointerとcountはCopy | `Result<(), UnsafeError>`はowned | overlapを許すが両rangeが有効であること |
| `copy_nonoverlapping` | pointerとcountはCopy | `Result<(), UnsafeError>`はowned | source/destination rangeが重ならないこと |
| `fill` | pointer、Copy value、countはCopy | `Result<(), UnsafeError>`はowned | destination全rangeが書込み可能であること |

**書込みと失敗**: write 2種は`T: Copy`へ制約する。検査失敗時にも呼出側の値を失わず、全検証成功後だけdestinationへcommitする。

**型と値の搬送**: 2種のread、2種のwrite、copy/fillは、provenance registry付き生成済みcustom LLVM providerを持つ。generic `T`のsize / alignment / Copy witness / carrier kindは、固定32-byte v2 descriptorで運ぶ。

scalar carrierではboxed payload address、raw pointer carrierではhandle value spillを選ぶ。pointer read結果のnon-owning handleは、registry照合によりADT payloadの参照カウント対象から除外する。

**unaligned演算の検査**: alignment検査だけを省略する。range、permission、initialized range、stale generation、Copy witnessは省略しない。

**target境界**: Wasmではnative registry providerを暗黙に代替せず、成果物生成前にstable unsupportedとする。

搬送・registry接続の判断は[P50-005](decisions/p50-interop-portable-std-test-only-005-architecture-decision.md)、後発のrequire / unaligned / write契約とSpan deferは[P50-006](decisions/p50-interop-portable-std-test-only-006-architecture-decision.md)を読み合わせる。型・借用・targetと公開提供の残件は、実行台帳F13・F93・F467・F494で追跡する。

### 9.4 安全性要件

`read` / `write` / `offset`は、`effect {unsafe}`を伴う危険操作である。

null許容、alignment、初期化済み領域、別名参照等の前提を破った低レベルのメモリアクセスには、未定義動作の危険がある。

[§9.3.1](#931-p31-raw-guard境界) / [§9.3.2](#932-p31-raw-memory境界)の公開providerは、定められた事前検証に失敗した場合、メモリアクセスを行わずに`UnsafeError`を持つ`Result::Err`を返す。検査済みの拒否を、未定義動作と同一視しない。この検査が、foreign memoryのあらゆる誤用を検出する保証でもない。

通常の標準ライブラリ利用者には、高水準wrapperを優先させる。

#### 9.4.1 `UnsafeError`

次は、動的な検査失敗を表す共有エラー型の宣言断片である。共有型と`CodeLocation`の定義は、[`std.errors` §3](../errors/reference.md#3-共有エラー値)を参照する。

```reml
type UnsafeError = {
  kind: UnsafeErrorKind,
  message: string,
  location: Option<CodeLocation>,
}

enum UnsafeErrorKind =
  | NullPointer
  | OutOfBounds
  | InvalidAlignment
  | UseAfterFree
  | DoubleFree
  | MemoryLeak
```

`UnsafeError`は、次の3つのfieldを持つ。

| field | 型 | 内容 |
| --- | --- | --- |
| `kind` | `UnsafeErrorKind` | 失敗の種類 |
| `message` | `string` | 失敗の説明 |
| `location` | `Option<CodeLocation>` | 任意のコード位置 |

操作とkindの対応は、次のように読む。「返してよい」は許可であり、すべての失敗をそのkindへ一律変換する義務にはしない。

| 対象・条件 | kind | 規則 |
| --- | --- | --- |
| `require_non_null` | `NullPointer` | 返してよい |
| `span_from_raw_parts` / `span_split_at` / `copy_nonoverlapping` | `OutOfBounds` | 返してよい |
| `read` / `write`の自然alignment違反 | `InvalidAlignment` | 返す |
| runtime / sanitizer / wrapperから昇格してくる失敗 | `UseAfterFree` / `DoubleFree` / `MemoryLeak` | 失敗の種類として表す |

**実装との照合事項**: 共有kindの式評価はF38、memory失敗の診断への射影はF479、型と所有権・providerの完全契約はF494で追跡する（実行台帳）。内部Rustのfield名やnative結果の位置情報を、共有`CodeLocation`の公開契約へ暗黙に置き換えない。

#### 9.4.2 検証 helper

次は、検証helperの公開契約を示す宣言断片である。3つの操作はいずれも`effect {unsafe}`を要求する。

```reml
fn verify_memory_safety(ptr: Ptr<u8>, size: MemorySize) -> Result<(), UnsafeError>    // `effect {unsafe}`
fn check_alignment<T>(ptr: Ptr<T>) -> bool                                        // `effect {unsafe}`
fn bounds_check(ptr: Ptr<u8>, offset: MemoryOffset, bounds: (MemorySize, MemorySize)) -> Result<(), UnsafeError> // `effect {unsafe}`
```

入力と結果は次のとおりである。各操作の完全署名は上記宣言を参照する。

| 操作 | 入力 | 結果 |
| --- | --- | --- |
| `verify_memory_safety` | `Ptr<u8>`と`MemorySize` | `Result<(), UnsafeError>` |
| `check_alignment<T>` | `Ptr<T>` | `bool` |
| `bounds_check` | `Ptr<u8>`、`MemoryOffset`、`(MemorySize, MemorySize)` | `Result<(), UnsafeError>` |

`cast*` / `to_int` / `from_int` / `span_as_*`のような低レベル操作は、必要に応じてこれらのhelperを併用する前提で設計する。「必要に応じて」という条件を、すべての操作で一律に呼び出す義務へ変えない。

`effects.unsafe.pure_violation`は、`@pure`内のunsafe利用に関してfrontendが扱う構文・効果契約違反である。操作時の動的な検査失敗を表す`UnsafeError`とは、責務を分ける。共有エラーの意味は[`std.errors` §3](../errors/reference.md#3-共有エラー値)を読み合わせる。

**公開経路との照合事項**: `check_alignment` / `bounds_check`のguard契約は[§9.3.1](#931-p31-raw-guard境界)を参照する。`verify_memory_safety`の検証範囲・完全契約と公開経路、内部の検証kernelとの対応は、実行台帳F495で追跡する。helperの名前だけから、foreign memoryのあらゆる誤用を検出する保証を導かない。

### 9.5 監査された unsafe 操作

本節は、unsafeの境界を表す操作と、その操作を監査記録へ結び付ける公開契約を定める。次は3つの型と5つの操作の宣言断片である。

```reml
type UnsafeContext

fn unsafe_block<T>(f: fn() -> T) -> T                                  // `effect {unsafe}`
fn assume(cond: bool, message: string) -> ()                              // `effect {unsafe}`
fn transmute<T, U>(value: T) -> U                                      // `effect {unsafe}`
fn audited_unsafe_block<T>(operation: string, f: fn() -> T) -> T          // `effect {unsafe, audit}`
fn log_unsafe_operation(op: UnsafeOperation, context: UnsafeContext) -> () // `effect {audit}`

type UnsafeOperation = {
  operation_type: UnsafeOperationType,
  memory_address: Option<MemoryAddress>,
  size: Option<int>,
  stack_trace: List<CodeLocation>,
}

enum UnsafeOperationType =
  | PointerDereference
  | MemoryAllocation
  | MemoryDeallocation
  | TypeTransmutation
  | ForeignCall
```

`UnsafeContext`は監査記録へ渡す文脈であり、上記では内部構造を公開しない型として宣言する。`UnsafeOperation`は操作種別、任意のメモリアドレス、任意のサイズ、位置情報のリストを保持する。`UnsafeOperationType`の5つの値は、ポインタ参照・割り当て・解放・型の再解釈・外部呼出しを区別する。

各操作の結果と要求する効果は次のとおりである。入力と型引数は上記の完全署名を参照する。

| 操作 | 結果 | 効果 |
| --- | --- | --- |
| `unsafe_block<T>` | `T` | `unsafe` |
| `assume` | `()` | `unsafe` |
| `transmute<T, U>` | `U` | `unsafe` |
| `audited_unsafe_block<T>` | `T` | `unsafe, audit` |
| `log_unsafe_operation` | `()` | `audit` |

`unsafe_block`は、明示的なunsafe境界を表す構文／helperの公開面である。言語の`unsafe { ... }`境界と、内部で発生した効果の伝搬は[D.1](../../../spec/boundaries/native-interop.md#d1-ffi-と-unsafe-ブロック)を参照する。

`audited_unsafe_block`は、unsafe操作を監査ログと結び付ける標準経路である。操作名を表す`operation: string`と、`log_unsafe_operation`へ渡す`UnsafeOperation`を読み分ける。`TaggedPtr.label`や`debug_repr`との併用は、`audit_id`による追跡を補助する。これらのポインタ操作の契約は[§9.3.1](#931-p31-raw-guard境界)を参照する。

`assume`と`transmute`は、未定義動作（UB）を直接招きうる。このため、正準契約は本節だけに置き、通常の利用者向けguideへ重複して置かない。

**公開経路と監査記録の照合事項**: 3型・5操作の公開identity、完全契約と提供経路はF496、操作情報・文脈から監査記録への射影と利用側までの接続はF497で追跡する。Rust内部の同名実装やイベント蓄積だけから、公開経路や追跡全体の実装完了を導かない。同期先と再訪条件は実行台帳に残す。

### 9.6 代表ユースケースと GC 連携

本節は、FFIのnull返却、バッファの境界、GCルートの登録・解除をraw APIで扱うときの使い分けを示す。次は、GCルート登録の公開契約を示す`RootGuard`の宣言断片である。

```reml
type RootGuard = { ptr: NonNullPtr<Object> }

fn RootGuard.new(ptr: NonNullPtr<Object>) -> Result<RootGuard, UnsafeError> // `unsafe`
fn RootGuard.release(self) -> Result<(), UnsafeError>                       // `unsafe`
```

`RootGuard::new`は`NonNullPtr<Object>`を受け取り、`RootGuard::release`は`self`を受け取る。どちらも`UnsafeError`を失敗値とする`Result`を返し、`unsafe`を要求する。

| 場面 | 使用する契約 |
| --- | --- |
| FFI境界でnull返却を受ける | `require_non_null`を使い、`UnsafeErrorKind::NullPointer`を`FfiError`へ昇格させる |
| バッファを操作する | `Span<T>`で境界を明示し、操作を局所的な`unsafe`ブロックへ閉じ込める |
| GCルートを登録・解除する | `RootGuard`を公開契約とし、公開面で`gc.root` / `gc.root.release`の監査語彙を共有する |

null昇格とSpanの条件・提供範囲は[§9.3.1](#931-p31-raw-guard境界)を参照する。runtimeが内部で`RootScope`などの型を使う場合も、公開面の監査語彙は上記に従う。内部型の名前から、`RootGuard`との型の同一性や暗黙変換を導かない。

**公開経路との照合事項**: `RootGuard` / `Object`の型identity、登録・解除の完全契約と所有権、内部`RootScope`や監査イベントとの対応、`NullPointer`から`FfiError`への射影は、実行台帳F498で追跡する。

### 9.7 CI と監査要件

次の表は、公開経路の検証要件と成功条件を示す。Spanの `buffer-span` は、[§9.3.1](#931-p31-raw-guard境界)で定めた2操作の提供後に検証する。現在の公開経路では未対応を確認する。

| テスト | 目的 | 成功条件 |
| --- | --- | --- |
| `ffi-smoke` | null 許容 / 非許容ポインタの検証 | `ffi.call` と `ptr.label` が監査へ出力され、`UnsafeError` が発生しない |
| `buffer-span`（提供後） | バッファ操作と境界チェック | `span_from_raw_parts` が境界外で `OutOfBounds` を返し、`unsafe.span.out_of_bounds` を生成する |
| `gc-root-guard` | GC ルートの登録・解除 | `gc.root` と `gc.root.release` が対で出力される |

`unsafe.span.out_of_bounds`は、runtime APIが返す実行境界違反を表す。frontendが扱う`effects.unsafe.pure_violation`とは重複させない。両者の責務は[§9.4.2](#942-検証-helper)を参照する。

呼出し側の検証と回帰fixtureは[FFIのテストと検証](../../../docs/guides/ffi/reml-ffi-handbook.md#7-テストと検証)に案内する。本節の成功条件と読み合わせる。

**検証証拠との照合事項**: 上記3要件と実際のCI・公開provider・診断／監査の出力を結ぶ証拠は、実行台帳F499で追跡する。Rustの参照テストは、`span_split_at` に範囲外の位置を渡すと `OutOfBounds` と `unsafe.span.out_of_bounds` が得られることを確認している。 公開Spanと既存Rustテストの対照
