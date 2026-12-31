# 仮想メモリと共有領域の Capability

<a name="memory-capability-プラグイン--virtual-memory--shared-regions"></a>

仮想メモリのマッピング、共有領域の作成、読み書き、資源の移転と解放を扱う。公開 API は `std.platform.system.memory` にある。低レベルの宣言、署名済み提供元の役割、API を追加する設計案を以下で示す。 [公開のメモリ操作](../../std/platform/reference.md#311-memory) [導入と実行の共通契約](../extension-plugin-runtime.md)

<a name="0-仕様メタデータ"></a>

## 対象とメタデータ

| 項目 | 内容 |
| --- | --- |
| ステータス | ドラフト（再検討中） |
| プラグインID | `core.memory` |
| 効果タグ | `effect {memory}`, `effect {syscall}`, `effect {unsafe}`, `effect {process}`, `effect {security}` |
| 依存モジュール | `std.system`, `std.io`, `std.path`, `std.interop`, [System Capability プラグイン](../system/reference.md), [std.platform](../../std/platform/reference.md) |
| 相互参照 | [std.platform](../../std/platform/reference.md), [std.system](../../std/system/reference.md), [std.io](../../std/io/reference.md), [std.path](../../std/path/reference.md), [std.interop](../../std/interop/reference.md) |

「ドラフト（再検討中）」は文書の状態を示す。各 API や target の実装状況は別に確認する。プラグインID・効果タグ・依存モジュールの一覧と、個別 API の import、登録ID、権限・Stage の対応は、実行台帳の F686で追跡する。

<a name="1-memorycapability-api"></a>

## `MemoryCapability` の操作

次は、仮想メモリと共有メモリを操作する低レベル capability の関数 field を示す宣言断片である。

```reml
pub type MemoryCapability = {
  mmap: fn(MmapRequest) -> Result<MappedMemory, MemoryError>,                // effect {memory, unsafe}
  munmap: fn(MappedMemory) -> Result<(), MemoryError>,                       // effect {memory}
  mprotect: fn(&write MappedMemory, MemoryProtection) -> Result<(), MemoryError>, // effect {memory, security}
  msync: fn(&MappedMemory, SyncFlags) -> Result<(), MemoryError>,            // effect {memory, io}
  shared_open: fn(SharedMemoryRequest) -> Result<SharedMemory, MemoryError>, // effect {memory, process}
  shared_close: fn(SharedMemory) -> Result<(), MemoryError>,                 // effect {memory}
}
```

| 対象 | 操作・監査の条件 |
| --- | --- |
| `mmap` / `munmap` / `mprotect` / `msync` | POSIX の仮想メモリ API に準拠する。Windows 等では同等機能をラップする |
| `shared_open` | 名前付き共有メモリを作成・接続し、プロセス間通信を可能にする |
| すべての API | `AuditContext` を通じて操作対象と許可を記録することを推奨する |

`unmap`、`munmap`、`shared_close` は所有ハンドルを受け取り、成功時にも失敗時にも元の束縛から再利用できなくなる。解放の途中で失敗した場合は、失敗した段階を診断に記録し、残る後始末をランタイムが引き受ける。再試行の対象は、ランタイムが未解放と確認できた資源に限る。管理先を移す操作では、移転に成功してから移転先が解放責任を引き受ける。失敗時は `Err((handle, error))` で元の所有ハンドルを返す。 [N181の採用仕様](decisions/rationale.md#n181-公式資源操作の失敗時の所有権と再試行)

引数の `MmapRequest` と `SharedMemoryRequest` は[マッピングと共有メモリの要求](#マッピングと共有メモリの要求)、返却される `MappedMemory` は[マッピングと共有領域の型](#マッピングと共有領域の型)、`SharedMemory` は[共有メモリ](#共有メモリ)、失敗値の `MemoryError` は[エラーと診断](#エラーと診断)を参照する。

関数 field と [std.system §21.1](../../../runtime/reference/diagnostics-audit-capabilities.md#211-capabilityhandle) の公開 opaque `MemoryCapability` の対応、操作ごとの所有・効果・OS差と監査の具体的な条件は、実行台帳の F688で追跡する。監査contextとキーの正本は [std.system §12](../../../runtime/reference/diagnostics-audit-capabilities.md#12-stdsystemaudit-platform-監査コンテキスト)を参照する。

<a name="2-型定義"></a>

## マッピングと共有領域の型

次は、マッピングした領域 `MappedMemory` と、保護属性 `MemoryProtection`・フラグ `MmapFlags` の型定義である。

```reml
pub opaque type MappedMemory

pub enum MemoryProtection = ReadOnly | ReadWrite | ReadExecute | ReadWriteExecute

pub enum MmapFlags = Private | Shared | Anonymous | Fixed | HugePage | Custom(string)
```

| 対象 | 値・利用条件 |
| --- | --- |
| 領域 | 一意所有のopaque値とし、アドレス・長さ・保護を提供元が管理する。長さは正で、公開 `len` が借用して返す |
| `Fixed`・`HugePage`・`Custom` | 正準の型で要求を表せる。現在のPOSIX公開提供元はOSを呼ぶ前に `Unsupported` を返す |

長さ0や負数のマッピング要求は `InvalidArgument` を返す。マッピングのフラグは `MmapRequest` で指定する。領域の型と生ポインタの相互運用は、実行台帳の F689で追跡する。整数の範囲と型の関係は [値と型 §A.1.1 数値型identityとlayout型](../../../spec/values/values-and-types.md#a11-数値型identityとlayout型)を参照する。

<a name="21-共有メモリ"></a>

### 共有メモリ

次は、共有メモリの名前・領域・所有者情報をまとめる `SharedMemory` と、所有者の分類 `SharedMemoryOwner` の型定義である。

```reml
pub opaque type SharedMemory
```

| 対象 | 所有者情報・追跡の条件 |
| --- | --- |
| `SharedMemory` | 共有オブジェクトへの領域と裏付け資源を所有する。接続ごとに独立した所有値を生成する |
| 名前 | `/name` を指定する。名前を省略した新規要求では無名の共有領域を作る。名前を消すときは `shared_unlink` を用いる。既存のマッピングは各所有値の解放まで続く |

プロセスの終了はそのプロセスのOS参照を解放する。共有オブジェクトの名前の寿命は `shared_unlink` が扱い、別のプロセスの既存領域はその所有値に従う。 実行台帳の F690 [POSIX共有メモリの名前とマッピング](https://man7.org/linux/man-pages/man3/shm_open.3.html)

Windowsでは利用者ごとのローカルデータ領域に名前付き共有メモリの裏付けファイルを置く。作成時はサイズとビューの確保を終えてから、既存の名前を上書きせずに公開する。`shared_unlink` は裏付けを公開名から原子的に移し、その後に不要なファイルを回収する。既存ビューが同じ裏付けを参照し続ける間も、同じ名前で新しい領域を作れる。無名の共有領域はOSのページファイルを裏付けとする。 [Win32のファイルマッピング](https://learn.microsoft.com/en-us/windows/win32/memory/creating-a-file-mapping-object) [Win32のファイル削除](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-deletefilew)

<a name="3-リクエスト構造"></a>

### マッピングと共有メモリの要求

次は、マッピングの設定 `MmapRequest` と、共有メモリの作成・接続設定 `SharedMemoryRequest` の宣言断片である。

```reml
pub type MmapRequest = {
  addr: Option<Ptr<u8>>,
  len: int,
  protection: MemoryProtection,
  flags: Set<MmapFlags>,
  file: Option<Path>,
  offset: Option<i64>,
}

pub type SharedMemoryRequest = {
  name: Option<string>,
  size: int,
  create: bool,
  protection: MemoryProtection,
  flags: Set<MmapFlags>,
}
```

| 入力条件 | マッピング・作成の規則 |
| --- | --- |
| `file` を指定した場合 | ファイルバックドマッピングとする。`offset` はページサイズ単位で揃える。Windowsでは割り当て粒度に合わせて広くマッピングし、要求した位置と長さを利用者へ返す |
| `SharedMemoryRequest.create = true` の場合 | 新規作成する。既に存在する場合は `MemoryErrorKind::AlreadyExists` を返す |
| `SharedMemoryRequest.flags` | 空集合または `Shared` のみを指定できる。名前の有無で名前付き・無名を選ぶ |
| `flags` | `Anonymous` と `Shared` を同時指定できない |

ファイル要求の `offset = None` は0とする。現在の提供元では、`addr` の指定、実行可能な保護、非対応のフラグをOSを呼ぶ前に拒否する。`Anonymous` とファイル指定、`Private` と `Shared` はそれぞれ競合する。領域を同じ名前付き共有オブジェクトに結び付ける場合は `shared_open` を使う。 実行台帳の F691 [Win32のビューの割り当て粒度](https://learn.microsoft.com/en-us/windows/win32/memory/creating-a-file-view)

<a name="6-高レベルユーティリティ"></a>

## 領域の読み書き・移転・解放

次は、ファイル・共有バッファのマッピング、解放、再マッピングを行う4操作の宣言断片である。

```reml
fn map_file(path: Path, protection: MemoryProtection) -> Result<MappedMemory, MemoryError> // effect {memory, io, unsafe}
fn map_shared_buffer(name: string, size: uint) -> Result<SharedMemory, MemoryError>          // effect {memory, process, unsafe}
fn unmap(memory: MappedMemory) -> Result<(), MemoryError>                                  // effect {memory}
fn remap(memory: &write MappedMemory, new_len: uint) -> Result<(), MemoryError>             // effect {memory, unsafe}
```

| 操作 | 処理・利用条件 |
| --- | --- |
| `map_file` | `std.io` を用いてファイルを開き、`MmapRequest` を構築する。`effect {io}` を追加する |
| `remap` | 成功時に借用先の領域情報を更新する。成功後は更新された領域から参照を取り直す。失敗時は元の領域をそのまま使用できる。提供元がこの保証を満たせない場合は、領域に変更を加える前に `MemoryErrorKind.Unsupported` を返す |

`std.platform.system.memory` から対象OSの提供元を利用できる。匿名の非共有領域を再マッピングする場合は、新しい領域に収まる範囲の内容と保護を引き継いでから所有スロットを更新する。拡張分はゼロで初期化する。旧領域の後始末は更新後にランタイムが引き受ける。ファイル由来または共有由来の領域では `Unsupported` を返す。

`into_mapped` は共有オブジェクトの領域と裏付け資源を `MappedMemory` へ移す。`into_shared` は共有オブジェクト由来の領域を `SharedMemory` に戻す。移転は新しい所有スロットの確保に成功してから元のスロットを消費する。移転失敗は元の所有値と `MemoryError` の組を返す。

`unmap` と `munmap` は同じ解放規則を使う。`shared_close` でも所有値を消費する。POSIXの解放では裏付けの記述子を閉じた後で領域を解放する。`close` が失敗した場合、記述子の番号を使った再試行をせず、まだ有効な領域を後始末に渡す。`munmap` が失敗し、領域が全体として未解放と確認できない場合は再試行しない。 `MemoryError.stage` と監査 `memory.release` に失敗段階を記録する。 [POSIXのmunmap](https://man7.org/linux/man-pages/man3/munmap.3p.html) [closeの再試行と記述子の再利用](https://www.man7.org/linux/man-pages/man2/close.2.html)

`read`・`shared_read` は現在の領域からコピーした `bytes` を返す。`write`・`shared_write` は読み書き可能な領域の指定範囲を更新する。ファイルや共有オブジェクトの長さは、借用を含むマッピングの存続中、利用者が他の経路から切り詰めない。公開経路の操作には起動時の `memory`、ファイルを開く操作には追加の `filesystem`、共有オブジェクトを開く操作と名前を消す操作には追加の `process` の許可が必要になる。 [公開境界](../../std/platform/reference.md#311-memory)

本節の操作と低レベル capability・公開APIの対応、[`std.io` のFile](../../std/io/reference.md#5-ファイルストリーム契約)の生成と解放、効果と失敗時の所有権、`int` / `MemorySize` の変換や再マッピングの条件は、実行台帳の F694で追跡する。

<a name="61-署名済みネイティブ提供元"></a>

### 署名済みネイティブ提供元

macOS arm64、GNU系Linuxの対応対象、Windows MSVC x64で、LLVM AOTに署名済み `core.memory` を導入すると、公開操作のマッピング、保護の設定、解放、共有オブジェクトのオープンと名前削除を、版付き `reml_memory_mapping_api_v1` が実行する。提供元は成功時に領域と取得した裏付け資源をランタイムへ渡し、失敗時はOSのエラー番号を返す。POSIXでは記述子を、Windowsではマッピングのセクションとビューを管理する。所有スロット、再マッピング時の切り替え、解放途中で残った資源の後始末はランタイムが管理する。提供元の終了後も、ランタイム内で対象OSの未解放資源を回収できる。 [署名と起動](../extension-plugin-runtime.md#233-ネイティブの公開バイトabi) [共有ABI](../../../compiler/contracts/src/resource_plugin.rs)

公開操作は `std.platform.system.memory` から呼び出す。提供元を導入していない起動では、対応 OS のランタイム内実装が処理する。POSIX と Windows では、それぞれのマッピングと資源ハンドルを使う。 [Windows の提供元選択](../../../runtime/src/platform/memory/windows.rs) [公開契約](../../std/platform/reference.md#311-memory)

<a name="7-セキュリティとポリシー"></a>

## 操作を許可する条件

以下のポリシー条件を扱う。共有メモリ名称の照合先 `allowed_shared_memory` は、将来追加予定である。

| 対象 | 制限・照合の条件 |
| --- | --- |
| `CapabilitySecurity.effect_scope` | `{memory, syscall, audit}` を含め、危険な `Fixed` マッピングや `ReadWriteExecute` を制限する |
| `SecurityPolicy` | `max_memory_usage` と `allowed_syscalls` を連携させ、メモリマッピングの許可を制御する |
| 共有メモリ名称 | `SecurityPolicy` の `allowed_shared_memory`（将来追加予定）と照合する |

セキュリティ情報の共通契約は [std.system §24](../../../runtime/reference/diagnostics-audit-capabilities.md#24-stdsystemruntime-security--sandbox-契約)を参照する。効果の適用範囲（scope）と各操作の対応、上限・許可リスト・危険な設定の判定主体と適用時点、共有名のポリシーの採用・接続と失敗時の扱いは、実行台帳の F695で追跡する。

<a name="4-memoryerror-と診断"></a>

## エラーと診断

次は、メモリ操作の失敗を表す `MemoryError` と、その分類 `MemoryErrorKind` の宣言断片である。

```reml
pub type MemoryError = {
  kind: MemoryErrorKind,
  message: string,
  os_code: Option<int>,
  stage: Option<MemoryReleaseStage>,
}

pub enum MemoryErrorKind = PermissionDenied | InvalidArgument | OutOfMemory | AlignmentError | AlreadyExists | NotFound | Unsupported | PolicyViolation | SystemFailure
pub enum MemoryReleaseStage = CloseBacking | Unmap
```

| 対象 | 失敗・報告の規則 |
| --- | --- |
| `PolicyViolation` | `SecurityCapability` による拒否を表す。監査ログに詳細が記録される |
| `MemoryError` | `IntoDiagnostic` を実装し、`effect {memory}` のエラーを一貫した形で報告する |

変換traitの公開契約は [std.errors §3.1 `IntoDiagnostic`](../../std/errors/reference.md#31-intodiagnostic-trait)を参照する。各kindとOSの失敗、`errno` の有無、診断への情報保存、拒否の詳細を記録する経路と監査失敗時の扱いは、実行台帳の F692で追跡する。[診断値への変換と、表示・監査への送出](../../std/errors/reference.md#84-ピュア構築と発行責務の分離)は別に確認する。

<a name="5-監査テンプレート"></a>

### 監査に記録する情報

次は、リクエストと操作結果を監査へ記録する `log_mmap` の宣言断片である。処理本体や実行結果を示す例ではない。

```reml
fn log_mmap(request: MmapRequest, result: Result<MappedMemory, MemoryError>, audit: AuditSink) -> Result<(), Diagnostic> // effect {audit}
```

| 対象・結果 | 記録する情報 |
| --- | --- |
| `request` | `protection`・`flags`・`file` を JSON で保存する |
| `result` が成功した場合 | `ptr` と `len` を記録する |
| `result` が失敗した場合 | `MemoryError` の詳細を記録する |

[`AuditContext` の監査コンテキスト](../../../runtime/reference/diagnostics-audit-capabilities.md#12-stdsystemaudit-platform-監査コンテキスト)と組み合わせることで、[システム Capabilityの監査付き呼び出しの構成](../system/reference.md#監査付き呼び出しの構成)の `SyscallCapability.audited_syscall` をラップできる。

監査記録の具体化に必要な次の事項は、実行台帳の F693で追跡する。

- JSONの表現と、記録するイベント・キー・時点。
- ポインタやパスを含む情報の保護。
- 監査コンテキスト（context）・監査先（sink）と `Diagnostic` への変換。
- 記録に失敗した場合の結果と、領域の所有・解放。

<a name="05-改訂案標準ライブラリとの境界"></a>

## 標準ライブラリへの追加案

追加の安全ラッパーを検討した時点の案を示す。現在公開する操作は `std.platform.system.memory` の契約を参照する。 標準ライブラリ拡張の調査 [公開のメモリ操作](../../std/platform/reference.md#311-memory)

| 対象 | 改訂案の範囲 |
| --- | --- |
| プラグイン維持 | 低レベルな仮想メモリ操作は Capability 側に残す |
| 安全ラッパの検討 | 標準ライブラリに導入する場合は、[`MappedMemory`](#2-型定義) の安全操作や共有メモリの限定 API に留める |

この表は、移行や安全ラッパの採用の完了を示すものではない。具体的な公開 namespace・provider、型の所有と安全性保証、既存の [OS契約](../../std/platform/reference.md)・[FFI契約](../../std/interop/reference.md#4-stdinteropcmemory)との分担は、実行台帳の F687で追跡する。

<a name="8-将来の拡張"></a>

## 今後の拡張案

以下の3項目は将来の拡張案である。

| 拡張案 | 内容 |
| --- | --- |
| OS固有のメモリ制御との統合 | ユーザ空間ページフォールトハンドラ（`userfaultfd`）や NUMA バインディングと統合する |
| メモリ操作の追加 | `madvise` / `mlock` / `munlock` を追加する |
| WebAssemblyでのメモリガード | WebAssembly (`WASI`) でメモリガードをサポートする |

各案を採用するか保留するか、対象・版・担当する実装範囲と再訪条件は、実行台帳の F696で追跡する。採用した案に応じて公開契約・実装・検証を追補する。

配布と審査の経路は、[レジストリと配布](../../../tools/reml/reference/registry-distribution.md#プラグインの配布)を参照する。
