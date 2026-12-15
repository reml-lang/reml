# P50 portable std.time test-only 第3 slice architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

作成日: 2026-09-18  
状態: C2 execution evidence PASS、C3 formal closure 待ち

## 正準surface

- 8 APIのphysical identityと完全署名を維持する。
- `now`はwall-clock `Timestamp`、`monotonic_now`はmonotonic-domain `Timestamp`を返す。`timestamp_now` / `instant_now`とはproviderを共有するが、戻り値identityが異なるためaliasに畳み込まない。
- `duration.seconds` / `duration.from_millis`は全`Int`範囲を正規化済みowned `Duration`へ変換する。
- `format` / `parse`は公開境界で`Result<_, Diagnostic>`を返し、runtime内部の`TimeError`を23-field `Diagnostic` carrierへ変換する。
- `local` / `convert_timezone`はprovider解決済み`Timezone` recordだけを受理し、offset偽造と非wall Timestampをtyped failureにする。

## ABI と owner

8 APIはすべてstrong Rust providerを正準とする。旧symbol互換が必要なclock/duration 4面は同じsymbol名をstrong Rustからexportし、weak C定義をlink fallbackとして残す。format/parse/convert_timezoneはv1 explicit ABIを追加する。入力record/ADT/stringはborrowed、返却Duration/Resultとそのnested String/Diagnostic/Timestamp/Timezoneはownedであり、最後の`dec_ref`で解放する。

## target境界

native frontend/direct runtime/LLVM AOTを対象とする。wasm32-wasip2は8 APIすべてunsupportedへfail-closeし、Linux、Windows、JIT、interpreterは実測までnot-auditedを維持する。

## C2 obligations

負Duration正規化、clock domain、format/parse成功・失敗、invalid UTF-8/foreign ADT、timezone offset整合性とoverflow、local capability、nested owner cleanupをruntime testと独立Darwin arm64 C AOTで実証する。

## C2実証結果

contracts 421件、frontend 10件、runtime 894件、backend 345件（3 ignored）がPASSした。独立C consumerは8 symbolをDarwin arm64でlink/runし、101 allocation / 101 freeを確認した。wasm32-wasip2は8 APIすべてUnsupported、その他の未実測engine/OSはnot-auditedを維持する。

## C3 formal closure

2026-09-18に正式G0〜G11をPASSし、8 APIをcomplete / input-readyへ閉じた。正式report: `reports/build-artifacts/stdlib-rebuild-pipeline/stdlib-api-gates/2026-09-17T17-48-24-892Z-slice-P50-time-portable-std-test-only-003.json`。
