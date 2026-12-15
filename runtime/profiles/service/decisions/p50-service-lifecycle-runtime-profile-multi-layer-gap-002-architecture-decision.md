# P50 service lifecycle runtime-profile multi-layer-gap 002 アーキテクチャ判断

現在の対応範囲は仕様・API 参照資料を優先します。

## 判断

shutdown lifecycle 6 APIとsupervisor前半2 APIを、既存`reml-profile-service@0.1.x`の互換追補として実装する。HTTP providerのABIと型は変更しない。追加APIは`reml-profile-service-0.1-v1`内の別symbol namespaceを持ち、resolved artifact importなしにcoreへ登録しない。

`ShutdownController`は`Starting -> Ready -> Draining -> Stopped`だけを許すopaque unique resourceである。変更操作はmutable borrow、観測と停止待ちはimmutable borrowへ補正する。最初のshutdown reasonを保持し、無効な逆行・重複遷移はtyped `LifecycleError`とする。

## 型閉包

- opaque resource: `ShutdownController`、`ChildSpec`、`Worker`、`Supervisor`
- readonly record: `ShutdownOptions`、`ShutdownReport`、`LifecycleError`、`WorkerError`、`SupervisorEvent`
- closed sum: `Readiness`、`ShutdownReason`、`LifecycleErrorKind`、`WorkerErrorKind`、`SupervisorEventKind`
- 既存型再利用: `std.concurrency.Deadline`、`std.concurrency.AsyncStream`、`Text`、`Bool`、`USize`、`Result`

候補の`ShutdownOptions.default()`は暗黙defaultとして落とさず、明示options引数へ補正する。抽象`async` effectは既存契約の`io.async`へ収束する。`request_shutdown`は無効遷移を返せるよう`Result<(), LifecycleError>`へ補正し、`child`も名前・closure検証失敗をtyped resultへ閉じる。

## bounded semantics

- drain timeoutは1..60000 ms、event capacityは1..4096、child nameはUTF-8で1..256 bytesとする。
- `await_stopped`はoptionsの有限timeout内に`Stopped`へ到達した場合だけreportを返す。
- supervisor event queueは有限であり、overflowを黙って捨てず`QueueOverflow` eventとして観測可能にする。
- `ChildSpec`はstart closureを一度だけ所有し、Supervisorへの移譲またはreleaseで一度だけ解放する。
- Wasm/WASI、JIT、interpreter、未監査native targetはprovider証拠なしにsupportedへ昇格しない。

## 次 checkpoint

仕様、post-freeze型閉包、profile contract、frontend/backend route、runtime state machineとfocused testを同期してC1を閉じる。
