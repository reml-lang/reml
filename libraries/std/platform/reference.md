# `std.platform`

> 正準名: `std.platform`
>
> 目的: 提供元を差し替えられるネイティブの資源を、実行プロファイル `reml-profile-platform` を通して開く。

## 1. 位置付け

OS の機能は、扱うものによって次のモジュールに分かれる。`std.platform` を使うのは、資源の提供元を実行プロファイルで選ぶときだけである。

| 扱うもの | モジュール |
| --- | --- |
| 環境変数、端末、子プロセス、シグナル、メモリ | [`std.os`](../os/reference.md) |
| ファイルと標準入出力 | [`std.io`](../io/reference.md) |
| OS のライブラリの C 関数 | [`std.sys`](../sys/reference.md) |
| C との受け渡し | [`std.c`](../c/reference.md) |
| 提供元を選ぶ資源 | `std.platform` |

`std.platform` の下に、OS の名前を付けたモジュールはない。以前あった `std.platform.system` と `std.platform.posix.process` の操作は [`std.os` に移した](../os/reference.md#8-以前の名前からの移行)。

## 2. 操作と契約

`std.platform` の4操作は、独立した runtime-profile artifact が提供する。標準ライブラリには含めない。

| 項目 | 値 |
| --- | --- |
| artifact | `reml-profile-platform` |
| namespace | `std.platform` |
| ABI variant | `reml-profile-platform-0.1-v1` |

artifact が解決されていない import は、`profile.artifact.required` で拒否する（fail-close）。`profile.host` や ambient OS provider を暗黙に読み込んではならない。

**公開型と操作。** 次は型と4操作の宣言・署名断片である。

```reml
trait PlatformHandle
trait PortableAdapter<T>

type PlatformError = { code: string, message: string } // operation-generated readonly record
opaque type PlatformOperation<U>
opaque type PlatformRequest<T>

fn adapter<T: PlatformHandle, U: PortableAdapter<T>>(handle: T)
  -> Result<U, (T, PlatformError)> !{platform}
fn close<T: PlatformHandle>(handle: T) -> Result<(), PlatformError> !{platform}
fn invoke<T: PlatformHandle, U>(handle: &write T, operation: PlatformOperation<U>)
  -> Result<U, PlatformError> !{platform}
fn open<T: PlatformHandle>(request: PlatformRequest<T>)
  -> Result<T, PlatformError> !{platform}
```

**操作ごとの契約。** owner は値の所有権、borrow は呼出中の借用を指す。

| 操作 | 所有権・状態・検証の契約 |
| --- | --- |
| `adapter` | 成功時だけ source owner を adapter owner へ移す。失敗時は `Err((handle, error))` で同じ owner を回収可能にする |
| `close` | 成功・失敗の両結果で handle を消費する。active invoke があれば closing 状態へ進み、最後の mutable borrow が終わった時点で release をちょうど一度行う |
| `invoke` | handle を呼出中だけ mutable borrow する。成功・error・panic の全出口で borrow generation を無効化する。operation descriptor 自体は borrowed で再利用できる |
| `open` | request の provider ID、handle type fingerprint、有限 resource limit、必要 capability を commit 前に検証し、成功時だけ generation 付きの unique handle を発行する |

`open` の request は、既存の[profile決定](decisions/p50-interop-platform-runtime-profile-multi-layer-gap-002-architecture-decision.md)に従い、変更せずに借用する。呼出後も再利用できる。

**versioned C ABI。** generic な `adapter`・`close`・`invoke`・`open` は、通常引数とは別に固定 descriptor bundle を受け取る。bundleには type layout、trait witness、artifact package/version/checksum、operation/request fingerprint を含めることを必須とする。

descriptor の欠落・重複・別 artifact の witness・layout 不一致は、call 前に `profile.artifact.abi_mismatch` で拒否する。

**providerとtargetの境界。** 初期の提供・検証範囲は次のとおりである。

| 対象 | 状態・条件 |
| --- | --- |
| 初期 supported provider | Darwin arm64 native AOT に限定する |
| Wasm / WASI | `profile.platform.unsupported_target` で拒否する |
| Linux / Windows / JIT / interpreter | 実行証拠が追加されるまで not-audited とする |

**実装照合。** [runtime-profile manifest](../../../runtime/profiles/platform/reml-profile-platform.json)では、初期providerを `darwin-arm64-in-process-fixture` として定義する。公開契約のgeneric型・共有型identity・所有権と、選定providerの実装・過去の検証範囲は分けて照合し、残る追補を実行台帳のF501・F502で追跡する。

## 3. 内部の権限

ランタイムが OS を呼ぶときの権限の名前は `platform.<os>.<domain>.<op>` の形にする。例は `platform.win32.file.create` である。これは登録と監査に使う名前で、Reml のモジュールの名前ではない。

監査に残す項目は[監査の記録](../../../runtime/reference/diagnostics-audit-capabilities.md#12-stdsystemaudit-platform-監査コンテキスト)、権限の検査は[権限の接続](../../../runtime/reference/diagnostics-audit-capabilities.md#25-stdsystemruntime-platform--interop-との接続)に書く。
