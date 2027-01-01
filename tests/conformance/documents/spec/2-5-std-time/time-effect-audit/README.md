# std.time algebraic effect audit

`libraries/std/time/reference.md` の `Time` effect surface を固定パイプラインで確認する監査サンプル群です。

## Current truth

- 現行 parser の effect 宣言は単純識別子を要求するため、effect 名は `std.time` ではなく `Time` として宣言します。`std.time.*` は runtime fallback alias として扱います。
- `perform Time.now(())` と `perform Time.instant_now(())` は handler があれば source-level handler を優先します。
- handler がない場合は runtime の native time fallback に委譲します。
- `sleep` は監査安定性のため、まず 0 duration の fallback だけを representative とします。

## Fixed pipeline success

- `time_now_handler_fixed.reml`: handler が `Timestamp` の取得結果で再開し、操作節から 42 を返します。
- `time_monotonic_handler_fixed.reml`: handler が `Instant` の取得結果で再開し、操作節から 7 を返します。
- `time_now_fallback.reml`: handler なしの `perform Time.now(())` が 時計提供元に委譲し、`Ok` なら 0 を返します。
- `time_sleep_zero_fallback.reml`: handler なしの `perform Time.sleep((std.time.duration.from_seconds(0), cancellation))` が 時計提供元に委譲し、`Ok` なら 0 を返します。
- `time_sleep_handler_fixed.reml` では、ハンドラに渡された期間と取消しトークンを使い、待機を再開できることを確認します。
