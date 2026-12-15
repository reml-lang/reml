# P50 portable std.time 第2 slice architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

作成日: 2026-09-18  
状態: C2 execution evidence PASS、C3 formal closure 待ち

## 正準surface

- `instant_now() -> Result<Instant, TimeError>`は既存`monotonic_now` providerへ収束する別のnominal return surfaceとする。
- `timestamp_now() -> Result<Timestamp, TimeError>`は既存`now` providerへ収束する。
- 利用不能な`MonotonicClock` / `WallClock`既定引数は削除し、frontend magicで補完しない。
- `sleep` / `sleep_until`は既存`Cancellation`を明示入力とし、`Result<Unit, AsyncError>`で取消とprovider failureを区別する。
- `timer(interval)`は未宣言の`TimerOptions`を採用せず、正のintervalからowned opaque `Timer`を生成する。
- `testing.fake_clock` / `testing.advance`は`std.testing.fixture.FakeClock`の既存identityを再利用する。detached fixtureの生成・advanceはprocess-wide providerを黙示変更せず、install/restoreは既存provider APIの明示scopeに残す。

## ABI と owner

7 APIはすべて`runtime/src/time/portable.rs`のstrong Rust C ABIを正準providerとする。入力record、deadline、cancellation、fake clockはborrowed、返却`Result`、`Instant`、`Timestamp`、`Timer`、`FakeClock`はownedである。`Timer`はforeign ownerとしてintervalと次回monotonic deadlineを保持し、最後のdropで解放する。FakeClockはtesting fixture ownerのrelease経路を共有する。

## target境界

native frontend/direct runtime/LLVM AOTを対象とする。wasm32-wasip2はproviderを推定せずunsupportedへfail-closeし、Linux、Windows、JIT、interpreterは実測までnot-auditedを維持する。

## C2実証結果

contracts 421件、frontend 10件、runtime 893件、backend 345件（3 ignored）がPASSした。独立C consumerは7 symbolをDarwin arm64でlink/runし、39 allocation / 39 freeを確認した。wasm32-wasip2は7 APIすべてUnsupported、その他の未実測engine/OSはnot-auditedを維持する。

## C3 formal closure

2026-09-18に正式G0〜G11をPASSし、7 APIをcomplete / input-readyへ閉じた。正式report: `reports/build-artifacts/stdlib-rebuild-pipeline/stdlib-api-gates/2026-09-17T17-11-51-605Z-slice-P50-time-portable-std-multi-layer-gap-002.json`。
