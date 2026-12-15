# P50 portable `std.time` 第1 slice architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

作成日: 2026-09-18  
状態: C2 execution evidence PASS、C3 formal closure 待ち

## 判断

- 対象8 APIは `std.time` の正準surfaceとして追加する。
- `Instant` のidentityは既存 `std.time.Instant` を維持し、catalog ownerだけを `testing-tooling` から `time` へ移す。wall-clock `Timestamp`とは別のopaque monotonic valueである。
- draftの独立 `TimeOverflow` 型は追加せず、既存 `TimeError` と `TimeErrorKind::TimeOverflow`へ収束する。
- `TimeUnit` は `Seconds` / `Milliseconds` / `Microseconds` / `Nanoseconds` のclosed sumとして追加し、constructor tagを0〜3へ固定する。
- draftの `MonotonicClock = Clock.monotonic()` 引数は削除する。全manifestを検索しても `MonotonicClock` の生成APIが存在せず、引数を明示化すると公開APIが利用不能になるためである。clock観測APIは既存のprocess-wide providerを使用し、virtual/manual providerの注入経路を共有する。
- `Deadline` は新型を追加せず `std.concurrency.Deadline` を再利用する。既存system deadline carrierへoptional monotonic-provider expiryを追加し、従来consumerとのABI互換を保つ。

## 完全署名

```reml
fn add(instant: Instant, duration: Duration) -> Result<Instant, TimeError>
fn add_timestamp(timestamp: Timestamp, duration: Duration) -> Result<Timestamp, TimeError>
fn compare(left: Instant, right: Instant) -> Ordering
fn deadline.after(duration: Duration) -> Result<std.concurrency.Deadline, TimeError> effect {time}
fn deadline.has_expired(deadline: std.concurrency.Deadline) -> Result<Bool, TimeError> effect {time}
fn deadline.remaining(deadline: std.concurrency.Deadline) -> Result<Duration, TimeError> effect {time}
fn duration(value: Int, unit: TimeUnit) -> Result<Duration, TimeError>
fn elapsed(since: Instant) -> Result<Duration, TimeError> effect {time}
```

## 実装境界

- `runtime/src/time/portable.rs` が8つのstrong Rust C ABI symbolを所有する。
- `Instant` はmonotonic domainだけを受理するprivate-layout record、`Timestamp` はdomainを保持するprivate-layout record、`Duration`は既存readonly recordを用いる。
- arithmeticはcheckedでdomainを保存する。negative deadlineを拒否し、期限到達後のremainingはzeroへsaturateする。
- v3 contractはfrontend generated registration、LLVM direct-native route、native headerを同一ABIから生成する。
- native direct-runtime / Darwin arm64 LLVM AOTをsupportedとする。Wasmおよびwasm32-wasip2はprovider不在のためUnsupportedにfail-closeし、JIT/interpreterとその他OSはnot-auditedを維持する。

## C2 reopen

virtual/manual clockでのdeadline/elapsed、overflow・negative duration、foreign deadline、owner収支、Darwin arm64独立AOT、wasm32 fail-closeを実証する。`compare`のprovider lineage前提もfixtureで固定する。

## C2実証結果

runtime 891件、contracts 421件、frontend 9件、backend 345件（3 ignored）がPASSした。独立C consumerは8 symbolをDarwin arm64でlink/runし、36 allocation / 36 freeを確認した。Wasm engineとwasm32-wasip2 targetは8 APIすべてUnsupportedとした。

## C3 formal closure

2026-09-18に正式G0〜G11をPASSし、8 APIをcomplete / input-readyへ閉じた。正式report: `reports/build-artifacts/stdlib-rebuild-pipeline/stdlib-api-gates/2026-09-17T16-23-13-281Z-slice-P50-time-portable-std-multi-layer-gap-001.json`。
